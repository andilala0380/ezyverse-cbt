//! s3probe — prototipe spike S-04 (bukan kode produksi).
//!
//! Pemakaian: `s3probe <aws|rusts3> <perintah> [argumen]`
//!   upload <key> <mb>   upload streaming (multipart, bagian 8 MiB)
//!   verify <key> <mb>   unduh streaming dan cocokkan SHA-256 dengan data sumber
//!   range  <key> <mb>   tiga range request (awal, tengah, akhir) dan cocokkan isinya
//!   put-small <key>     tulis objek 1 KiB
//!   get-small <key>     baca objek 1 KiB dan cocokkan isinya
//!
//! Lingkungan: S3_ENDPOINT, S3_ACCESS_KEY, S3_SECRET_KEY, S3_REGION, S3_BUCKET,
//! AWS_CHECKSUM=default|required (hanya klien aws), S04_SEED (isi data uji).
//!
//! Data uji sintetis dan deterministik: blok 32 byte ke-j = SHA-256("s04" || j), sehingga isi
//! potongan mana pun bisa dihitung ulang tanpa menyimpan objek utuh di memori.
//! Setiap perintah mencetak satu baris JSON.

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Instant;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

const MIB: u64 = 1024 * 1024;
const PART: u64 = 8 * MIB;

type Res<T> = Result<T, String>;

/// Seed data (S04_SEED, bawaan "s04"); seed berbeda menghasilkan isi yang tidak terdeduplikasi.
fn seed() -> &'static str {
    static SEED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SEED.get_or_init(|| std::env::var("S04_SEED").unwrap_or_else(|_| "s04".into()))
}

fn block(j: u64) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(seed().as_bytes());
    h.update(j.to_le_bytes());
    h.finalize().into()
}

/// Isi data sumber pada [start, start+len).
fn source(start: u64, len: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(len as usize);
    let mut pos = start;
    let end = start + len;
    while pos < end {
        let b = block(pos / 32);
        let off = (pos % 32) as usize;
        let take = ((32 - off) as u64).min(end - pos) as usize;
        out.extend_from_slice(&b[off..off + take]);
        pos += take as u64;
    }
    out
}

fn source_sha256(total: u64) -> String {
    let mut h = Sha256::new();
    let mut pos = 0;
    while pos < total {
        let n = PART.min(total - pos);
        h.update(source(pos, n));
        pos += n;
    }
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Puncak memori proses (VmHWM, KiB) dari /proc.
fn vmhwm_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1).map(str::to_owned))
        })
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn env(name: &str) -> Res<String> {
    std::env::var(name).map_err(|_| format!("variabel {name} kosong"))
}

/// Pembaca AsyncRead atas data sumber, untuk `put_object_stream` rust-s3.
struct SourceReader {
    pos: u64,
    total: u64,
}

impl AsyncRead for SourceReader {
    fn poll_read(mut self: Pin<&mut Self>, _: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let n = (buf.remaining() as u64).min(self.total - self.pos).min(64 * 1024);
        if n > 0 {
            buf.put_slice(&source(self.pos, n));
            self.pos += n;
        }
        Poll::Ready(Ok(()))
    }
}

/// Penulis AsyncWrite yang hanya menghitung SHA-256 dan jumlah byte.
#[derive(Default)]
struct HashWriter {
    hasher: Sha256,
    bytes: u64,
}

