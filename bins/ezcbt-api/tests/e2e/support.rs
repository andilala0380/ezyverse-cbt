//! Lingkungan uji: PostgreSQL 18 asli (peran `ezcbt_app` dengan RLS) dan Dragonfly asli lewat
//! testcontainers, migrasi, seed tenant dev (sintetis), lalu aplikasi dari composition root `main`
//! ([`ezcbt_api::app`]).
//! Setiap node juga melayani TCP lokal untuk uji WebSocket. Password, kunci JWT, dan pengguna
//! sintetis.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use api::auth::jwt::Tokens;
use api::routing::RouteInfo;
use api::ws::{Hub, HubConfig};
use application::media_url::MediaUrls;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use ezcbt_api::{App, Deps, app};
use fred::clients::Client;
use infrastructure::cedar::PolicyLibrary;
use infrastructure::cedar::library::{DEFAULTS_FILE, POLICY_FILES, SCHEMA_FILE};
use infrastructure::crypto::KeyRing;
use infrastructure::dragonfly;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{PgPool, connect_pool};
use infrastructure::s3::S3Storage;
use serde_json::Value;
use shared::config::{JwtConfig, KekConfig, PasswordHashConfig, S3Config, Secret};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{CmdWaitFor, ExecCommand, IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use tower::ServiceExt as _;
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../../../crates/migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// Tenant seed dev.
pub const A: &str = "0193a000-0000-7000-8000-00000000a001";
pub const HOST_A: &str = "sekolah-a.goschool.id";
pub const HOST_B: &str = "sekolah-b.goschool.id";
pub const ACCESS_SECRET: &str = "rahasia-akses-uji-0123456789abcdef";
/// `MEDIA_URL_SECRET` aplikasi uji.
pub const MEDIA_URL_SECRET: &[u8] = b"rahasia-media-uji-0123456789abcdef";
const REFRESH_SECRET: &str = "rahasia-segar-uji-0123456789abcdef";
pub const ACCESS_TTL_SECS: u64 = 43_200;
pub const REFRESH_TTL_SECS: u64 = 604_800;
/// Node aplikasi per lingkungan uji (F0-11: login serentak di 3 node).
pub const NODES: usize = 3;
/// Bucket dan kunci akses Garage uji (sintetis).
pub const S3_BUCKET: &str = "ezcbt-uji";
const S3_ACCESS_KEY: &str = "GK00000000000000000000e2e1";
const S3_SECRET_KEY: &str = "3333333333333333333333333333333333333333333333333333333333333333";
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
/// Kebijakan uji yang tidak terkunci (bawaan `off`), agar perubahan mode dapat diuji positif.
/// Hanya membatasi impersonasi, jadi tidak mengubah keputusan uji lain.
pub const TEST_POLICY: &str = "UJI-01";

/// Kebijakan tertanam ditambah [`TEST_POLICY`].
fn policies() -> PolicyLibrary {
    let mut texts: Vec<&str> = POLICY_FILES.iter().map(|(_, text)| *text).collect();
    texts.push(
        "@id(\"UJI-01\") forbid (principal, action == Action::\"master:manage\", resource) when { principal.impersonating };",
    );
    let defaults = format!("{DEFAULTS_FILE}\"UJI-01\" = \"off\"\n");
    PolicyLibrary::from_sources(SCHEMA_FILE, &texts, &defaults).expect("kebijakan Cedar")
}

pub struct Env {
    _postgres: ContainerAsync<GenericImage>,
    pub dragonfly: ContainerAsync<GenericImage>,
    pg_base: String,
    pub redis: Client,
    pub redis_url: String,
    /// Node aplikasi; masing-masing dengan pool PostgreSQL, klien Dragonfly, dan subscriber
    /// sendiri.
    nodes: Vec<Router>,
    /// Hub WebSocket dan alamat TCP lokal tiap node.
    pub hubs: Vec<Hub>,
    pub addrs: Vec<SocketAddr>,
    /// Entri registri rute (sama untuk semua node).
    pub routes: Vec<RouteInfo>,
    hasher: PasswordHasher,
    /// Garage, hanya dari [`setup_with_storage`].
    _garage: Option<ContainerAsync<GenericImage>>,
    /// Object storage yang dipakai node; tanpa Garage alamatnya tidak dapat dihubungi.
    pub s3: S3Config,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Env {
    /// Hasher argon2id uji (parameter kecil), sama dengan yang dipakai node.
    pub fn hasher(&self) -> PasswordHasher {
        self.hasher.clone()
    }

    /// Pool `ezcbt_app` (dengan RLS).
    pub async fn app_pool(&self) -> PgPool {
        connect_pool(&url(&self.pg_base, "ezcbt_app"), 2, 0)
            .await
            .expect("pool app")
    }

    pub async fn superuser(&self) -> PgConnection {
        PgConnection::connect(&url(&self.pg_base, "postgres"))
            .await
            .expect("superuser")
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        self.send_to(0, request).await
    }

    /// Seperti [`Env::send`], tetapi body dikembalikan sebagai byte mentah (maks. 1 MiB).
    pub async fn send_raw(&self, request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let response = self.nodes[0]
            .clone()
            .oneshot(request)
            .await
            .expect("router");
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), 1 << 20).await.expect("body");
        (status, headers, body.to_vec())
    }

    pub async fn send_to(&self, node: usize, request: Request<Body>) -> Reply {
        let response = self.nodes[node]
            .clone()
            .oneshot(request)
            .await
            .expect("router");
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("body");
        Reply {
            status,
            headers,
            body: serde_json::from_slice(&body).unwrap_or(Value::Null),
        }
    }

    /// Pengguna sintetis dengan hash argon2id dari `password`, lewat superuser agar tidak terikat
    /// RLS. Mengembalikan ID pengguna.
    pub async fn add_user(
        &self,
        tenant: &str,
        username: &str,
        password: &str,
        status: &str,
    ) -> String {
        self.add_user_as(tenant, username, password, "siswa", status)
            .await
    }

    /// Seperti [`Env::add_user`] dengan `users.role` = `role`.
    pub async fn add_user_as(
        &self,
        tenant: &str,
        username: &str,
        password: &str,
        role: &str,
        status: &str,
    ) -> String {
        let hash = self.hasher.hash(password.to_owned()).await.expect("hash");
        sqlx::query_scalar::<_, String>(
            "INSERT INTO users (tenant_id, id, username, password_hash, role, status)
             VALUES ($1::uuid, gen_random_uuid(), $2, $3, $4, $5)
             RETURNING id::text",
        )
        .bind(tenant)
        .bind(username)
        .bind(&hash)
        .bind(role)
        .bind(status)
        .fetch_one(&mut self.superuser().await)
        .await
        .expect("tambah pengguna")
    }

    /// Pengguna platform sintetis (`super_admin_platform` atau `support_platform`). Mengembalikan
    /// ID-nya.
    pub async fn add_platform_user(&self, username: &str, password: &str, role: &str) -> String {
        let hash = self.hasher.hash(password.to_owned()).await.expect("hash");
        sqlx::query_scalar::<_, String>(
            "INSERT INTO platform_users (id, username, password_hash, role)
             VALUES (gen_random_uuid(), $1, $2, $3)
             RETURNING id::text",
        )
        .bind(username)
        .bind(&hash)
        .bind(role)
        .fetch_one(&mut self.superuser().await)
        .await
        .expect("tambah pengguna platform")
    }
}

