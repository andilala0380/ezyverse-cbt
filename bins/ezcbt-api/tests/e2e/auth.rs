//! F0-10: `POST /api/v1/auth/{login,refresh,logout}` dengan PostgreSQL dan Dragonfly asli.

use std::time::Duration;

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, HOST, SET_COOKIE};
use axum::http::{Request, StatusCode};
use fred::interfaces::KeysInterface as _;
use serde_json::{Value, json};

use crate::support::{
    A, ACCESS_TTL_SECS, CONSOLE_HOST, Env, HOST_A, HOST_B, REFRESH_TTL_SECS, Reply, setup,
};

/// Tenant B pada seed dev.
const B: &str = "0193a000-0000-7000-8000-00000000b001";
const PASSWORD: &str = "kata-sandi-uji-1";

fn post(host: &str, path: &str) -> axum::http::request::Builder {
    Request::post(format!("/api/v1/auth/{path}")).header(HOST, host)
}

fn json_body(value: &Value) -> Body {
    Body::from(serde_json::to_vec(value).expect("json"))
}

impl Env {
    async fn login(&self, host: &str, username: &str, password: &str) -> Reply {
        let body = json!({
            "username": username,
            "password": password,
            "device_id": "perangkat-uji",
            "device_label": "Chrome · Android",
        });
        self.send(
            post(host, "login")
                .header(CONTENT_TYPE, "application/json")
                .body(json_body(&body))
                .expect("request"),
        )
        .await
    }

    async fn refresh(&self, host: &str, refresh: Option<&str>) -> Reply {
        let mut request = post(host, "refresh");
        if let Some(refresh) = refresh {
            request = request.header(COOKIE, format!("lain=1; ezcbt_refresh={refresh}"));
        }
        self.send(request.body(Body::empty()).expect("request"))
            .await
    }

    async fn logout(&self, host: &str, access: &str) -> Reply {
        self.send(
            post(host, "logout")
                .header(AUTHORIZATION, format!("Bearer {access}"))
                .body(Body::empty())
                .expect("request"),
        )
        .await
    }

    async fn scalar(&self, sql: &'static str) -> Option<String> {
        sqlx::query_scalar::<_, Option<String>>(sql)
            .fetch_one(&mut self.superuser().await)
            .await
            .expect("query")
    }
}

impl Reply {
    fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or_default()
    }

    fn set_cookie(&self) -> &str {
        self.headers
            .get(SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    /// Nilai refresh token dari `Set-Cookie`.
    fn refresh_token(&self) -> String {
        self.set_cookie()
            .split(';')
            .next()
            .and_then(|pair| pair.strip_prefix("ezcbt_refresh="))
            .expect("cookie refresh")
            .to_owned()
    }

    fn access_token(&self) -> String {
        self.body["access_token"]
            .as_str()
            .expect("access_token")
            .to_owned()
    }
}

#[tokio::test]
async fn login_berhasil_respons_dan_cookie() {
    let env = setup().await;
    let id = env.add_user(A, "siswa-a", PASSWORD, "active").await;

    let reply = env.login(HOST_A, "siswa-a", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let access = reply.access_token();
    assert_eq!(
        reply.body,
        json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": ACCESS_TTL_SECS,
            "user": { "id": id, "username": "siswa-a", "role": "siswa" },
            "role_switch_required": false,
        })
    );
    assert_eq!(
        reply.set_cookie(),
        format!(
            "ezcbt_refresh={}; Max-Age={REFRESH_TTL_SECS}; Path=/api/v1/auth; HttpOnly; Secure; \
             SameSite=Strict",
            reply.refresh_token()
        )
    );

    // Yang tersimpan hash refresh token, bukan tokennya; perangkat ikut tercatat.
    let stored = env
        .scalar("SELECT refresh_token_hash || '|' || device_label FROM sessions")
        .await
        .expect("sesi");
    assert!(!stored.contains(&reply.refresh_token()));
    assert!(stored.ends_with("|Chrome · Android"));
}