impl AsyncWrite for HashWriter {
    fn poll_write(mut self: Pin<&mut Self>, _: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        self.hasher.update(buf);
        self.bytes += buf.len() as u64;
        Poll::Ready(Ok(buf.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

/// Tiga range yang diuji: awal, tengah (tidak sejajar blok), dan 1000 byte terakhir.
fn ranges(total: u64) -> [(u64, u64); 3] {
    [(0, MIB), (total / 2 - 123, MIB + 7), (total - 1000, 1000)]
}

const SMALL: u64 = 1024;

trait Probe {
    async fn upload(&self, key: &str, total: u64) -> Res<()>;
    /// Mengembalikan (jumlah byte, sha256).
    async fn download(&self, key: &str) -> Res<(u64, String)>;
    /// Mengembalikan (status HTTP bila diketahui, Content-Range, isi).
    async fn get_range(&self, key: &str, start: u64, len: u64) -> Res<(Option<u16>, Option<String>, Vec<u8>)>;
    async fn put_small(&self, key: &str, data: Vec<u8>) -> Res<()>;
    async fn get_small(&self, key: &str) -> Res<Vec<u8>>;
}

// ---------- aws-sdk-s3 ----------

struct Aws {
    client: aws_sdk_s3::Client,
    bucket: String,
}

impl Aws {
    fn new() -> Res<Self> {
        use aws_sdk_s3::config::{
            BehaviorVersion, Credentials, Region, RequestChecksumCalculation, ResponseChecksumValidation,
        };
        let http = aws_smithy_http_client::Builder::new().build_http();
        let mut cfg = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .http_client(http)
            .endpoint_url(env("S3_ENDPOINT")?)
            .region(Region::new(env("S3_REGION")?))
            .credentials_provider(Credentials::new(env("S3_ACCESS_KEY")?, env("S3_SECRET_KEY")?, None, None, "spike"))
            .force_path_style(true);
        if std::env::var("AWS_CHECKSUM").as_deref() == Ok("required") {
            cfg = cfg
                .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
                .response_checksum_validation(ResponseChecksumValidation::WhenRequired);
        }
        Ok(Self { client: aws_sdk_s3::Client::from_conf(cfg.build()), bucket: env("S3_BUCKET")? })
    }
}

fn err<E: std::error::Error>(e: E) -> String {
    let mut msg = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        src = s.source();
    }
    msg
}

impl Probe for Aws {
    async fn upload(&self, key: &str, total: u64) -> Res<()> {
        use aws_sdk_s3::primitives::ByteStream;
        use aws_sdk_s3::types::{CompletedMultipartUpload, CompletedPart};
        let created = self.client.create_multipart_upload().bucket(&self.bucket).key(key).send().await.map_err(err)?;
        let upload_id = created.upload_id().ok_or("upload_id kosong")?.to_owned();
        let mut parts = Vec::new();
        let mut pos = 0;
        let mut number = 1;
        while pos < total {
            let n = PART.min(total - pos);
            let body = ByteStream::from(source(pos, n));
            let out = self
                .client
                .upload_part()
                .bucket(&self.bucket)
                .key(key)
                .upload_id(&upload_id)
                .part_number(number)
                .body(body)
                .send()
                .await
                .map_err(err)?;
            parts.push(CompletedPart::builder().part_number(number).set_e_tag(out.e_tag().map(str::to_owned)).build());
            pos += n;
            number += 1;
        }
        self.client
            .complete_multipart_upload()
            .bucket(&self.bucket)
            .key(key)
            .upload_id(&upload_id)
            .multipart_upload(CompletedMultipartUpload::builder().set_parts(Some(parts)).build())
            .send()
            .await
            .map_err(err)?;
        Ok(())
    }

    async fn download(&self, key: &str) -> Res<(u64, String)> {
        let mut out = self.client.get_object().bucket(&self.bucket).key(key).send().await.map_err(err)?;
        let mut h = Sha256::new();
        let mut bytes = 0;
        while let Some(chunk) = out.body.next().await {
            let chunk = chunk.map_err(err)?;
            bytes += chunk.len() as u64;
            h.update(&chunk);
        }
        Ok((bytes, hex(&h.finalize())))
    }

    async fn get_range(&self, key: &str, start: u64, len: u64) -> Res<(Option<u16>, Option<String>, Vec<u8>)> {
        let out = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .range(format!("bytes={}-{}", start, start + len - 1))
            .send()
            .await
            .map_err(err)?;
        let content_range = out.content_range().map(str::to_owned);
        let data = out.body.collect().await.map_err(err)?.into_bytes().to_vec();
        Ok((None, content_range, data))
    }

    async fn put_small(&self, key: &str, data: Vec<u8>) -> Res<()> {
        use aws_sdk_s3::primitives::ByteStream;
        self.client.put_object().bucket(&self.bucket).key(key).body(ByteStream::from(data)).send().await.map_err(err)?;
        Ok(())
    }

    async fn get_small(&self, key: &str) -> Res<Vec<u8>> {
        let out = self.client.get_object().bucket(&self.bucket).key(key).send().await.map_err(err)?;
        Ok(out.body.collect().await.map_err(err)?.into_bytes().to_vec())
    }
}

// ---------- rust-s3 ----------

struct RustS3 {
    bucket: Box<s3::Bucket>,
}

impl RustS3 {
    fn new() -> Res<Self> {
        let region = s3::Region::Custom { region: env("S3_REGION")?, endpoint: env("S3_ENDPOINT")? };
        let creds =
            s3::creds::Credentials::new(Some(&env("S3_ACCESS_KEY")?), Some(&env("S3_SECRET_KEY")?), None, None, None)
                .map_err(err)?;
        let bucket = s3::Bucket::new(&env("S3_BUCKET")?, region, creds).map_err(err)?.with_path_style();
        Ok(Self { bucket })
    }
}

fn status_ok(code: u16) -> Res<()> {
    if (200..300).contains(&code) { Ok(()) } else { Err(format!("status HTTP {code}")) }
}

impl Probe for RustS3 {
    async fn upload(&self, key: &str, total: u64) -> Res<()> {
        let mut reader = SourceReader { pos: 0, total };
        let resp = self.bucket.put_object_stream(&mut reader, key).await.map_err(err)?;
        status_ok(resp.status_code())
    }

    async fn download(&self, key: &str) -> Res<(u64, String)> {
        let mut w = HashWriter::default();
        let code = self.bucket.get_object_to_writer(key, &mut w).await.map_err(err)?;
        status_ok(code)?;
        Ok((w.bytes, hex(&w.hasher.finalize())))
    }

    async fn get_range(&self, key: &str, start: u64, len: u64) -> Res<(Option<u16>, Option<String>, Vec<u8>)> {
        let resp = self.bucket.get_object_range(key, start, Some(start + len - 1)).await.map_err(err)?;
        let content_range = resp.headers().get("content-range").cloned();
        Ok((Some(resp.status_code()), content_range, resp.to_vec()))
    }

    async fn put_small(&self, key: &str, data: Vec<u8>) -> Res<()> {
        let resp = self.bucket.put_object(key, &data).await.map_err(err)?;
        status_ok(resp.status_code())
    }

    async fn get_small(&self, key: &str) -> Res<Vec<u8>> {
        let resp = self.bucket.get_object(key).await.map_err(err)?;
        status_ok(resp.status_code())?;
        Ok(resp.to_vec())
    }
}

// ---------- perintah ----------

fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

async fn run<P: Probe>(p: &P, cmd: &str, key: &str, mb: u64) -> Res<Vec<(String, String)>> {
    let total = mb * MIB;
    let started = Instant::now();
    let mut fields: Vec<(String, String)> = Vec::new();
    match cmd {
        "upload" => {
            p.upload(key, total).await?;
            let secs = started.elapsed().as_secs_f64();
            fields.push(("bytes".into(), total.to_string()));
            fields.push(("secs".into(), format!("{secs:.3}")));
            fields.push(("mb_per_s".into(), format!("{:.1}", mb as f64 / secs)));
        }
        "verify" => {
            let (bytes, sha) = p.download(key).await?;
            let secs = started.elapsed().as_secs_f64();
            let expected = source_sha256(total);
            fields.push(("bytes".into(), bytes.to_string()));
            fields.push(("secs".into(), format!("{secs:.3}")));
            fields.push(("mb_per_s".into(), format!("{:.1}", bytes as f64 / MIB as f64 / secs)));
            fields.push(("sha256_match".into(), (bytes == total && sha == expected).to_string()));
        }
        "range" => {
            let mut all_ok = true;
            let mut detail = Vec::new();
            for (start, len) in ranges(total) {
                let (status, cr, data) = p.get_range(key, start, len).await?;
                let expected_cr = format!("bytes {}-{}/{}", start, start + len - 1, total);
                let ok = data == source(start, len)
                    && cr.as_deref() == Some(expected_cr.as_str())
                    && status.is_none_or(|s| s == 206);
                all_ok &= ok;
                detail.push(format!(
                    "{{\"start\":{start},\"len\":{len},\"status\":{},\"content_range\":{},\"ok\":{ok}}}",
                    status.map_or("null".into(), |s| s.to_string()),
                    cr.as_deref().map_or("null".into(), json_str)
                ));
            }
            fields.push(("ranges".into(), format!("[{}]", detail.join(","))));
            fields.push(("all_ok".into(), all_ok.to_string()));
        }
        "put-small" => {
            p.put_small(key, source(7, SMALL)).await?;
            fields.push(("secs".into(), format!("{:.3}", started.elapsed().as_secs_f64())));
        }
        "get-small" => {
            let data = p.get_small(key).await?;
            fields.push(("content_match".into(), (data == source(7, SMALL)).to_string()));
            fields.push(("secs".into(), format!("{:.3}", started.elapsed().as_secs_f64())));
        }
        other => return Err(format!("perintah tidak dikenal: {other}")),
    }
    Ok(fields)
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let client = args.get(1).map_or("", String::as_str);
    let cmd = args.get(2).map_or("", String::as_str);
    let key = args.get(3).map_or("", String::as_str);
    let mb: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);

    let result = match client {
        "aws" => match Aws::new() {
            Ok(p) => run(&p, cmd, key, mb).await,
            Err(e) => Err(e),
        },
        "rusts3" => match RustS3::new() {
            Ok(p) => run(&p, cmd, key, mb).await,
            Err(e) => Err(e),
        },
        other => Err(format!("klien tidak dikenal: {other}")),
    };

    let checksum = std::env::var("AWS_CHECKSUM").unwrap_or_else(|_| "default".into());
    let mut line = format!(
        "{{\"client\":{},\"op\":{},\"key\":{},\"checksum\":{}",
        json_str(client),
        json_str(cmd),
        json_str(key),
        json_str(if client == "aws" { &checksum } else { "-" })
    );
    match result {
        Ok(fields) => {
            line.push_str(",\"ok\":true");
            for (k, v) in fields {
                line.push_str(&format!(",\"{k}\":{v}"));
            }
        }
        Err(e) => line.push_str(&format!(",\"ok\":false,\"error\":{}", json_str(&e))),
    }
    line.push_str(&format!(",\"vmhwm_kb\":{}}}", vmhwm_kb()));
    println!("{line}");
}
