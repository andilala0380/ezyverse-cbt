//! F0-11: satu perangkat aktif per siswa (BE §8.4; PRD AUTH-03, AUTH-09; Q-040) di 3 node yang
//! berbagi PostgreSQL dan Dragonfly. F0-27: kunci `session` yang hilang dan TTL-nya saat refresh
//! (ADR-0008).

use std::time::Duration;

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, HOST};
use axum::http::{Request, StatusCode};
use fred::interfaces::{
    EventInterface as _, HashesInterface as _, KeysInterface as _, PubsubInterface as _,
};
use fred::types::Expiration;
use infrastructure::dragonfly;
use serde_json::{Value, json};

use crate::support::{A, Env, HOST_A, NODES, REFRESH_TTL_SECS, Reply, setup};

const PASSWORD: &str = "kata-sandi-uji-1";

fn login_request(device: &str) -> Request<Body> {
    let body = json!({
        "username": "siswa-a",
        "password": PASSWORD,
        "device_id": device,
        "device_label": "Chrome · Android",
    });
    Request::post("/api/v1/auth/login")
        .header(HOST, HOST_A)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .expect("request")
}

impl Env {
    async fn login_on(&self, node: usize, device: &str) -> Reply {
        self.send_to(node, login_request(device)).await
    }

    async fn text(&self, sql: &'static str) -> Option<String> {
        sqlx::query_scalar::<_, Option<String>>(sql)
            .fetch_optional(&mut self.superuser().await)
            .await
            .expect("query")
            .flatten()
    }

    async fn active_sessions(&self) -> Vec<String> {
        sqlx::query_scalar::<_, String>(
            "SELECT id::text FROM sessions
             WHERE revoked_at IS NULL AND expires_at > now() ORDER BY id",
        )
        .fetch_all(&mut self.superuser().await)
        .await
        .expect("sesi aktif")
    }

    /// Perangkat terhubung (heartbeat WebSocket, F0-19).
    async fn presence(&self, user: &str, device: &str) {
        let () = self
            .redis
            .set(
                format!("t:{A}:presence:{user}"),
                device,
                Some(Expiration::EX(45)),
                None,
                false,
            )
            .await
            .expect("presence");
    }

    async fn registry_sid(&self, user: &str) -> Option<String> {
        self.redis
            .hget(format!("t:{A}:session:{user}"), "sid")
            .await
            .expect("kunci session")
    }
}

fn bearer(access: &str) -> String {
    format!("Bearer {access}")
}

fn access_token(reply: &Reply) -> String {
    reply.body["access_token"]
        .as_str()
        .expect("access_token")
        .to_owned()
}

fn refresh_cookie(reply: &Reply) -> String {
    reply
        .headers
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .expect("cookie refresh")
        .to_owned()
}

async fn logout(env: &Env, node: usize, access: &str) -> Reply {
    env.send_to(
        node,
        Request::post("/api/v1/auth/logout")
            .header(HOST, HOST_A)
            .header(AUTHORIZATION, bearer(access))
            .body(Body::empty())
            .expect("request"),
    )
    .await
}

async fn refresh(env: &Env, node: usize, cookie: &str) -> Reply {
    env.send_to(
        node,
        Request::post("/api/v1/auth/refresh")
            .header(HOST, HOST_A)
            .header(COOKIE, cookie)
            .body(Body::empty())
            .expect("request"),
    )
    .await
}

#[tokio::test]
async fn perangkat_lain_ditolak_selama_perangkat_pertama_terhubung() {
    let env = setup().await;
    let user = env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let first = env.login_on(0, "perangkat-a").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    env.presence(&user, "perangkat-a").await;

    let reply = env.login_on(1, "perangkat-b").await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.body["code"], "account_in_use");
    let active = env.active_sessions().await;
    assert_eq!(active.len(), 1, "login yang ditolak tidak membuat sesi");

    // Perangkat yang sama boleh login lagi; sesi sebelumnya dicabut.
    let again = env.login_on(2, "perangkat-a").await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    let now_active = env.active_sessions().await;
    assert_eq!(now_active.len(), 1);
    assert_ne!(now_active, active);
    assert_eq!(env.registry_sid(&user).await, now_active.first().cloned());
}