/// F0-22: riwayat login (AUD-03) dengan IP dari `X-Forwarded-For` (Q-053) dan user agent; login
/// gagal untuk akun yang ada ikut tercatat, username tidak dikenal tidak (Q-054).
#[tokio::test]
async fn login_tercatat_di_login_logs_dengan_ip_dan_user_agent() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;

    for password in ["salah", PASSWORD] {
        let body = json!({
            "username": "siswa-a",
            "password": password,
            "device_id": "perangkat-uji",
        });
        env.send(
            post(HOST_A, "login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "198.51.100.9, 203.0.113.7")
                .header("user-agent", "UA-uji")
                .body(json_body(&body))
                .expect("request"),
        )
        .await;
    }
    env.login(HOST_A, "tidak-ada", PASSWORD).await;

    let logs = env
        .scalar(
            "SELECT string_agg(concat_ws('|', outcome, host(ip), user_agent, device_id,
                                         (session_id IS NOT NULL)::text), ',' ORDER BY created_at, id)
             FROM login_logs",
        )
        .await;
    assert_eq!(
        logs.as_deref(),
        Some(
            "invalid_credentials|203.0.113.7|UA-uji|perangkat-uji|false,\
             success|203.0.113.7|UA-uji|perangkat-uji|true"
        )
    );
}

#[tokio::test]
async fn semua_kode_galat_login() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;
    env.add_user(A, "siswa-nonaktif", PASSWORD, "inactive")
        .await;
    env.add_user(A, "siswa-diblokir", PASSWORD, "blocked_violation")
        .await;

    // Field kosong dan body yang bukan JSON.
    let reply = env.login(HOST_A, "", "").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.code(), "validation_failed");
    assert_eq!(
        reply.body["details"]["fields"],
        json!([
            { "field": "username", "code": "required" },
            { "field": "password", "code": "required" },
        ])
    );
    let reply = env
        .send(
            post(HOST_A, "login")
                .header(CONTENT_TYPE, "text/plain")
                .body(Body::from("username=siswa-a"))
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.code(), "validation_failed");

    for (username, password) in [
        ("siswa-a", "salah"),
        ("tidak-ada", PASSWORD),
        // Akun nonaktif dijawab seperti kredensial salah (Q-029).
        ("siswa-nonaktif", PASSWORD),
    ] {
        let reply = env.login(HOST_A, username, password).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{username}");
        assert_eq!(reply.code(), "invalid_credentials", "{username}");
        assert!(reply.headers.get(SET_COOKIE).is_none());
    }

    let reply = env.login(HOST_A, "siswa-diblokir", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "account_blocked_violation");

    // Hash yang tersimpan dikirim sebagai password: ditolak tanpa verifikasi (SEC-009).
    let hash = env
        .scalar("SELECT password_hash FROM users WHERE username = 'siswa-a'")
        .await
        .expect("hash");
    let reply = env.login(HOST_A, "siswa-a", &hash).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.code(), "invalid_credentials");

    // Login hanya di host tenant dan host konsol; di host konsol akun tenant tidak dikenal
    // (pengguna platform, Q-099).
    let reply = env.login("goschool.id", "siswa-a", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    let reply = env.login(CONSOLE_HOST, "siswa-a", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.code(), "invalid_credentials");

    assert_eq!(
        env.scalar("SELECT count(*)::text FROM sessions").await,
        Some("0".into()),
        "tidak ada sesi dari login yang gagal"
    );
}

/// Lima gagal mengunci akun; password benar pun ditolak `account_locked`.
async fn assert_locked_after_five_failures(env: &Env) {
    for attempt in 1..=5 {
        let reply = env.login(HOST_A, "siswa-a", "salah").await;
        assert_eq!(reply.code(), "invalid_credentials", "percobaan {attempt}");
    }
    let reply = env.login(HOST_A, "siswa-a", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "account_locked");
}

