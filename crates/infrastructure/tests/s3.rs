//! F1-04.1: `S3Storage` dengan Garage asli lewat testcontainers (BE §14; ADR-0003). Kunci akses,
//! rahasia RPC, dan isi berkas sintetis.

use std::time::Duration;

use application::ports::storage::{ByteSource, ObjectStorage, PutError, StreamError};
use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region};
use domain::media::ByteRange;
use infrastructure::s3::{PART_BYTES, S3Storage};
use shared::config::{S3Config, Secret};
use testcontainers::core::{CmdWaitFor, ExecCommand, IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};

const BUCKET: &str = "ezcbt-uji";
const ACCESS_KEY: &str = "GK00000000000000000000f104";
const SECRET_KEY: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const GARAGE_TOML: &str = r#"
metadata_dir = "/var/lib/garage/meta"
data_dir = "/var/lib/garage/data"
db_engine = "lmdb"
replication_factor = 1
consistency_mode = "consistent"
rpc_bind_addr = "[::]:3901"
rpc_public_addr = "127.0.0.1:3901"

[s3_api]
s3_region = "garage"
api_bind_addr = "[::]:3900"
"#;

async fn garage_cli(container: &ContainerAsync<GenericImage>, args: &[&str]) -> String {
    let mut cmd = vec!["/garage"];
    cmd.extend_from_slice(args);
    let mut result = container
        .exec(ExecCommand::new(cmd).with_cmd_ready_condition(CmdWaitFor::exit_code(0)))
        .await
        .unwrap_or_else(|e| panic!("garage {args:?}: {e}"));
    let stdout = result.stdout_to_vec().await.expect("stdout");
    String::from_utf8(stdout).expect("utf-8")
}

/// Garage 1 node seperti `dev/garage-init.sh`, dengan satu bucket dan satu kunci akses.
async fn garage() -> (ContainerAsync<GenericImage>, S3Config) {
    let container = GenericImage::new("dxflrs/garage", "v2.3.0")
        .with_exposed_port(3900.tcp())
        .with_wait_for(WaitFor::message_on_stderr("S3 API server listening"))
        .with_copy_to("/etc/garage.toml", GARAGE_TOML.as_bytes().to_vec())
        .with_env_var("GARAGE_RPC_SECRET", "22".repeat(32))
        .with_env_var("RUST_LOG", "info")
        .start()
        .await
        .expect("kontainer garage");
    let node = garage_cli(&container, &["node", "id", "-q"]).await;
    let node = node.trim().split('@').next().expect("node id").to_owned();
    garage_cli(
        &container,
        &["layout", "assign", "-z", "dc1", "-c", "1G", &node],
    )
    .await;
    garage_cli(&container, &["layout", "apply", "--version", "1"]).await;
    garage_cli(
        &container,
        &[
            "key", "import", "-n", "uji", "--yes", ACCESS_KEY, SECRET_KEY,
        ],
    )
    .await;
    garage_cli(&container, &["bucket", "create", BUCKET]).await;
    garage_cli(
        &container,
        &[
            "bucket", "allow", "--read", "--write", "--owner", BUCKET, "--key", ACCESS_KEY,
        ],
    )
    .await;
    let host = container.get_host().await.expect("host");
    let port = container.get_host_port_ipv4(3900).await.expect("port");
    let config = S3Config {
        endpoint: format!("http://{host}:{port}"),
        bucket: BUCKET.to_owned(),
        access_key: Secret::new(ACCESS_KEY.to_owned()),
        secret_key: Secret::new(SECRET_KEY.to_owned()),
        region: "garage".to_owned(),
    };
    (container, config)
}

/// Klien SDK terpisah untuk memeriksa apa yang tertinggal di bucket.
fn raw_client(config: &S3Config) -> aws_sdk_s3::Client {
    let sdk = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .http_client(aws_smithy_http_client::Builder::new().build_http())
        .endpoint_url(&config.endpoint)
        .region(Region::new(config.region.clone()))
        .credentials_provider(Credentials::new(ACCESS_KEY, SECRET_KEY, None, None, "uji"))
        .force_path_style(true)
        .build();
    aws_sdk_s3::Client::from_conf(sdk)
}

fn content(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

/// Sumber yang mengalirkan `data` per `chunk` byte, lalu gagal setelah `fail_after` byte bila diisi.
struct Chunks {
    data: Vec<u8>,
    pos: usize,
    chunk: usize,
    fail_after: Option<(usize, fn() -> StreamError)>,
}

impl Chunks {
    fn new(data: Vec<u8>, chunk: usize) -> Self {
        Self {
            data,
            pos: 0,
            chunk,
            fail_after: None,
        }
    }

    fn failing(mut self, after: usize, error: fn() -> StreamError) -> Self {
        self.fail_after = Some((after, error));
        self
    }
}

impl ByteSource for Chunks {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        if let Some((after, error)) = self.fail_after
            && self.pos >= after
        {
            return Err(error());
        }
        if self.pos >= self.data.len() {
            return Ok(None);
        }
        let end = (self.pos + self.chunk).min(self.data.len());
        let chunk = self.data[self.pos..end].to_vec();
        self.pos = end;
        Ok(Some(chunk))
    }
}

