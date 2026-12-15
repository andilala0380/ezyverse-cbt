//! Lingkungan uji: PostgreSQL 18 asli (peran `ezcbt_app` dengan RLS) dan Dragonfly asli lewat
//! testcontainers, migrasi, seed tenant dev (sintetis), lalu router yang dirakit sama dengan `main`.
//! Setiap node juga melayani TCP lokal untuk uji WebSocket. Password, kunci JWT, dan pengguna
//! sintetis.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use api::access::{self, AccessState};
use api::auth::jwt::Tokens;
use api::auth::routes::{AuthState, routes};
use api::router::router;
use api::tenancy::TenancyState;
use api::ws::{self, Hub, HubConfig, WsState};
use application::realtime::Realtime;
use application::tenancy::{GetTenantProfile, ResolveTenant};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use fred::clients::Client;
use infrastructure::cedar::{CedarAccessReview, CedarAuthorizer, PolicyLibrary};
use infrastructure::dragonfly::{
    self, DragonflyGrantCache, DragonflyHostCache, DragonflyLoginCounter, DragonflyPublisher,
    DragonflyRevocations, DragonflySessionRegistry, DragonflyWsTickets,
};
use infrastructure::login_limiter::LoginLimiter;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{
    LocalPasswordProvider, PgLoginAttempts, PgSessionRoleStore, PgSessionStore, PgTenantDirectory,
    connect_pool,
};
use serde_json::Value;
use shared::config::{JwtConfig, PasswordHashConfig, Secret};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use tower::ServiceExt as _;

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
    hasher: PasswordHasher,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Env {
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

    /// Pengguna sintetis dengan hash argon2id dari `password`. `ezcbt_app` tidak boleh INSERT ke
    /// `users`, jadi lewat superuser. Mengembalikan ID pengguna.
    pub async fn add_user(
        &self,
        tenant: &str,
        username: &str,
        password: &str,
        status: &str,
    ) -> String {
        let hash = self.hasher.hash(password.to_owned()).await.expect("hash");
        sqlx::query_scalar::<_, String>(
            "INSERT INTO users (tenant_id, id, username, password_hash, role, status)
             VALUES ($1::uuid, gen_random_uuid(), $2, $3, 'siswa', $4)
             RETURNING id::text",
        )
        .bind(tenant)
        .bind(username)
        .bind(&hash)
        .bind(status)
        .fetch_one(&mut self.superuser().await)
        .await
        .expect("tambah pengguna")
    }
}

fn url(base: &str, user: &str) -> String {
    format!("postgres://{user}:uji-{user}@{base}/ezcbt")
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
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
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
    for _ in 0..NODES {
        let (router, hub, addr) = node(&pg_base, &redis_url, &hasher, ws).await;
        nodes.push(router);
        hubs.push(hub);
        addrs.push(addr);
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
        hasher,
    }
}

/// Satu node aplikasi, dirakit sama dengan `main`; parameter argon2id kecil agar uji cepat.
async fn node(
    pg_base: &str,
    redis_url: &str,
    hasher: &PasswordHasher,
    ws: HubConfig,
) -> (Router, Hub, SocketAddr) {
    let pool = connect_pool(&url(pg_base, "ezcbt_app"), 4, 0)
        .await
        .expect("pool app");
    let redis = dragonfly::connect(redis_url, Duration::from_millis(500))
        .await
        .expect("klien dragonfly");
    let tokens = Arc::new(
        Tokens::new(&JwtConfig {
            access_secret: Secret::new(ACCESS_SECRET.to_owned()),
            refresh_secret: Secret::new(REFRESH_SECRET.to_owned()),
            access_ttl_secs: ACCESS_TTL_SECS,
            refresh_ttl_secs: REFRESH_TTL_SECS,
        })
        .expect("kunci uji"),
    );
    let policies = Arc::new(PolicyLibrary::embedded().expect("kebijakan Cedar"));
    let authorizer = Arc::new(CedarAuthorizer::new(
        pool.clone(),
        DragonflyGrantCache::new(redis.clone()),
        Arc::clone(&policies),
    ));
    let sessions = PgSessionStore::new(pool.clone());
    let registry = DragonflySessionRegistry::new(redis.clone(), tokens.refresh_ttl());
    let (subscriber, messages) = dragonfly::subscriber(redis_url, Duration::from_millis(500))
        .await
        .expect("subscriber dragonfly");
    let hub = Hub::new(
        Realtime::new(
            DragonflyWsTickets::new(redis.clone()),
            sessions.clone(),
            DragonflyRevocations::new(redis.clone()),
            registry.clone(),
            PgSessionRoleStore::new(pool.clone()),
            sessions.clone(),
        ),
        subscriber,
        ws,
    );
    tokio::spawn(hub.clone().run(messages));
    let auth = AuthState::new(
        LocalPasswordProvider::new(pool.clone(), hasher.clone()),
        LoginLimiter::new(
            DragonflyLoginCounter::new(redis.clone()),
            PgLoginAttempts::new(pool.clone()),
        ),
        sessions,
        DragonflyRevocations::new(redis.clone()),
        registry,
        DragonflyPublisher::new(redis.clone()),
        Arc::clone(&tokens),
        PgSessionRoleStore::new(pool.clone()),
        Arc::clone(&authorizer),
    );
    let review = AccessState::new(
        CedarAccessReview::new(pool.clone(), policies),
        authorizer,
        auth.authenticator(),
    );
    let realtime = ws::routes(WsState::new(hub.clone(), auth.authenticator()));
    let directory = PgTenantDirectory::new(pool);
    let tenancy = TenancyState::new(
        ResolveTenant::new(directory.clone(), DragonflyHostCache::new(redis, 300)),
        tokens,
        Some("konsol.goschool.id"),
        "goschool.id",
    );
    let app = router(
        tenancy,
        GetTenantProfile::new(directory),
        routes(auth).merge(access::routes(review)).merge(realtime),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let addr = listener.local_addr().expect("alamat");
    let served = app.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            served.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    });
    (app, hub, addr)
}
