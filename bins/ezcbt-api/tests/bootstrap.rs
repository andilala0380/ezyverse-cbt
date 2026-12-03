//! F0-06 ujung ke ujung: router `/api/v1` dengan `PgTenantDirectory` (PostgreSQL 18 asli, peran
//! `ezcbt_app`) dan `DragonflyHostCache` (Dragonfly asli) lewat testcontainers. Tenant dari seed
//! dev (sintetis); password dan kunci JWT sintetis.

use std::sync::Arc;
use std::time::Duration;

use api::auth::jwt::{AUDIENCE, AccessTokenVerifier, ISSUER};
use api::router::router;
use api::tenancy::TenancyState;
use application::tenancy::{GetTenantProfile, ResolveTenant};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{AUTHORIZATION, HOST};
use axum::http::{Request, StatusCode};
use fred::clients::Client;
use fred::interfaces::KeysInterface as _;
use infrastructure::dragonfly::{self, DragonflyHostCache};
use infrastructure::postgres::{PgTenantDirectory, connect_pool};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use tower::ServiceExt as _;

const BOOTSTRAP_SQL: &str = include_str!("../../../crates/migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: &str = "0193a000-0000-7000-8000-00000000a001";
const HOST_A: &str = "sekolah-a.goschool.id";
const HOST_B: &str = "sekolah-b.goschool.id";
const SECRET: &[u8] = b"rahasia-akses-uji-0123456789abcdef";

struct Env {
    _postgres: ContainerAsync<GenericImage>,
    dragonfly: ContainerAsync<GenericImage>,
    pg_base: String,
    redis: Client,
    app: Router,
}

impl Env {
    fn url(&self, user: &str) -> String {
        format!("postgres://{user}:uji-{user}@{}/ezcbt", self.pg_base)
    }

    async fn call(&self, host: &str, token: Option<&str>) -> (StatusCode, Value) {
        let mut request = Request::get("/api/v1/bootstrap").header(HOST, host);
        if let Some(token) = token {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("router");
        let status = response.status();
        let body = to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("body");
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn cached(&self, host: &str) -> bool {
        self.redis
            .exists::<i64, _>(format!("host:{host}"))
            .await
            .expect("exists")
            == 1
    }
}

async fn setup() -> Env {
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
            .start()
            .await
            .expect("kontainer dragonfly");

    let pg_base = format!(
        "{}:{}",
        postgres.get_host().await.expect("host"),
        postgres.get_host_port_ipv4(5432).await.expect("port")
    );
    let url = |user: &str| format!("postgres://{user}:uji-{user}@{pg_base}/ezcbt");
    let mut su = PgConnection::connect(&url("postgres"))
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
    let migrator = connect_pool(&url("ezcbt_migrator"), 1, 0)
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

    // Perakitan sama dengan `main`.
    let directory = PgTenantDirectory::new(
        connect_pool(&url("ezcbt_app"), 2, 0)
            .await
            .expect("pool app"),
    );
    let tenancy = TenancyState::new(
        ResolveTenant::new(
            directory.clone(),
            DragonflyHostCache::new(redis.clone(), 300),
        ),
        Arc::new(AccessTokenVerifier::new(SECRET).expect("kunci uji")),
        Some("konsol.goschool.id"),
        "goschool.id",
    );
    let app = router(tenancy, GetTenantProfile::new(directory));

    Env {
        _postgres: postgres,
        dragonfly: dragonfly_container,
        pg_base,
        redis,
        app,
    }
}

fn token(tid: &str) -> String {
    let claims = json!({
        "iss": ISSUER,
        "aud": AUDIENCE,
        "sub": "0193a000-0000-7000-8000-000000000101",
        "tid": tid,
        "exp": 4_102_444_800_u64,
    });
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(SECRET).expect("kunci uji"),
    )
    .expect("token uji")
}

#[tokio::test]
async fn bootstrap_per_host_dan_host_tak_dikenal() {
    let env = setup().await;

    let (status, body) = env.call(HOST_A, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["kind"], "tenant");
    assert_eq!(body["tenant"]["name"], "SMA Contoh A");
    assert_eq!(body["tenant"]["timezone"], "Asia/Jakarta");
    assert_eq!(body["tenant"]["logo_url"], Value::Null);

    let (status, body) = env
        .call(&format!("{}:8080", HOST_B.to_uppercase()), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tenant"]["name"], "SMP Contoh B");
    assert_eq!(body["tenant"]["timezone"], "Asia/Makassar");

    for host in ["goschool.id", "konsol.goschool.id"] {
        let (status, body) = env.call(host, None).await;
        assert_eq!(status, StatusCode::OK, "{host}");
        assert_eq!(body["tenant"], Value::Null, "{host}");
    }

    let (status, body) = env.call("tidak-ada.goschool.id", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
    assert_eq!(body.get("tenant"), None, "tanpa informasi tenant");
    assert!(!env.cached("tidak-ada.goschool.id").await);
}

#[tokio::test]
async fn token_tenant_a_di_host_b_401_tanpa_query_data_tenant() {
    let env = setup().await;

    let (status, body) = env.call(HOST_B, Some(&token(A))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "tenant_mismatch");
    // Cache baru ditulis setelah `settings_version` (query `TenantTx` pertama); kunci yang tidak
    // ada berarti resolusi berhenti sebelum data tenant B dibaca.
    assert!(!env.cached(HOST_B).await);

    let (status, body) = env.call(HOST_A, Some(&token(A))).await;
    assert_eq!(status, StatusCode::OK, "token sendiri");
    assert_eq!(body["kind"], "tenant");
}

#[tokio::test]
async fn resolusi_berikutnya_dari_cache_dragonfly() {
    let env = setup().await;
    assert_eq!(env.call(HOST_A, None).await.0, StatusCode::OK);
    assert!(env.cached(HOST_A).await);

    // Host dihapus dari database: selama TTL, resolusi tetap dari cache (Q-032).
    let mut su = PgConnection::connect(&env.url("postgres"))
        .await
        .expect("superuser");
    sqlx::raw_sql("DELETE FROM tenant_domains WHERE host = 'sekolah-a.goschool.id';")
        .execute(&mut su)
        .await
        .expect("hapus domain");
    assert_eq!(env.call(HOST_A, None).await.0, StatusCode::OK);

    // Kunci dihapus (seperti tugas pengubah domain/status): resolusi kembali ke database.
    env.redis
        .del::<i64, _>(format!("host:{HOST_A}"))
        .await
        .expect("del");
    assert_eq!(env.call(HOST_A, None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn dragonfly_mati_resolusi_jatuh_ke_postgresql() {
    let env = setup().await;
    env.dragonfly.stop().await.expect("hentikan dragonfly");

    // Batas `DRAGONFLY_COMMAND_TIMEOUT_MS` (Q-035) mencegah request menggantung.
    let (status, body) = tokio::time::timeout(Duration::from_secs(5), env.call(HOST_A, None))
        .await
        .expect("request tidak menggantung");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tenant"]["name"], "SMA Contoh A");
}