async fn read_all<R: ByteSource>(mut reader: R) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(chunk) = reader.next_chunk().await.expect("chunk") {
        out.extend_from_slice(&chunk);
    }
    out
}

async fn pending_uploads(client: &aws_sdk_s3::Client) -> usize {
    client
        .list_multipart_uploads()
        .bucket(BUCKET)
        .send()
        .await
        .expect("list_multipart_uploads")
        .uploads()
        .len()
}

#[tokio::test]
async fn objek_kecil_dan_besar_disimpan_dibaca_dihapus() {
    let (_garage, config) = garage().await;
    let storage = S3Storage::new(&config);

    let small = content(300 * 1024);
    let key = "tenants/a/media/kecil.png";
    let stored = storage
        .put_stream(key, "image/png", Chunks::new(small.clone(), 64 * 1024))
        .await
        .expect("put kecil");
    assert_eq!(stored, small.len() as u64);
    let info = storage.head(key).await.expect("head").expect("ada");
    assert_eq!(info.size_bytes, small.len() as u64);
    assert_eq!(info.content_type.as_deref(), Some("image/png"));
    let reader = storage.get_stream(key).await.expect("get").expect("ada");
    assert_eq!(read_all(reader).await, small);

    // Lebih dari dua bagian, dengan sisa yang tidak genap satu bagian.
    let large = content(2 * PART_BYTES + 123_457);
    let key_large = "tenants/a/media/besar.mp4";
    let stored = storage
        .put_stream(key_large, "video/mp4", Chunks::new(large.clone(), 1 << 20))
        .await
        .expect("put besar");
    assert_eq!(stored, large.len() as u64);
    let reader = storage
        .get_stream(key_large)
        .await
        .expect("get")
        .expect("ada");
    assert_eq!(read_all(reader).await, large);
    // Range request: awal, tengah melintasi batas bagian, dan byte terakhir (ADR-0003).
    for (start, end) in [
        (0, 99),
        (PART_BYTES as u64 - 10, PART_BYTES as u64 + 9),
        (large.len() as u64 - 1, large.len() as u64 - 1),
    ] {
        let reader = storage
            .get_range(key_large, ByteRange { start, end })
            .await
            .expect("get_range")
            .expect("ada");
        assert_eq!(
            read_all(reader).await,
            large[start as usize..=end as usize],
            "{start}-{end}"
        );
    }
    assert!(
        storage
            .get_range(
                "tenants/a/media/tidak-ada.mp4",
                ByteRange { start: 0, end: 0 }
            )
            .await
            .expect("get_range")
            .is_none()
    );
    assert_eq!(
        storage
            .head(key_large)
            .await
            .expect("head")
            .map(|i| i.content_type),
        Some(Some("video/mp4".to_owned()))
    );

    storage.delete(key).await.expect("delete");
    assert_eq!(storage.head(key).await.expect("head"), None);
    assert!(storage.get_stream(key).await.expect("get").is_none());
    // Menghapus objek yang tidak ada bukan galat.
    storage.delete(key).await.expect("delete ulang");
    assert_eq!(pending_uploads(&raw_client(&config)).await, 0);
}

#[tokio::test]
async fn sumber_gagal_tidak_meninggalkan_objek_atau_bagian() {
    let (_garage, config) = garage().await;
    let storage = S3Storage::new(&config);
    let client = raw_client(&config);

    // Gagal sebelum satu bagian penuh: belum ada upload multipart.
    let key = "tenants/a/media/putus-kecil.mp3";
    let err = storage
        .put_stream(
            key,
            "audio/mpeg",
            Chunks::new(content(PART_BYTES), 256 * 1024).failing(1 << 20, || StreamError::TooLarge),
        )
        .await
        .expect_err("gagal");
    assert!(matches!(err, PutError::Source(StreamError::TooLarge)));
    assert_eq!(storage.head(key).await.expect("head"), None);

    // Gagal setelah dua bagian terkirim: upload multipart dibatalkan.
    let key = "tenants/a/media/putus-besar.mp4";
    let err = storage
        .put_stream(
            key,
            "video/mp4",
            Chunks::new(content(3 * PART_BYTES), 1 << 20).failing(2 * PART_BYTES + 1, || {
                StreamError::Broken("klien memutus koneksi".into())
            }),
        )
        .await
        .expect_err("gagal");
    assert!(matches!(err, PutError::Source(StreamError::Broken(_))));
    assert_eq!(storage.head(key).await.expect("head"), None);
    // Pembatalan dikirim dari task terpisah.
    let mut pending = pending_uploads(&client).await;
    for _ in 0..50 {
        if pending == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        pending = pending_uploads(&client).await;
    }
    assert_eq!(pending, 0, "upload multipart yang gagal harus dibatalkan");
}
