//! F0-18: konsol platform (PLT-01, PLT-04) dengan PostgreSQL dan Dragonfly asli: login pengguna
//! platform di host konsol (Q-099, Q-105), provisioning tenant (Q-102), perubahan status (Q-104),
//! impersonasi (Q-101), dan peran `support` yang dikunci (Q-101, Q-059).

use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, HOST, SET_COOKIE};
use axum::http::{Method, Request, StatusCode};
use domain::authz::catalog::SYSTEM_ROLES;
use domain::identity::UserRole;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{PASSWORD, login, seed};
use crate::support::{A, CONSOLE_HOST, Env, HOST_A, HOST_B, Reply, setup};

const SUPER: &str = "super_admin_platform";
const SUPPORT: &str = "support_platform";

fn call(
    method: Method,
    host: &str,
    path: &str,
    access: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, host);
    if let Some(access) = access {
        request = request.header(AUTHORIZATION, format!("Bearer {access}"));
    }
    match body {
        Some(body) => request
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).expect("json"))),
        None => request.body(Body::empty()),
    }
    .expect("request")
}

fn refresh_cookie(reply: &Reply) -> String {
    reply
        .headers
        .get(SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookie| cookie.split(';').next())
        .expect("cookie refresh")
        .to_owned()
}

impl Env {
    async fn login_at(&self, host: &str, username: &str, password: &str) -> Reply {
        self.send(call(
            Method::POST,
            host,
            "/api/v1/auth/login",
            None,
            Some(
                json!({ "username": username, "password": password, "device_id": "perangkat-uji" }),
            ),
        ))
        .await
    }

    /// Pengguna platform baru beserta access token-nya.
    async fn platform_user(&self, username: &str, role: &str) -> (String, String) {
        let id = self.add_platform_user(username, PASSWORD, role).await;
        let reply = self.login_at(CONSOLE_HOST, username, PASSWORD).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        let access = reply.body["access_token"]
            .as_str()
            .expect("token")
            .to_owned();
        (id, access)
    }

    async fn console(
        &self,
        method: Method,
        path: &str,
        access: &str,
        body: Option<Value>,
    ) -> Reply {
        self.send(call(method, CONSOLE_HOST, path, Some(access), body))
            .await
    }

    async fn count(&self, sql: &str, binds: &[&str]) -> i64 {
        let mut query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()));
        for bind in binds {
            query = query.bind(*bind);
        }
        query
            .fetch_one(&mut self.superuser().await)
            .await
            .expect("hitung")
    }
}