#[tokio::test]
async fn lima_gagal_mengunci_akun_15_menit() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;
    env.add_user(B, "siswa-a", PASSWORD, "active").await;

    // Login berhasil menghapus hitungan: 4 gagal + berhasil + 4 gagal belum mengunci.
    for _ in 0..4 {
        env.login(HOST_A, "siswa-a", "salah").await;
    }
    assert_eq!(
        env.login(HOST_A, "siswa-a", PASSWORD).await.status,
        StatusCode::OK
    );

    assert_locked_after_five_failures(&env).await;
    let ttl: i64 = env
        .redis
        .ttl(format!("t:{A}:rl:login:siswa-a"))
        .await
        .expect("ttl");
    assert!(
        (890..=900).contains(&ttl),
        "kunci 15 menit, sisa {ttl} detik"
    );

    // Kunci per tenant: username sama di tenant lain tidak terkunci.
    assert_eq!(
        env.login(HOST_B, "siswa-a", PASSWORD).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn kunci_tetap_ditegakkan_saat_dragonfly_mati() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;
    // Resolusi host pun jatuh ke PostgreSQL (F0-06); hitungan kegagalan ke `login_attempts`.
    env.dragonfly.stop().await.expect("hentikan dragonfly");

    tokio::time::timeout(
        Duration::from_secs(60),
        assert_locked_after_five_failures(&env),
    )
    .await
    .expect("request tidak menggantung");
    let remaining = env
        .scalar(
            "SELECT extract(epoch FROM locked_until - now())::int::text FROM login_attempts
             WHERE username = 'siswa-a'",
        )
        .await
        .expect("login_attempts");
    let remaining: i64 = remaining.parse().expect("angka");
    assert!((890..=900).contains(&remaining), "sisa {remaining} detik");
}

#[tokio::test]
async fn refresh_merotasi_dan_pemakaian_ulang_mencabut_sesi() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let login = env.login(HOST_A, "siswa-a", PASSWORD).await;
    let first = login.refresh_token();

    let rotated = env.refresh(HOST_A, Some(&first)).await;
    assert_eq!(rotated.status, StatusCode::OK, "{}", rotated.body);
    assert_eq!(rotated.body["user"]["username"], "siswa-a");
    let second = rotated.refresh_token();
    assert_ne!(first, second);

    // Token lama dipakai lagi: sesi dicabut, token terbaru dan access token ikut mati.
    let reused = env.refresh(HOST_A, Some(&first)).await;
    assert_eq!(reused.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reused.code(), "session_revoked");
    assert_eq!(
        env.refresh(HOST_A, Some(&second)).await.code(),
        "session_revoked"
    );
    assert_eq!(
        env.logout(HOST_A, &rotated.access_token()).await.code(),
        "session_revoked"
    );
}

#[tokio::test]
async fn logout_mencabut_sesi_dan_menghapus_cookie() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let login = env.login(HOST_A, "siswa-a", PASSWORD).await;
    let access = login.access_token();

    let reply = env.logout(HOST_A, &access).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert!(reply.set_cookie().starts_with("ezcbt_refresh=; Max-Age=0;"));
    let ttl: i64 = env
        .redis
        .ttl(format!(
            "t:{A}:revoked:{}",
            env.scalar("SELECT id::text FROM sessions")
                .await
                .expect("sesi")
        ))
        .await
        .expect("ttl");
    assert!(ttl > 0 && ttl <= ACCESS_TTL_SECS.cast_signed(), "ttl {ttl}");

    assert_eq!(env.logout(HOST_A, &access).await.code(), "session_revoked");
    assert_eq!(
        env.refresh(HOST_A, Some(&login.refresh_token()))
            .await
            .code(),
        "session_revoked"
    );
}

#[tokio::test]
async fn token_salah_jenis_atau_tenant_lain_ditolak() {
    let env = setup().await;
    env.add_user(A, "siswa-a", PASSWORD, "active").await;
    let login = env.login(HOST_A, "siswa-a", PASSWORD).await;
    let (access, refresh) = (login.access_token(), login.refresh_token());

    // Tanpa cookie, atau access token di posisi refresh token dan sebaliknya.
    for reply in [
        env.refresh(HOST_A, None).await,
        env.refresh(HOST_A, Some(&access)).await,
        env.logout(HOST_A, &refresh).await,
        env.logout(HOST_A, "bukan-token").await,
    ] {
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(reply.code(), "token_expired");
    }

    // Token tenant A di host tenant B.
    for reply in [
        env.logout(HOST_B, &access).await,
        env.refresh(HOST_B, Some(&refresh)).await,
    ] {
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(reply.code(), "tenant_mismatch");
    }

    // Sesi tetap hidup setelah semua penolakan itu.
    assert_eq!(
        env.refresh(HOST_A, Some(&refresh)).await.status,
        StatusCode::OK
    );
}