/// Host konsol platform di lingkungan uji.
pub const CONSOLE_HOST: &str = "konsol.goschool.id";

fn url(base: &str, user: &str) -> String {
    format!("postgres://{user}:uji-{user}@{base}/ezcbt")
}

/// KEK uji; dipakai aplikasi dan oleh uji yang membuka ciphertext langsung.
pub fn keys() -> KeyRing {
    KeyRing::from_config(&KekConfig {
        current_version: 1,
        current: Secret::new([7; 32]),
        previous: BTreeMap::new(),
    })
}

pub async fn setup() -> Env {
    setup_with(HubConfig::new(256)).await
}

/// Lingkungan dengan pengaturan hub WebSocket tertentu (antrean kecil, batas diam pendek).
pub async fn setup_with(ws: HubConfig) -> Env {
    let s3 = S3Config {
        endpoint: "http://127.0.0.1:9".to_owned(),
        bucket: S3_BUCKET.to_owned(),
        access_key: Secret::new(S3_ACCESS_KEY.to_owned()),
        secret_key: Secret::new(S3_SECRET_KEY.to_owned()),
        region: "garage".to_owned(),
    };
    build(ws, None, s3).await
}

/// Lingkungan dengan Garage asli sebagai object storage (BE §14; ADR-0003).
pub async fn setup_with_storage() -> Env {
    let (garage, s3) = garage().await;
    build(HubConfig::new(256), Some(garage), s3).await
}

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
        .with_env_var("GARAGE_RPC_SECRET", "44".repeat(32))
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
            "key",
            "import",
            "-n",
            "uji",
            "--yes",
            S3_ACCESS_KEY,
            S3_SECRET_KEY,
        ],
    )
    .await;
    garage_cli(&container, &["bucket", "create", S3_BUCKET]).await;
    garage_cli(
        &container,
        &[
            "bucket",
            "allow",
            "--read",
            "--write",
            "--owner",
            S3_BUCKET,
            "--key",
            S3_ACCESS_KEY,
        ],
    )
    .await;
    let s3 = S3Config {
        endpoint: format!(
            "http://{}:{}",
            container.get_host().await.expect("host"),
            container.get_host_port_ipv4(3900).await.expect("port")
        ),
        bucket: S3_BUCKET.to_owned(),
        access_key: Secret::new(S3_ACCESS_KEY.to_owned()),
        secret_key: Secret::new(S3_SECRET_KEY.to_owned()),
        region: "garage".to_owned(),
    };
    (container, s3)
}

