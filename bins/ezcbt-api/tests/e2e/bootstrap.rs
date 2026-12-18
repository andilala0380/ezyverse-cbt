//! F0-06: `GET /api/v1/bootstrap` dengan `PgTenantDirectory` dan `DragonflyHostCache` asli.

use std::time::Duration;

use api::auth::jwt::{AUDIENCE, ISSUER};
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, HOST};
use axum::http::{Request, StatusCode};
use fred::interfaces::KeysInterface as _;
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::{Value, json};

use crate::support::{A, ACCESS_SECRET, Env, HOST_A, HOST_B, setup};

impl Env {
    async fn call(&self, host: &str, token: Option<&str>) -> (StatusCode, Value) {
        let mut request = Request::get("/api/v1/bootstrap").header(HOST, host);
        if let Some(token) = token {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        let reply = self
            .send(request.body(Body::empty()).expect("request"))
            .await;
        (reply.status, reply.body)
    }

    async fn cached(&self, host: &str) -> bool {
        self.redis
            .exists::<i64, _>(format!("host:{host}"))
            .await
            .expect("exists")
            == 1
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
        &EncodingKey::from_secret(ACCESS_SECRET.as_bytes()).expect("kunci uji"),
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
    assert_eq!(
        body["console_host"], "konsol.goschool.id",
        "asal serah token (Q-107)"
    );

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
        assert_eq!(body["console_host"], Value::Null, "{host}");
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
    let mut su = env.superuser().await;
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
