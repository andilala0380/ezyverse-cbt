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
use serde_json::Value;
use shared::config::{JwtConfig, KekConfig, PasswordHashConfig, Secret};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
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
const REFRESH_SECRET: &str = "rahasia-segar-uji-0123456789abcdef";
pub const ACCESS_TTL_SECS: u64 = 43_200;
pub const REFRESH_TTL_SECS: u64 = 604_800;
/// Node aplikasi per lingkungan uji (F0-11: login serentak di 3 node).
pub const NODES: usize = 3;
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
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Env {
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
        let (app, addr) = node(&pg_base, &redis_url, &hasher, ws).await;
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
    }
}

/// Satu node aplikasi, dirakit lewat composition root yang sama dengan `main`; parameter argon2id
/// kecil agar uji cepat.
async fn node(
    pg_base: &str,
    redis_url: &str,
    hasher: &PasswordHasher,
    ws: HubConfig,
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
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let addr = listener.local_addr().expect("alamat");
    let served = app.router.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            served.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    });
    (app, addr)
}