#[tokio::test]
async fn login_baru_mencabut_sesi_lama_dan_mengirim_force_logout() {
    let env = setup().await;
    let user = env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let listener = dragonfly::connect(&env.redis_url, Duration::from_millis(500))
        .await
        .expect("klien pendengar");
    let mut messages = listener.message_rx();
    listener
        .subscribe(format!("t:{A}:user:{user}"))
        .await
        .expect("subscribe");

    let old = env.login_on(0, "perangkat-a").await;
    assert_eq!(old.status, StatusCode::OK, "{}", old.body);
    let old_session = env.active_sessions().await;
    // Perangkat lama tidak terhubung: login di perangkat lain mengambil alih.
    let new = env.login_on(1, "perangkat-b").await;
    assert_eq!(new.status, StatusCode::OK, "{}", new.body);

    for node in 0..NODES {
        assert_eq!(
            logout(&env, node, &access_token(&old)).await.body["code"],
            "session_revoked",
            "access token lama di node {node}"
        );
    }
    assert_eq!(
        refresh(&env, 2, &refresh_cookie(&old)).await.body["code"],
        "session_revoked"
    );

    let message = tokio::time::timeout(Duration::from_secs(5), messages.recv())
        .await
        .expect("force_logout tiba")
        .expect("pesan");
    let envelope: Value =
        serde_json::from_str(&message.value.convert::<String>().expect("teks")).expect("json");
    assert_eq!(envelope["type"], "force_logout");
    assert_eq!(envelope["tenant_id"], A);
    assert_eq!(envelope["topic"], format!("user:{user}"));
    assert_eq!(envelope["seq"], 1);
    assert_eq!(
        envelope["data"],
        json!({ "session_id": old_session.first().expect("sesi lama") })
    );
    assert!(envelope["at"].as_str().is_some_and(|at| at.ends_with('Z')));
}

#[tokio::test]
async fn tiga_node_login_bersamaan_tepat_satu_sesi_aktif() {
    let env = setup().await;
    let user = env.add_user(A, "siswa-a", PASSWORD, "active").await;
    for round in 0..20 {
        let devices: Vec<String> = (0..NODES).map(|n| format!("p{round}-{n}")).collect();
        let replies = login_all(&env, &devices).await;
        assert!(
            replies.iter().all(|r| r.status == StatusCode::OK),
            "putaran {round}: tanpa presence semua login diterima"
        );
        let active = env.active_sessions().await;
        assert_eq!(active.len(), 1, "putaran {round}: {active:?}");
        // Kunci `session` menunjuk sesi yang menang di PostgreSQL.
        assert_eq!(
            env.registry_sid(&user).await,
            active.first().cloned(),
            "putaran {round}"
        );
    }
}

/// Login serentak dari setiap node, masing-masing dengan perangkatnya.
async fn login_all(env: &Env, devices: &[String]) -> Vec<Reply> {
    let (a, b, c) = tokio::join!(
        env.login_on(0, &devices[0]),
        env.login_on(1, &devices[1]),
        env.login_on(2, &devices[2]),
    );
    vec![a, b, c]
}

#[tokio::test]
async fn logout_melepas_kunci_sehingga_perangkat_lain_langsung_login() {
    let env = setup().await;
    let user = env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let first = env.login_on(0, "perangkat-a").await;
    env.presence(&user, "perangkat-a").await;

    let reply = logout(&env, 1, &access_token(&first)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(env.registry_sid(&user).await, None);
    let presence: i64 = env
        .redis
        .exists(format!("t:{A}:presence:{user}"))
        .await
        .expect("exists");
    assert_eq!(presence, 0);

    let other = env.login_on(2, "perangkat-b").await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.body);
}

#[tokio::test]
async fn dragonfly_tidak_tersedia_login_siswa_ditolak() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;
    env.dragonfly.stop().await.expect("hentikan dragonfly");

    let reply = tokio::time::timeout(Duration::from_secs(60), env.login_on(0, "perangkat-a"))
        .await
        .expect("request tidak menggantung");
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(reply.body["code"], "internal_error");
    assert_eq!(
        env.text("SELECT count(*)::text FROM sessions").await,
        Some("0".to_owned())
    );
}

/// ADR-0008: kunci `session` hilang (data Dragonfly hilang) sementara perangkat pertama masih
/// terhubung.
#[tokio::test]
async fn kunci_session_hilang_presence_tetap_menolak_perangkat_lain() {
    let env = setup().await;
    let user = env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let first = env.login_on(0, "perangkat-a").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    env.presence(&user, "perangkat-a").await;
    let deleted: i64 = env
        .redis
        .del(format!("t:{A}:session:{user}"))
        .await
        .expect("del");
    assert_eq!(deleted, 1);

    let reply = env.login_on(1, "perangkat-b").await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.body["code"], "account_in_use");
    assert_eq!(env.active_sessions().await.len(), 1);
    assert_eq!(env.registry_sid(&user).await, None);
}

#[tokio::test]
async fn refresh_menghitung_ulang_ttl_kunci_session() {
    let env = setup().await;
    let user = env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let key = format!("t:{A}:session:{user}");
    let login = env.login_on(0, "perangkat-a").await;
    assert_eq!(login.status, StatusCode::OK, "{}", login.body);
    let shortened: i64 = env
        .redis
        .expire(key.clone(), 100, None)
        .await
        .expect("expire");
    assert_eq!(shortened, 1);

    let reply = refresh(&env, 1, &refresh_cookie(&login)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let ttl: i64 = env.redis.ttl(key).await.expect("ttl");
    let full = i64::try_from(REFRESH_TTL_SECS).expect("ttl");
    assert!((full - 10..=full).contains(&ttl), "{ttl}");
    assert_eq!(
        env.registry_sid(&user).await,
        env.active_sessions().await.first().cloned()
    );
}