async fn build(ws: HubConfig, garage: Option<ContainerAsync<GenericImage>>, s3: S3Config) -> Env {
    let postgres = GenericImage::new("postgres", "18.7")
        .with_exposed_port(5432.tcp())
        .with_wait_for(WaitFor::message_on_stderr(
            "database system is ready to accept connections",
        ))
        .with_wait_for(WaitFor::message_on_stdout(
            "database system is ready to accept connections",
        ))
        .with_env_var("POSTGRES_PASSWORD", "uji-postgres")
        .with_env_var("POSTGRES_DB", "ezcbt")
        .start()
        .await
        .expect("kontainer postgres");
    let dragonfly_container =
        GenericImage::new("docker.dragonflydb.io/dragonflydb/dragonfly", "v2.1.0")
            .with_exposed_port(6379.tcp())
            .with_wait_for(WaitFor::message_on_stderr("AcceptServer - listening on"))
            // Sama dengan dev/compose.yaml (ADR-0007).
            .with_cmd(["--proactor_threads=4", "--maxmemory=2gb"])
            .start()
            .await
            .expect("kontainer dragonfly");

    let pg_base = format!(
        "{}:{}",
        postgres.get_host().await.expect("host"),
        postgres.get_host_port_ipv4(5432).await.expect("port")
    );
    let mut su = PgConnection::connect(&url(&pg_base, "postgres"))
        .await
        .expect("superuser");
    sqlx::raw_sql(BOOTSTRAP_SQL)
        .execute(&mut su)
        .await
        .expect("bootstrap");
    sqlx::raw_sql(
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';
         ALTER ROLE ezcbt_platform PASSWORD 'uji-ezcbt_platform';",
    )
    .execute(&mut su)
    .await
    .expect("password");
    let migrator = connect_pool(&url(&pg_base, "ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    sqlx::raw_sql(SEED_TENANTS)
        .execute(&mut su)
        .await
        .expect("seed tenant");
    // DEK seed dev hanya placeholder (versi KEK 0); ganti dengan DEK yang dibungkus KEK uji agar
    // enkripsi field per tenant (BE §8.6) berjalan seperti di produksi.
    let tenants: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM tenants")
        .fetch_all(&mut su)
        .await
        .expect("daftar tenant");
    for tenant in tenants {
        let (_, wrapped) = keys().generate_dek(tenant).expect("DEK uji");
        sqlx::query("UPDATE tenants SET dek_wrapped = $2, dek_kek_version = $3 WHERE id = $1")
            .bind(tenant)
            .bind(wrapped.bytes)
            .bind(wrapped.kek_version)
            .execute(&mut su)
            .await
            .expect("DEK tenant");
    }

    let redis_url = format!(
        "redis://{}:{}",
        dragonfly_container.get_host().await.expect("host"),
        dragonfly_container
            .get_host_port_ipv4(6379)
            .await
            .expect("port")
    );
    let redis = dragonfly::connect(&redis_url, Duration::from_millis(500))
        .await
        .expect("klien dragonfly");

    let hasher = PasswordHasher::new(&PasswordHashConfig {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
        max_concurrent: 2,
    })
    .await
    .expect("hasher");
    let (mut nodes, mut hubs, mut addrs) = (Vec::new(), Vec::new(), Vec::new());
    let mut routes = Vec::new();
    for _ in 0..NODES {
        let (app, addr) = node(&pg_base, &redis_url, &hasher, ws, &s3).await;
        nodes.push(app.router);
        hubs.push(app.hub);
        addrs.push(addr);
        routes = app.routes;
    }

    Env {
        _postgres: postgres,
        dragonfly: dragonfly_container,
        pg_base,
        redis,
        redis_url,
        nodes,
        hubs,
        addrs,
        routes,
        hasher,
        _garage: garage,
        s3,
    }
}

/// Satu node aplikasi, dirakit lewat composition root yang sama dengan `main`; parameter argon2id
/// kecil agar uji cepat.
async fn node(
    pg_base: &str,
    redis_url: &str,
    hasher: &PasswordHasher,
    ws: HubConfig,
    s3: &S3Config,
) -> (App, SocketAddr) {
    let pool = connect_pool(&url(pg_base, "ezcbt_app"), 4, 0)
        .await
        .expect("pool app");
    let platform_pool = connect_pool(&url(pg_base, "ezcbt_platform"), 2, 0)
        .await
        .expect("pool platform");
    let redis = dragonfly::connect(redis_url, Duration::from_millis(500))
        .await
        .expect("klien dragonfly");
    let (subscriber, messages) = dragonfly::subscriber(redis_url, Duration::from_millis(500))
        .await
        .expect("subscriber dragonfly");
    let tokens = Arc::new(
        Tokens::new(&JwtConfig {
            access_secret: Secret::new(ACCESS_SECRET.to_owned()),
            refresh_secret: Secret::new(REFRESH_SECRET.to_owned()),
            access_ttl_secs: ACCESS_TTL_SECS,
            refresh_ttl_secs: REFRESH_TTL_SECS,
        })
        .expect("kunci uji"),
    );
    let app = app(Deps {
        pool,
        platform_pool,
        keys: keys(),
        dragonfly: redis,
        subscriber,
        messages,
        policies: Arc::new(policies()),
        hasher: hasher.clone(),
        tokens,
        hub: ws,
        tenant_host_cache_ttl_secs: 300,
        console_host: CONSOLE_HOST,
        primary_domain: "goschool.id",
        base_domain: "goschool.id",
        storage: S3Storage::new(s3),
        media_urls: MediaUrls::new(MEDIA_URL_SECRET).expect("kunci media uji"),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let addr = listener.local_addr().expect("alamat");
    let served = app.router.clone();
    tokio::spawn(api::progress::run(
        app.progress.clone(),
        std::future::pending(),
    ));
    tokio::spawn(async move {
        axum::serve(
            listener,
            served.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    });
    (app, addr)
}

/// Berkas `.xlsx` sintetis untuk import (sheet pertama); `""` = sel kosong. Waktu pembuatannya tetap,
/// sehingga baris yang sama selalu menghasilkan byte yang sama (kunci idempoten membandingkan isi).
pub fn xlsx(rows: &[&[&str]]) -> Vec<u8> {
    let created = rust_xlsxwriter::ExcelDateTime::from_ymd(2026, 1, 1).expect("tanggal");
    let mut book = rust_xlsxwriter::Workbook::new();
    book.set_properties(&rust_xlsxwriter::DocProperties::new().set_creation_datetime(&created));
    let sheet = book.add_worksheet();
    for (r, row) in rows.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            if !value.is_empty() {
                let r = u32::try_from(r).expect("baris");
                let c = u16::try_from(c).expect("kolom");
                sheet.write_string(r, c, *value).expect("sel");
            }
        }
    }
    book.save_to_buffer().expect("xlsx")
}

/// Arsip `.zip` sintetis (deflate); nama berakhiran `/` menjadi entri folder.
pub fn zip_file(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;

    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        if name.ends_with('/') {
            writer.add_directory(*name, options).expect("folder");
        } else {
            writer.start_file(*name, options).expect("entri");
            writer.write_all(data).expect("isi");
        }
    }
    writer.finish().expect("zip").into_inner()
}

/// Isi berkas sebagai satu chunk, untuk menulis objek uji lewat [`S3Storage`].
struct OneChunk(Option<Vec<u8>>);

impl application::ports::storage::ByteSource for OneChunk {
    async fn next_chunk(
        &mut self,
    ) -> Result<Option<Vec<u8>>, application::ports::storage::StreamError> {
        Ok(self.0.take())
    }
}

/// Media PNG sintetis di tenant [`A`] tanpa lewat upload: objek di Garage dan baris
/// `media_assets` kategori `category` (`media` atau `photos`), dibuat atas nama pengguna tenant A
/// yang pertama. Mengembalikan ID media.
pub async fn put_media(env: &Env, category: &str, data: &[u8]) -> String {
    use application::ports::storage::ObjectStorage as _;

    let id = Uuid::now_v7();
    let key = format!("tenants/{A}/{category}/{id}.png");
    S3Storage::new(&env.s3)
        .put_stream(&key, "image/png", OneChunk(Some(data.to_vec())))
        .await
        .expect("objek media uji");
    sqlx::query(
        "INSERT INTO media_assets (tenant_id, id, category, kind, content_type, ext, size_bytes,
                                   storage_key, created_by)
         SELECT $1::uuid, $2, $5, 'image', 'image/png', 'png', $3, $4, id
           FROM users WHERE tenant_id = $1::uuid ORDER BY created_at, id LIMIT 1",
    )
    .bind(A)
    .bind(id)
    .bind(i64::try_from(data.len()).expect("ukuran"))
    .bind(&key)
    .bind(category)
    .execute(&mut env.superuser().await)
    .await
    .expect("baris media uji");
    id.to_string()
}

/// URL media bertanda tangan [`MEDIA_URL_SECRET`] untuk `tenant`, berlaku sampai `expires_at`.
pub fn media_url(tenant: &str, media: &str, expires_at: time::OffsetDateTime) -> String {
    let tenant = domain::tenant::TenantId::from_uuid(Uuid::parse_str(tenant).expect("tenant"));
    let media = domain::media::MediaAssetId::from_uuid(Uuid::parse_str(media).expect("media"));
    MediaUrls::new(MEDIA_URL_SECRET)
        .expect("kunci media uji")
        .sign(tenant, media, expires_at)
        .url
}