fn field_codes(reply: &Reply) -> Vec<(String, String)> {
    reply.body["details"]["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|field| {
            (
                field["field"].as_str().unwrap_or_default().to_owned(),
                field["code"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn tenant_baru_siap_login_kurang_dari_satu_menit() {
    let env = setup().await;
    // Katalog izin untuk seed peran sistem tenant baru.
    seed(&env).await;
    let (_, access) = env.platform_user("ops-super", SUPER).await;

    let plans = env
        .console(Method::GET, "/api/v1/platform/plans", &access, None)
        .await;
    assert_eq!(plans.status, StatusCode::OK, "{}", plans.body);
    let plan = plans.body["items"]
        .as_array()
        .expect("paket")
        .iter()
        .find(|plan| plan["code"] == "pro")
        .expect("paket pro")["id"]
        .clone();

    let started = Instant::now();
    let body = json!({
        "slug": "sekolah-c",
        "npsn": "T0000003",
        "name": "SMK Contoh C",
        "timezone": "Asia/Jayapura",
        "education_level": "smk",
        "plan_id": plan,
        "admin_username": "admin-c",
    });
    let created = env
        .console(
            Method::POST,
            "/api/v1/platform/tenants",
            &access,
            Some(body.clone()),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let tenant = created.body["tenant"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    assert_eq!(created.body["tenant"]["status"], "trial");
    assert_eq!(
        created.body["tenant"]["default_host"],
        "sekolah-c.goschool.id"
    );
    assert_eq!(created.body["admin"]["username"], "admin-c");
    let password = created.body["admin"]["password"]
        .as_str()
        .expect("password admin")
        .to_owned();
    assert_eq!(password.len(), 20);

    let admin = env
        .login_at("sekolah-c.goschool.id", "admin-c", &password)
        .await;
    assert_eq!(admin.status, StatusCode::OK, "{}", admin.body);
    assert!(started.elapsed() < Duration::from_secs(60));
    let token = admin.body["access_token"].as_str().expect("token");
    let me = env
        .send(call(
            Method::GET,
            "sekolah-c.goschool.id",
            "/api/v1/auth/me",
            Some(token),
            None,
        ))
        .await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["user"]["role"], "admin_sekolah");
    assert!(
        me.body["permissions"]
            .as_array()
            .expect("izin")
            .iter()
            .any(|permission| permission["key"] == "access:manage"),
        "{}",
        me.body
    );

    // Peran sistem akun + peran support, pengaturan, dan audit tanpa password.
    let roles = env
        .count(
            "SELECT count(*) FROM roles WHERE tenant_id = $1::uuid AND is_system",
            &[&tenant],
        )
        .await;
    assert_eq!(
        roles,
        i64::try_from(SYSTEM_ROLES.len() + 1).expect("jumlah")
    );
    let settings = env
        .count(
            "SELECT count(*) FROM tenant_settings WHERE tenant_id = $1::uuid",
            &[&tenant],
        )
        .await;
    assert_eq!(settings, 1);
    let audited = env
        .count(
            "SELECT count(*) FROM platform_audit_logs
              WHERE tenant_id = $1::uuid AND action = 'platform:tenant_create'
                AND position($2 in details::text) = 0",
            &[&tenant, &password],
        )
        .await;
    assert_eq!(audited, 1);

    // Slug (beserta subdomainnya) dan NPSN unik.
    let mut npsn_only = body.clone();
    npsn_only["slug"] = json!("sekolah-d");
    let again = env
        .console(
            Method::POST,
            "/api/v1/platform/tenants",
            &access,
            Some(npsn_only),
        )
        .await;
    assert_eq!(
        again.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        again.body
    );
    assert_eq!(
        field_codes(&again),
        [("npsn".to_owned(), "taken".to_owned())]
    );
    let mut slug_only = body.clone();
    slug_only["npsn"] = json!("T0000004");
    let again = env
        .console(
            Method::POST,
            "/api/v1/platform/tenants",
            &access,
            Some(slug_only),
        )
        .await;
    assert_eq!(
        field_codes(&again),
        [("slug".to_owned(), "taken".to_owned())]
    );
    let mut invalid = body;
    invalid["slug"] = json!("-salah");
    invalid["plan_id"] = json!("bukan-uuid");
    let invalid = env
        .console(
            Method::POST,
            "/api/v1/platform/tenants",
            &access,
            Some(invalid),
        )
        .await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    let codes = field_codes(&invalid);
    assert!(
        codes.contains(&("slug".to_owned(), "invalid".to_owned())),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("plan_id".to_owned(), "invalid".to_owned())),
        "{codes:?}"
    );

    // Daftar terbaru dahulu, berhalaman.
    let list = env
        .console(
            Method::GET,
            "/api/v1/platform/tenants?limit=2",
            &access,
            None,
        )
        .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body["items"][0]["slug"], "sekolah-c");
    let cursor = list.body["next_cursor"].as_str().expect("kursor");
    let rest = env
        .console(
            Method::GET,
            &format!("/api/v1/platform/tenants?limit=2&cursor={cursor}"),
            &access,
            None,
        )
        .await;
    assert_eq!(rest.body["items"].as_array().expect("sisa").len(), 1);
    assert!(rest.body["next_cursor"].is_null());
    let trial = env
        .console(
            Method::GET,
            "/api/v1/platform/tenants?status=active",
            &access,
            None,
        )
        .await;
    assert_eq!(trial.body["items"].as_array().expect("aktif").len(), 0);
}

#[tokio::test]
async fn status_tenant_mengikuti_transisi_dan_cache_host_dikosongkan() {
    let env = setup().await;
    let (_, access) = env.platform_user("ops-super", SUPER).await;
    let path = format!("/api/v1/platform/tenants/{A}");
    let patch = |status: &'static str| {
        let (env, access, path) = (&env, access.clone(), path.clone());
        async move {
            env.console(
                Method::PATCH,
                &path,
                &access,
                Some(json!({ "status": status })),
            )
            .await
        }
    };

    // Resolusi host masuk cache.
    let bootstrap = env
        .send(call(Method::GET, HOST_A, "/api/v1/bootstrap", None, None))
        .await;
    assert_eq!(bootstrap.status, StatusCode::OK);

    for status in ["active", "suspended"] {
        let reply = patch(status).await;
        assert_eq!(reply.status, StatusCode::OK, "{status}: {}", reply.body);
        assert_eq!(reply.body["status"], status);
    }
    let back = patch("trial").await;
    assert_eq!(back.status, StatusCode::CONFLICT, "{}", back.body);
    assert_eq!(back.body["code"], "invalid_transition");
    assert_eq!(
        back.body["details"],
        json!({ "from": "suspended", "to": "trial" })
    );

    let renamed = env
        .console(
            Method::PATCH,
            &path,
            &access,
            Some(json!({ "name": "SMA Contoh A Baru" })),
        )
        .await;
    assert_eq!(renamed.body["name"], "SMA Contoh A Baru");
    assert_eq!(renamed.body["status"], "suspended");

    let ended = patch("terminated").await;
    assert_eq!(ended.status, StatusCode::OK, "{}", ended.body);
    // Kunci `host:*` dihapus: host langsung menjawab 410 tanpa menunggu TTL.
    let gone = env
        .send(call(Method::GET, HOST_A, "/api/v1/bootstrap", None, None))
        .await;
    assert_eq!(gone.status, StatusCode::GONE, "{}", gone.body);
    assert_eq!(patch("active").await.status, StatusCode::CONFLICT);

    let audited = env
        .count(
            "SELECT count(*) FROM platform_audit_logs
              WHERE tenant_id = $1::uuid AND action = 'platform:tenant_update'",
            &[A],
        )
        .await;
    assert_eq!(audited, 4);

    let missing = env
        .console(
            Method::PATCH,
            "/api/v1/platform/tenants/0193a000-0000-7000-8000-00000000f001",
            &access,
            Some(json!({ "status": "active" })),
        )
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn impersonasi_tercatat_hanya_peran_support_dan_tanpa_tulis() {
    let env = setup().await;
    seed(&env).await;
    let (support, access) = env.platform_user("ops-support", SUPPORT).await;
    let path = format!("/api/v1/platform/tenants/{A}/impersonate");

    let blank = env
        .console(
            Method::POST,
            &path,
            &access,
            Some(json!({ "reason": "   " })),
        )
        .await;
    assert_eq!(
        blank.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        blank.body
    );
    assert_eq!(
        field_codes(&blank),
        [("reason".to_owned(), "required".to_owned())]
    );

    let started = env
        .console(
            Method::POST,
            &path,
            &access,
            Some(json!({ "reason": "Tiket dukungan 42" })),
        )
        .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    let expires_in = started.body["expires_in"].as_u64().expect("expires_in");
    assert!((3_590..=3_600).contains(&expires_in), "{expires_in}");
    assert_eq!(started.body["tenant"]["id"], A);
    let token = started.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned();

    // Pelaku tercatat di kedua log (Q-050).
    let session: String = sqlx::query_scalar(
        "SELECT id::text FROM impersonation_sessions
          WHERE platform_user_id = $1::uuid AND tenant_id = $2::uuid
            AND reason = 'Tiket dukungan 42' AND ends_at = started_at + interval '60 minutes'",
    )
    .bind(&support)
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("sesi impersonasi");
    let platform_log = env
        .count(
            "SELECT count(*) FROM platform_audit_logs
              WHERE action = 'platform:impersonate' AND actor_platform_user_id = $1::uuid
                AND tenant_id = $2::uuid AND impersonation_session_id = $3::uuid",
            &[&support, A, &session],
        )
        .await;
    assert_eq!(platform_log, 1);
    let tenant_log = env
        .count(
            "SELECT count(*) FROM audit_logs
              WHERE tenant_id = $2::uuid AND action = 'platform:impersonate'
                AND actor_kind = 'platform_user' AND actor_id = $1::uuid
                AND impersonation_session_id = $3::uuid",
            &[&support, A, &session],
        )
        .await;
    assert_eq!(tenant_log, 1);

    let tenant = |method: Method, path: &str, body: Option<Value>| {
        call(method, HOST_A, path, Some(&token), body)
    };
    let me = env.send(tenant(Method::GET, "/api/v1/auth/me", None)).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["user"]["id"], support.as_str());
    assert_eq!(me.body["user"]["username"], "ops-support");
    assert_eq!(me.body["user"]["role"], "support");
    assert!(
        me.body["impersonation"]["ends_at"].is_string(),
        "{}",
        me.body
    );
    let keys: Vec<&str> = me.body["permissions"]
        .as_array()
        .expect("izin")
        .iter()
        .filter_map(|permission| permission["key"].as_str())
        .collect();
    assert!(keys.contains(&"access:review"), "{keys:?}");
    assert!(!keys.contains(&"access:manage"), "{keys:?}");

    // DSD impersonasi: hanya peran support yang aktif dan tidak dapat diganti.
    let roles = env
        .send(tenant(Method::GET, "/api/v1/auth/session/roles", None))
        .await;
    assert_eq!(roles.status, StatusCode::OK, "{}", roles.body);
    let listed = roles.body["roles"].as_array().expect("peran");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["key"], "support");
    assert_eq!(listed[0]["active"], true);
    let switch = env
        .send(tenant(
            Method::PUT,
            "/api/v1/auth/session/roles",
            Some(json!({ "role_ids": [listed[0]["id"]] })),
        ))
        .await;
    assert_eq!(switch.status, StatusCode::CONFLICT, "{}", switch.body);
    assert_eq!(switch.body["code"], "constraint_violation");
    assert_eq!(switch.body["details"]["constraint"], "dsd_impersonation");

    let review = env
        .send(tenant(
            Method::GET,
            "/api/v1/admin/access/review/permissions/access:review",
            None,
        ))
        .await;
    assert_eq!(review.status, StatusCode::OK, "{}", review.body);
    let manage = env
        .send(tenant(Method::GET, "/api/v1/admin/access/policies", None))
        .await;
    assert_eq!(manage.status, StatusCode::FORBIDDEN, "{}", manage.body);
    // Ekspor data ditolak (ABAC-04, Q-176), sebelum ujiannya dicari.
    let export = format!("/api/v1/admin/exams/{}/violations/export", Uuid::now_v7());
    let export = env
        .send(tenant(Method::POST, &export, Some(json!({}))))
        .await;
    assert_eq!(export.status, StatusCode::FORBIDDEN, "{}", export.body);
    assert_eq!(export.body["details"]["permission"], "exports:create");
    // Begitu juga membuka password Kartu Login (Q-183): seluruh permintaan, bukan per siswa.
    let reveal = env
        .send(tenant(
            Method::POST,
            "/api/v1/admin/students/credentials/reveal",
            Some(json!({ "student_ids": [Uuid::now_v7().to_string()] })),
        ))
        .await;
    assert_eq!(reveal.status, StatusCode::FORBIDDEN, "{}", reveal.body);
    assert_eq!(reveal.body["details"]["permission"], "credentials:decrypt");
    // Profil sekolah hanya diubah staf sekolah (Q-184).
    let logo = "/api/v1/admin/settings/school-profile/logo";
    let logo = env.send(tenant(Method::DELETE, logo, None)).await;
    assert_eq!(logo.status, StatusCode::FORBIDDEN, "{}", logo.body);
    assert_eq!(logo.body["details"]["permission"], "settings:update");
    let ticket = env
        .send(tenant(Method::POST, "/api/v1/ws/ticket", None))
        .await;
    assert_eq!(ticket.status, StatusCode::FORBIDDEN, "{}", ticket.body);
    assert_eq!(ticket.body["code"], "forbidden");

    // Lonceng dapat dibaca, tetapi tidak ada penanda baca untuk staf platform (Q-173).
    let bell = env
        .send(tenant(Method::GET, "/api/v1/admin/notifications", None))
        .await;
    assert_eq!(bell.status, StatusCode::OK, "{}", bell.body);
    assert_eq!(bell.body["unread"], 0);
    let read = env
        .send(tenant(
            Method::POST,
            "/api/v1/admin/notifications/read",
            Some(json!({ "up_to": Uuid::now_v7().to_string() })),
        ))
        .await;
    assert_eq!(read.status, StatusCode::NO_CONTENT, "{}", read.body);
    let marks: i64 = sqlx::query_scalar("SELECT count(*) FROM notification_reads")
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("penanda baca");
    assert_eq!(marks, 0);

    // Token impersonasi terikat ke tenantnya.
    let other = env
        .send(call(
            Method::GET,
            HOST_B,
            "/api/v1/auth/me",
            Some(&token),
            None,
        ))
        .await;
    assert_eq!(other.status, StatusCode::UNAUTHORIZED);
    assert_eq!(other.body["code"], "tenant_mismatch");

    // Logout tidak mengakhiri impersonasi; sesi berakhir di `ends_at` (Q-101, Q-105).
    let logout = env
        .send(tenant(Method::POST, "/api/v1/auth/logout", None))
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);
    let still = env.send(tenant(Method::GET, "/api/v1/auth/me", None)).await;
    assert_eq!(still.status, StatusCode::OK);

    let missing = env
        .console(
            Method::POST,
            "/api/v1/platform/tenants/0193a000-0000-7000-8000-00000000f001/impersonate",
            &access,
            Some(json!({ "reason": "Tiket dukungan 43" })),
        )
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn peran_support_tidak_dapat_ditugaskan_atau_diubah() {
    let env = setup().await;
    let users = seed(&env).await;
    let (_, id, username) = users
        .iter()
        .find(|(role, _, _)| *role == UserRole::AdminSekolah)
        .expect("admin sekolah");
    let admin = login(&env, id, username).await;
    let support: String = sqlx::query_scalar(
        "SELECT id::text FROM roles WHERE tenant_id = $1::uuid AND key = 'support' AND is_system",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("peran support");

    let assign = env
        .send(call(
            Method::POST,
            HOST_A,
            "/api/v1/admin/access/assignments",
            Some(&admin.access),
            Some(json!({ "user_id": id, "role_id": support, "scope": { "type": "tenant" } })),
        ))
        .await;
    assert_eq!(assign.status, StatusCode::CONFLICT, "{}", assign.body);
    assert_eq!(assign.body["details"]["constraint"], "ssd_platform_tenant");

    let edit = env
        .send(call(
            Method::PUT,
            HOST_A,
            &format!("/api/v1/admin/access/roles/{support}/permissions"),
            Some(&admin.access),
            Some(json!({ "permission_keys": ["access:review"] })),
        ))
        .await;
    assert_eq!(edit.status, StatusCode::CONFLICT, "{}", edit.body);
    assert_eq!(edit.body["details"]["constraint"], "ssd_platform_tenant");
}

#[tokio::test]
async fn login_konsol_terkunci_dan_sesi_platform() {
    let env = setup().await;
    let locked = env.add_platform_user("ops-lupa", PASSWORD, SUPER).await;
    for _ in 0..5 {
        let wrong = env
            .login_at(CONSOLE_HOST, "ops-lupa", "bukan-password")
            .await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "{}", wrong.body);
    }
    let blocked = env.login_at(CONSOLE_HOST, "ops-lupa", PASSWORD).await;
    assert_eq!(blocked.status, StatusCode::FORBIDDEN, "{}", blocked.body);
    assert_eq!(blocked.body["code"], "account_locked");
    let failures = env
        .count(
            "SELECT count(*) FROM platform_audit_logs
              WHERE actor_platform_user_id = $1::uuid AND action = 'auth:login_failed'",
            &[&locked],
        )
        .await;
    assert_eq!(failures, 5);

    // Pengguna platform tidak dikenal di host tenant, dan sebaliknya.
    let id = env.add_platform_user("ops-super", PASSWORD, SUPER).await;
    let at_tenant = env.login_at(HOST_A, "ops-super", PASSWORD).await;
    assert_eq!(at_tenant.status, StatusCode::UNAUTHORIZED);

    let login = env.login_at(CONSOLE_HOST, "ops-super", PASSWORD).await;
    assert_eq!(login.status, StatusCode::OK, "{}", login.body);
    let access = login.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned();
    let cookie = refresh_cookie(&login);

    let me = env
        .console(Method::GET, "/api/v1/auth/me", &access, None)
        .await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["user"]["id"], id.as_str());
    assert_eq!(me.body["user"]["role"], SUPER);
    assert_eq!(me.body["roles"], json!([]));
    assert_eq!(me.body["permissions"], json!([]));
    assert!(me.body.get("impersonation").is_none());

    for (method, path) in [
        (Method::GET, "/api/v1/auth/session/roles"),
        (Method::POST, "/api/v1/ws/ticket"),
    ] {
        let reply = env.console(method, path, &access, None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
    }
    let elsewhere = env
        .send(call(
            Method::GET,
            HOST_A,
            "/api/v1/auth/me",
            Some(&access),
            None,
        ))
        .await;
    assert_eq!(elsewhere.status, StatusCode::UNAUTHORIZED);
    assert_eq!(elsewhere.body["code"], "tenant_mismatch");

    let refreshed = env
        .send(
            Request::post("/api/v1/auth/refresh")
                .header(HOST, CONSOLE_HOST)
                .header(COOKIE, &cookie)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    let access = refreshed.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned();
    let cookie = refresh_cookie(&refreshed);

    let logout = env
        .console(Method::POST, "/api/v1/auth/logout", &access, None)
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);
    let after = env
        .console(Method::GET, "/api/v1/auth/me", &access, None)
        .await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
    assert_eq!(after.body["code"], "session_revoked");
    let reuse = env
        .send(
            Request::post("/api/v1/auth/refresh")
                .header(HOST, CONSOLE_HOST)
                .header(COOKIE, &cookie)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reuse.status, StatusCode::UNAUTHORIZED);

    let logins = env
        .count(
            "SELECT count(*) FROM platform_audit_logs
              WHERE actor_platform_user_id = $1::uuid AND action = 'auth:login'",
            &[&id],
        )
        .await;
    assert_eq!(logins, 1);
}
