//! Suite otorisasi (BE §18, §9.9; Q-078, Q-079): setiap entri registri rute diuji positif dan
//! negatif menurut deklarasinya.
//!
//! - `public`: dilayani tanpa access token.
//! - `authenticated`: tanpa token 401 `token_expired`; dengan token sah 2xx.
//! - `perm(x)`: tanpa token 401; matriks semua peran sistem PRD 3.2 (dengan pewarisan) × rute:
//!   pemegang `x` 2xx, selain itu 403 `forbidden` dengan `details.permission` dan satu baris
//!   `authz_decision_logs`.
//! - `platform(r)` (Q-100): hanya di host konsol (host tenant 404); tanpa token 401; peran platform
//!   yang mencakup `r` 2xx, selain itu 403 `forbidden` dan satu baris `platform_audit_logs`.
//!
//! Sumber suite ada di `tests/authz/` (BE §18) dan dikompilasi sebagai modul binary uji `ezcbt-api`
//! (`bins/ezcbt-api/tests/e2e/main.rs`), sehingga memakai aplikasi dari composition root yang sama
//! dengan `main` dan lingkungan `support` yang sama dengan uji E2E. Tugas yang menambah rute wajib
//! menambah kasusnya di [`CASES`]; tes kelengkapan gagal bila ada entri registri tanpa kasus.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU16, Ordering};

use api::routing::{Access, RouteInfo, Verb};
use application::ports::rbac::RbacStore as _;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, HOST, SET_COOKIE};
use axum::http::{Request, StatusCode};
use domain::audit::Actor;
use domain::authz::catalog::{PERMISSIONS, SYSTEM_ROLES};
use domain::identity::UserRole;
use domain::platform::PlatformRole;
use domain::tenant::TenantId;
use infrastructure::postgres::PgRbacStore;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::support::{
    A, CONSOLE_HOST, Env, HOST_A, TEST_POLICY, media_url, put_media, setup, setup_with_storage,
    xlsx,
};
use crate::ws_client::{Upgrade, connect};

pub(crate) const PASSWORD: &str = "kata-sandi-uji-authz";
/// Pengguna untuk kasus rute publik (login, refresh, `/ws`).
pub(crate) const PUBLIC_USER: &str = "authz-publik";

/// Deklarasi yang diharapkan sebuah rute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expect {
    Public,
    Authenticated,
    Perm(&'static str),
    Platform(PlatformRole),
}

/// Satu kasus per entri registri (metode, pola path, deklarasi).
const CASES: &[(Verb, &str, Expect)] = &[
    (Verb::Get, "/api/v1/bootstrap", Expect::Public),
    (Verb::Post, "/api/v1/auth/login", Expect::Public),
    (Verb::Post, "/api/v1/auth/refresh", Expect::Public),
    (Verb::Post, "/api/v1/auth/logout", Expect::Authenticated),
    (
        Verb::Get,
        "/api/v1/auth/session/roles",
        Expect::Authenticated,
    ),
    (
        Verb::Put,
        "/api/v1/auth/session/roles",
        Expect::Authenticated,
    ),
    (Verb::Get, "/api/v1/auth/me", Expect::Authenticated),
    (Verb::Post, "/api/v1/ws/ticket", Expect::Authenticated),
    // Tiket menggantikan access token (PRD 7.1).
    (Verb::Get, "/ws", Expect::Public),
    // URL bertanda tangan menggantikan access token (BE §14).
    (Verb::Get, "/api/v1/media/{media_id}", Expect::Public),
    (
        Verb::Get,
        "/api/v1/admin/access/review/permissions/{key}",
        Expect::Perm("access:review"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/access/review/users/{id}",
        Expect::Perm("access:review"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/access/simulate",
        Expect::Perm("access:review"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/access/divergences",
        Expect::Perm("access:review"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/access/permissions",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/access/roles",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/access/roles/{id}/permissions",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/access/assignments",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/access/assignments",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/access/assignments/{id}",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/access/constraints",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/access/policies",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/access/policies/{id}",
        Expect::Perm("access:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/academic-years",
        Expect::Perm("master:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/academic-years",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/academic-years/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/academic-years/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/classes",
        Expect::Perm("master:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/classes",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/classes/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/classes/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/subjects",
        Expect::Perm("master:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/subjects",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/subjects/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/subjects/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/exam-types",
        Expect::Perm("master:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exam-types",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/exam-types/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/exam-types/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/session-slots",
        Expect::Perm("master:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/session-slots",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/session-slots/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/session-slots/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/rooms",
        Expect::Perm("master:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/rooms",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/rooms/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/rooms/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/students",
        Expect::Perm("master:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/students",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/students/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/students/{id}",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/system-users",
        Expect::Perm("users:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/system-users",
        Expect::Perm("users:manage"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/system-users/{id}",
        Expect::Perm("users:manage"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/system-users/{id}",
        Expect::Perm("users:manage"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/users/unlock",
        Expect::Perm("accounts:unlock"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/students/credentials/reset",
        Expect::Perm("credentials:reset"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/students/credentials/reveal",
        Expect::Perm("credentials:decrypt"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/system-users/import",
        Expect::Perm("users:manage"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/students/import",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/students/photos",
        Expect::Perm("master:manage"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/media",
        Expect::Perm("questions:create"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/question-packages",
        Expect::Perm("questions:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/question-packages",
        Expect::Perm("questions:create"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/question-packages/{id}",
        Expect::Perm("questions:view"),
    ),
    (
        Verb::Patch,
        "/api/v1/admin/question-packages/{id}",
        Expect::Perm("questions:update"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/question-packages/{id}",
        Expect::Perm("questions:delete"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/question-packages/{id}/shares",
        Expect::Perm("questions:update"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/question-packages/{id}/share-recipients",
        Expect::Perm("questions:update"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/question-packages/{id}/copy",
        Expect::Perm("questions:create"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/question-packages/{id}/questions",
        Expect::Perm("questions:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/question-packages/{id}/questions",
        Expect::Perm("questions:create"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/question-packages/{id}/questions/bulk",
        Expect::Perm("questions:create"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/question-packages/{id}/questions/{question_id}",
        Expect::Perm("questions:view"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/question-packages/{id}/questions/{question_id}",
        Expect::Perm("questions:update"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/question-packages/{id}/questions/{question_id}",
        Expect::Perm("questions:delete"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/passages",
        Expect::Perm("questions:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/passages",
        Expect::Perm("questions:create"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/passages/{id}",
        Expect::Perm("questions:view"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/passages/{id}",
        Expect::Perm("questions:update"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/passages/{id}",
        Expect::Perm("questions:delete"),
    ),
    (Verb::Get, "/api/v1/admin/exams", Expect::Perm("exams:view")),
    (
        Verb::Post,
        "/api/v1/admin/exams",
        Expect::Perm("exams:create"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/exams/{id}",
        Expect::Perm("exams:view"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/exams/{id}",
        Expect::Perm("exams:update"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/exams/{id}",
        Expect::Perm("exams:delete"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/settings",
        Expect::Perm("settings:view"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/settings",
        Expect::Perm("settings:security"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/settings/auto-submit-preview",
        Expect::Perm("settings:security"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/settings/school-profile",
        Expect::Perm("settings:view"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/settings/school-profile",
        Expect::Perm("settings:update"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/settings/school-profile/logo",
        Expect::Perm("settings:update"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/settings/school-profile/logo",
        Expect::Perm("settings:update"),
    ),
    (
        Verb::Put,
        "/api/v1/admin/settings/school-profile/signature",
        Expect::Perm("settings:update"),
    ),
    (
        Verb::Delete,
        "/api/v1/admin/settings/school-profile/signature",
        Expect::Perm("settings:update"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/exams/{id}/device-requests",
        Expect::Perm("devices:decide"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/device-requests/decide",
        Expect::Perm("devices:decide"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/students/{id}/end-session",
        Expect::Perm("students:end_session"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/exams/{id}/violations",
        Expect::Perm("violations:view"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/exams/{id}/focus-indicators",
        Expect::Perm("violations:view"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/violations/export",
        Expect::Perm("exports:create"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/exams/{id}/participants",
        Expect::Perm("exams:monitor"),
    ),
    (
        Verb::Get,
        "/api/v1/admin/exams/{id}/participants/{pid}/answers",
        Expect::Perm("exams:monitor"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/participants/{pid}/warn",
        Expect::Perm("participants:warn"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/extend-time",
        Expect::Perm("participants:extend_time"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/participants/{pid}/unblock",
        Expect::Perm("participants:unblock"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/participants/{pid}/reopen",
        Expect::Perm("participants:reopen"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/participants/{pid}/force-submit",
        Expect::Perm("participants:force_submit"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/participants/{pid}/kick",
        Expect::Perm("participants:kick"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/participants/unblock-all",
        Expect::Perm("participants:unblock"),
    ),
    (
        Verb::Post,
        "/api/v1/admin/exams/{id}/participants/force-submit-all",
        Expect::Perm("participants:force_submit"),
    ),
    (
        Verb::Get,
        "/api/v1/student/exams",
        Expect::Perm("exams:take"),
    ),
    (
        Verb::Post,
        "/api/v1/student/exams/{id}/start",
        Expect::Perm("exams:take"),
    ),
    (
        Verb::Get,
        "/api/v1/student/exams/{id}/paper",
        Expect::Perm("exams:take"),
    ),
    (
        Verb::Get,
        "/api/v1/student/exams/{id}/state",
        Expect::Perm("exams:take"),
    ),
    (
        Verb::Put,
        "/api/v1/student/exams/{id}/answers/{qid}",
        Expect::Perm("answers:save"),
    ),
    (
        Verb::Post,
        "/api/v1/student/exams/{id}/answers/sync",
        Expect::Perm("answers:save"),
    ),
    (
        Verb::Post,
        "/api/v1/student/exams/{id}/submit",
        Expect::Perm("exams:submit"),
    ),
    (
        Verb::Post,
        "/api/v1/student/exams/{id}/violations",
        Expect::Perm("exams:take"),
    ),
    (
        Verb::Post,
        "/api/v1/student/exams/{id}/indicators",
        Expect::Perm("exams:take"),
    ),
    (
        Verb::Post,
        "/api/v1/student/exams/{id}/warnings/{wid}/ack",
        Expect::Perm("exams:take"),
    ),
    (Verb::Get, "/api/v1/jobs/{id}", Expect::Authenticated),
    (
        Verb::Get,
        "/api/v1/admin/notifications",
        Expect::Authenticated,
    ),
    (
        Verb::Post,
        "/api/v1/admin/notifications/read",
        Expect::Authenticated,
    ),
    (
        Verb::Get,
        "/api/v1/platform/plans",
        Expect::Platform(PlatformRole::SuperAdmin),
    ),
    (
        Verb::Get,
        "/api/v1/platform/tenants",
        Expect::Platform(PlatformRole::SuperAdmin),
    ),
    (
        Verb::Post,
        "/api/v1/platform/tenants",
        Expect::Platform(PlatformRole::SuperAdmin),
    ),
    (
        Verb::Patch,
        "/api/v1/platform/tenants/{id}",
        Expect::Platform(PlatformRole::SuperAdmin),
    ),
    (
        Verb::Post,
        "/api/v1/platform/tenants/{id}/impersonate",
        Expect::Platform(PlatformRole::Support),
    ),
];

fn expected(route: &RouteInfo) -> Expect {
    CASES
        .iter()
        .find(|(verb, path, _)| *verb == route.verb && *path == route.path)
        .map(|(_, _, expect)| *expect)
        .unwrap_or_else(|| {
            panic!(
                "rute tanpa kasus uji: {} {}",
                route.verb.as_str(),
                route.path
            )
        })
}

fn declared(access: Access) -> Expect {
    match access {
        Access::Public => Expect::Public,
        Access::Authenticated => Expect::Authenticated,
        Access::Permission(action) => Expect::Perm(action.key),
        Access::Platform(role) => Expect::Platform(role),
    }
}

/// Pengguna yang sudah masuk.
pub(crate) struct Login {
    pub(crate) user: String,
    pub(crate) access: String,
    refresh: String,
}

/// Hasil satu kasus: status HTTP (101 untuk upgrade WebSocket) dan body.
struct Outcome {
    status: u16,
    body: Value,
}

impl Outcome {
    fn granted(&self) -> bool {
        (200..300).contains(&self.status) || self.status == 101
    }
}

fn request(verb: Verb, uri: &str, access: Option<&str>) -> axum::http::request::Builder {
    let mut builder = Request::builder()
        .method(verb.as_str())
        .uri(uri)
        .header(HOST, HOST_A);
    if let Some(access) = access {
        builder = builder.header(AUTHORIZATION, format!("Bearer {access}"));
    }
    builder
}

fn json_body(builder: axum::http::request::Builder, body: &Value) -> Request<Body> {
    builder
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(body).expect("json")))
        .expect("request")
}

fn empty(builder: axum::http::request::Builder) -> Request<Body> {
    builder.body(Body::empty()).expect("request")
}

pub(crate) async fn login(env: &Env, user: &str, username: &str) -> Login {
    let reply = env
        .send(json_body(
            request(Verb::Post, "/api/v1/auth/login", None),
            &json!({ "username": username, "password": PASSWORD, "device_id": "perangkat-authz" }),
        ))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "login {username}: {}",
        reply.body
    );
    let refresh = reply
        .headers
        .get(SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookie| cookie.split(';').next())
        .and_then(|pair| pair.strip_prefix("ezcbt_refresh="))
        .expect("cookie refresh")
        .to_owned();
    Login {
        user: user.to_owned(),
        access: reply.body["access_token"]
            .as_str()
            .expect("access_token")
            .to_owned(),
        refresh,
    }
}

/// Menjalankan kasus `route` sebagai `who` (`None` = tanpa access token). Request dibentuk agar
/// berhasil bila akses diberikan.
async fn run(env: &Env, route: &RouteInfo, who: Option<&Login>) -> Outcome {
    let access = who.map(|login| login.access.as_str());
    let reply = match (route.verb, route.path) {
        (Verb::Get, "/api/v1/bootstrap") => {
            env.send(empty(request(route.verb, route.path, access))).await
        }
        (Verb::Post, "/api/v1/auth/login") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "username": PUBLIC_USER, "password": PASSWORD, "device_id": "perangkat-authz" }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/auth/refresh") => {
            let fresh = login(env, "", PUBLIC_USER).await;
            env.send(empty(
                request(route.verb, route.path, access)
                    .header(COOKIE, format!("ezcbt_refresh={}", fresh.refresh)),
            ))
            .await
        }
        (Verb::Get, "/ws") => {
            let fresh = login(env, "", PUBLIC_USER).await;
            let ticket = env
                .send(empty(request(
                    Verb::Post,
                    "/api/v1/ws/ticket",
                    Some(&fresh.access),
                )))
                .await;
            let ticket = ticket.body["ticket"].as_str().expect("tiket").to_owned();
            return match connect(env.addrs[0], HOST_A, &format!("/ws?ticket={ticket}")).await {
                Upgrade::Open(_) => Outcome {
                    status: 101,
                    body: Value::Null,
                },
                Upgrade::Rejected(status, body) => Outcome { status, body },
            };
        }
        (Verb::Put, "/api/v1/auth/session/roles") => {
            // Pilihan peran yang sudah aktif: selalu sah.
            let current = match who {
                Some(login) => {
                    env.send(empty(request(
                        Verb::Get,
                        route.path,
                        Some(&login.access),
                    )))
                    .await
                    .body
                }
                None => json!({ "roles": [] }),
            };
            let role_ids: Vec<Value> = current["roles"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|role| role["active"] == true)
                .map(|role| role["id"].clone())
                .collect();
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "role_ids": role_ids }),
            ))
            .await
        }
        (Verb::Get, "/api/v1/admin/access/review/permissions/{key}") => {
            env.send(empty(request(
                route.verb,
                "/api/v1/admin/access/review/permissions/access:review",
                access,
            )))
            .await
        }
        (Verb::Get, "/api/v1/admin/access/review/users/{id}") => {
            let user = who.map_or_else(|| Uuid::nil().to_string(), |login| login.user.clone());
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/access/review/users/{user}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/access/simulate") => {
            let user = who.map_or_else(|| Uuid::nil().to_string(), |login| login.user.clone());
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({
                    "user_id": user,
                    "permission": "access:review",
                    "resource": { "type": "tenant" },
                }),
            ))
            .await
        }
        (Verb::Put, "/api/v1/admin/access/roles/{id}/permissions") => {
            // Izin langsung peran pengawas saat ini: selalu sah dan tidak mengubah apa pun.
            let (role, keys) = role_permissions(env, "pengawas").await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/access/roles/{role}/permissions"),
                    access,
                ),
                &json!({ "permission_keys": keys }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/access/assignments") => {
            let (role, _) = role_permissions(env, "pengawas").await;
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({
                    "user_id": public_user(env).await,
                    "role_id": role,
                    "scope": { "type": "tenant" },
                }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/access/assignments/{id}") => {
            let (role, _) = role_permissions(env, "pengawas").await;
            let id: String = sqlx::query_scalar(
                "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type)
                 VALUES ($1::uuid, gen_random_uuid(), $2::uuid, $3::uuid, 'tenant')
                 RETURNING id::text",
            )
            .bind(A)
            .bind(public_user(env).await)
            .bind(&role)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("penugasan");
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/access/assignments/{id}"),
                access,
            )))
            .await
        }
        (Verb::Patch, "/api/v1/admin/access/policies/{id}") => {
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/access/policies/{TEST_POLICY}"),
                    access,
                ),
                &json!({ "mode": "shadow" }),
            ))
            .await
        }
        (Verb::Put, "/api/v1/admin/settings") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "auto_submit_expired": false }),
            ))
            .await
        }
        (Verb::Put, "/api/v1/admin/settings/school-profile") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({
                    "name": "Sekolah Uji Otorisasi", "address": "", "city": "", "phone": "",
                    "principal_name": "", "principal_nip": "",
                }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/academic-years") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({
                    "name": next_year_name(),
                    "start_date": "2030-07-15",
                    "end_date": "2031-06-30",
                }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/academic-years/{id}") => {
            let id = insert_year(env).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/academic-years/{id}"),
                    access,
                ),
                &json!({ "is_active": true }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/academic-years/{id}") => {
            let id = insert_year(env).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/academic-years/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/classes") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "class_code": next_class_code(), "grade_level": 10 }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/classes/{id}") => {
            let id = insert_class(env).await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/classes/{id}"), access),
                &json!({ "grade_level": 11 }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/classes/{id}") => {
            let id = insert_class(env).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/classes/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/subjects") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "code": next_master_code(), "name": "Uji Otorisasi" }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/subjects/{id}") => {
            let id = insert_coded(env, "subjects").await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/subjects/{id}"), access),
                &json!({ "name": "Uji Otorisasi Diubah" }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/subjects/{id}") => {
            let id = insert_coded(env, "subjects").await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/subjects/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/exam-types") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "code": next_master_code(), "name": "Uji Otorisasi" }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/exam-types/{id}") => {
            let id = insert_coded(env, "exam_types").await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/exam-types/{id}"), access),
                &json!({ "name": "Uji Otorisasi Diubah" }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/exam-types/{id}") => {
            let id = insert_coded(env, "exam_types").await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exam-types/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/session-slots") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "name": next_slot_name(), "capacity": 30 }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/session-slots/{id}") => {
            let id = insert_slot(env, "exam_session_slots").await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/session-slots/{id}"), access),
                &json!({ "capacity": 40 }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/session-slots/{id}") => {
            let id = insert_slot(env, "exam_session_slots").await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/session-slots/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/rooms") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "name": next_slot_name(), "capacity": 30 }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/rooms/{id}") => {
            let id = insert_slot(env, "rooms").await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/rooms/{id}"), access),
                &json!({ "capacity": 40 }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/rooms/{id}") => {
            let id = insert_slot(env, "rooms").await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/rooms/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/students") => {
            let class_id = insert_class(env).await;
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "username": next_student_username(), "name": "Uji Otorisasi", "class_id": class_id }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/students/{id}") => {
            let id = insert_student(env).await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/students/{id}"), access),
                &json!({ "name": "Uji Otorisasi Diubah" }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/students/{id}") => {
            let id = insert_student(env).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/students/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/system-users") => {
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "username": next_staff_username(), "name": "Uji Otorisasi", "role": "guru" }),
            ))
            .await
        }
        (Verb::Patch, "/api/v1/admin/system-users/{id}") => {
            let id = insert_staff(env).await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/system-users/{id}"), access),
                &json!({ "name": "Uji Otorisasi Diubah" }),
            ))
            .await
        }
        (Verb::Delete, "/api/v1/admin/system-users/{id}") => {
            let id = insert_staff(env).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/system-users/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/students/credentials/reset") => {
            let id = insert_student(env).await;
            env.send(json_body(
                request(route.verb, route.path, access)
                    .header("Idempotency-Key", Uuid::now_v7().to_string()),
                &json!({ "student_ids": [id] }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/students/credentials/reveal") => {
            let id = insert_student(env).await;
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "student_ids": [id] }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/users/unlock") => {
            let id = insert_staff(env).await;
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "user_ids": [id] }),
            ))
            .await
        }
        (
            Verb::Post,
            "/api/v1/admin/students/import" | "/api/v1/admin/system-users/import",
        ) => {
            // Berkas sintetis; job-nya hanya dibuat, tidak dijalankan worker di suite ini.
            let file = xlsx(&[&["username", "nama", "kelas"], &["authz-impor", "Uji", "X-1"]]);
            let mut body = b"--batas-authz\r\nContent-Disposition: form-data; name=\"file\"; filename=\"siswa.xlsx\"\r\n\r\n".to_vec();
            body.extend_from_slice(&file);
            body.extend_from_slice(b"\r\n--batas-authz--\r\n");
            env.send(
                request(route.verb, route.path, access)
                    .header(CONTENT_TYPE, "multipart/form-data; boundary=batas-authz")
                    .header("Idempotency-Key", Uuid::new_v4().to_string())
                    .body(Body::from(body))
                    .expect("request"),
            )
            .await
        }
        (Verb::Post, "/api/v1/admin/students/photos") => {
            // ZIP sintetis berisi satu PNG; job-nya hanya dibuat, tidak dijalankan worker.
            let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
            let file = crate::support::zip_file(&[("authz-foto.png", png)]);
            let mut body = b"--batas-authz\r\nContent-Disposition: form-data; name=\"file\"; filename=\"foto.zip\"\r\n\r\n".to_vec();
            body.extend_from_slice(&file);
            body.extend_from_slice(b"\r\n--batas-authz--\r\n");
            env.send(
                request(route.verb, route.path, access)
                    .header(CONTENT_TYPE, "multipart/form-data; boundary=batas-authz")
                    .header("Idempotency-Key", Uuid::new_v4().to_string())
                    .body(Body::from(body))
                    .expect("request"),
            )
            .await
        }
        (Verb::Get, "/api/v1/admin/notifications") => {
            env.send(empty(request(route.verb, route.path, access)))
                .await
        }
        (Verb::Post, "/api/v1/admin/notifications/read") => {
            let id: String = sqlx::query_scalar(
                "INSERT INTO notifications (tenant_id, id, kind, data)
                 VALUES ($1::uuid, gen_random_uuid(), 'system_notice',
                         '{\"kind\": \"auto_submit\", \"count\": 1}')
                 RETURNING id::text",
            )
            .bind(A)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("notifikasi");
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "up_to": id }),
            ))
            .await
        }
        (Verb::Get, "/api/v1/jobs/{id}") => {
            // Job milik pemanggil; tanpa token cukup id sembarang (401 sebelum dicari).
            let id = match who {
                Some(login) => insert_job_run(env, &login.user).await,
                None => Uuid::new_v4().to_string(),
            };
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/jobs/{id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/media")
        | (
            Verb::Put,
            "/api/v1/admin/settings/school-profile/logo"
            | "/api/v1/admin/settings/school-profile/signature",
        ) => {
            // PNG 1×1 sintetis; Garage asli dari `setup_with_storage`.
            let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
            let mut body = b"--batas-authz\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
            body.extend_from_slice(png);
            body.extend_from_slice(b"\r\n--batas-authz--\r\n");
            env.send(
                request(route.verb, route.path, access)
                    .header(CONTENT_TYPE, "multipart/form-data; boundary=batas-authz")
                    .body(Body::from(body))
                    .expect("request"),
            )
            .await
        }
        (Verb::Get, "/api/v1/media/{media_id}") => {
            let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
            let id = put_media(env, "media", png).await;
            let expires = time::OffsetDateTime::now_utc() + time::Duration::minutes(5);
            env.send(empty(request(
                route.verb,
                &media_url(A, &id, expires),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/question-packages") => {
            let subject = insert_coded(env, "subjects").await;
            let exam_type = insert_coded(env, "exam_types").await;
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({
                    "name": "Uji Otorisasi",
                    "subject_id": subject,
                    "grade_level": 10,
                    "exam_type_id": exam_type,
                }),
            ))
            .await
        }
        // Paket milik pelaku, agar ABAC-02 dan aturan lihat tidak ikut menolak peran yang punya
        // izinnya.
        (Verb::Get | Verb::Delete, "/api/v1/admin/question-packages/{id}") => {
            let id = insert_package(env, who).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/question-packages/{id}"),
                access,
            )))
            .await
        }
        (Verb::Patch, "/api/v1/admin/question-packages/{id}") => {
            let id = insert_package(env, who).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/question-packages/{id}"),
                    access,
                ),
                &json!({ "name": "Uji Otorisasi Diubah" }),
            ))
            .await
        }
        (Verb::Put, "/api/v1/admin/question-packages/{id}/shares") => {
            let id = insert_package(env, who).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/question-packages/{id}/shares"),
                    access,
                ),
                &json!({ "shares": [] }),
            ))
            .await
        }
        (Verb::Get, "/api/v1/admin/question-packages/{id}/share-recipients") => {
            let id = insert_package(env, who).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/question-packages/{id}/share-recipients"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/question-packages/{id}/copy") => {
            let id = insert_package(env, who).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/question-packages/{id}/copy"),
                access,
            )))
            .await
        }
        // Soal di paket milik pelaku (ABAC-02 dan aturan lihat paket).
        (Verb::Get, "/api/v1/admin/question-packages/{id}/questions") => {
            let id = insert_package(env, who).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/question-packages/{id}/questions"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/question-packages/{id}/questions/bulk") => {
            // Satu soal sintetis; job-nya hanya dibuat, tidak dijalankan worker di suite ini.
            let id = insert_package(env, who).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/question-packages/{id}/questions/bulk"),
                    access,
                )
                .header("Idempotency-Key", Uuid::new_v4().to_string()),
                &json!({
                    "format": "docx",
                    "questions": [{
                        "type": "multiple_choice",
                        "content": "Uji otorisasi impor?",
                        "options": [
                            { "content": "Ya", "is_correct": true },
                            { "content": "Tidak" },
                        ],
                    }],
                }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/question-packages/{id}/questions") => {
            let id = insert_package(env, who).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/question-packages/{id}/questions"),
                    access,
                ),
                &json!({
                    "type": "multiple_choice",
                    "content": "Uji otorisasi?",
                    "options": [
                        { "content": "Ya", "is_correct": true },
                        { "content": "Tidak" },
                    ],
                }),
            ))
            .await
        }
        (
            Verb::Get | Verb::Delete,
            "/api/v1/admin/question-packages/{id}/questions/{question_id}",
        ) => {
            let id = insert_package(env, who).await;
            let question = insert_question(env, &id).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/question-packages/{id}/questions/{question}"),
                access,
            )))
            .await
        }
        (Verb::Put, "/api/v1/admin/question-packages/{id}/questions/{question_id}") => {
            let id = insert_package(env, who).await;
            let question = insert_question(env, &id).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/question-packages/{id}/questions/{question}"),
                    access,
                ),
                &json!({
                    "content": "Uji otorisasi diubah?",
                    "options": [
                        { "content": "Ya", "is_correct": true },
                        { "content": "Tidak" },
                    ],
                }),
            ))
            .await
        }
        // Wacana di paket milik pelaku (ABAC-02 dan aturan lihat paket).
        (Verb::Get, "/api/v1/admin/passages") => {
            let id = insert_package(env, who).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/passages?package_id={id}"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/passages") => {
            let id = insert_package(env, who).await;
            env.send(json_body(
                request(route.verb, route.path, access),
                &json!({ "package_id": id, "title": "Uji otorisasi", "content": "Bacalah." }),
            ))
            .await
        }
        (Verb::Get | Verb::Delete, "/api/v1/admin/passages/{id}") => {
            let id = insert_package(env, who).await;
            let passage = insert_passage(env, &id).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/passages/{passage}"),
                access,
            )))
            .await
        }
        (Verb::Put, "/api/v1/admin/passages/{id}") => {
            let id = insert_package(env, who).await;
            let passage = insert_passage(env, &id).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/passages/{passage}"),
                    access,
                ),
                &json!({ "title": "Uji otorisasi diubah", "content": "Bacalah lagi." }),
            ))
            .await
        }
        // Ujian dengan paket milik pelaku (paket harus terlihat; ABAC-02 pada ujian miliknya).
        (Verb::Post, "/api/v1/admin/exams") => {
            let id = insert_package(env, who).await;
            env.send(json_body(
                request(route.verb, route.path, access),
                &exam_body(env, &id).await,
            ))
            .await
        }
        (Verb::Get | Verb::Delete, "/api/v1/admin/exams/{id}") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}"),
                access,
            )))
            .await
        }
        (Verb::Put, "/api/v1/admin/exams/{id}") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(json_body(
                request(route.verb, &format!("/api/v1/admin/exams/{exam}"), access),
                &exam_body(env, &id).await,
            ))
            .await
        }
        (Verb::Get, "/api/v1/admin/exams/{id}/device-requests") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/device-requests"),
                access,
            )))
            .await
        }
        (Verb::Get, "/api/v1/admin/exams/{id}/violations") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/violations"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/violations/export") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/exams/{exam}/violations/export"),
                    access,
                ),
                &json!({}),
            ))
            .await
        }
        (Verb::Get, "/api/v1/admin/exams/{id}/focus-indicators") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/focus-indicators"),
                access,
            )))
            .await
        }
        (Verb::Get, "/api/v1/admin/exams/{id}/participants") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/participants"),
                access,
            )))
            .await
        }
        (Verb::Get, "/api/v1/admin/exams/{id}/participants/{pid}/answers") => {
            let exam = running_exam(env, who).await;
            let participant = running_participant(env, &exam).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/participants/{participant}/answers"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/participants/{pid}/warn") => {
            let exam = running_exam(env, who).await;
            let participant = running_participant(env, &exam).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/exams/{exam}/participants/{participant}/warn"),
                    access,
                ),
                &json!({ "message": "Uji otorisasi." }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/extend-time") => {
            let exam = running_exam(env, who).await;
            let participant = running_participant(env, &exam).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/exams/{exam}/extend-time"),
                    access,
                )
                .header("Idempotency-Key", Uuid::now_v7().to_string()),
                &json!({ "participant_id": participant, "minutes": 5 }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/participants/{pid}/unblock") => {
            let exam = running_exam(env, who).await;
            set_participants(env, &exam, "diblokir").await;
            let participant = running_participant(env, &exam).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/participants/{participant}/unblock"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/participants/{pid}/reopen") => {
            let exam = running_exam(env, who).await;
            set_participants(env, &exam, "selesai").await;
            let participant = running_participant(env, &exam).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/exams/{exam}/participants/{participant}/reopen"),
                    access,
                ),
                &json!({}),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/participants/{pid}/force-submit") => {
            let exam = running_exam(env, who).await;
            let participant = running_participant(env, &exam).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/participants/{participant}/force-submit"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/participants/{pid}/kick") => {
            let package = insert_package(env, None).await;
            let exam = insert_exam(env, &package).await;
            let participant = other_participant(env, &exam).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/exams/{exam}/participants/{participant}/kick"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/participants/unblock-all") => {
            let exam = running_exam(env, who).await;
            let participant = other_participant(env, &exam).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/exams/{exam}/participants/unblock-all"),
                    access,
                )
                .header("Idempotency-Key", Uuid::now_v7().to_string()),
                &json!({ "participant_ids": [participant] }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/exams/{id}/participants/force-submit-all") => {
            let exam = running_exam(env, who).await;
            let participant = other_participant(env, &exam).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/exams/{exam}/participants/force-submit-all"),
                    access,
                )
                .header("Idempotency-Key", Uuid::now_v7().to_string()),
                &json!({ "participant_ids": [participant] }),
            ))
            .await
        }
        // Permintaan yang tidak ada dilewati, bukan galat.
        (Verb::Post, "/api/v1/admin/exams/{id}/device-requests/decide") => {
            let id = insert_package(env, who).await;
            let exam = insert_exam(env, &id).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/admin/exams/{exam}/device-requests/decide"),
                    access,
                )
                .header("Idempotency-Key", Uuid::now_v7().to_string()),
                &json!({ "request_ids": [Uuid::now_v7().to_string()], "approve": true }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/admin/students/{id}/end-session") => {
            let id = insert_student(env).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/admin/students/{id}/end-session"),
                access,
            )))
            .await
        }
        (Verb::Post, "/api/v1/student/exams/{id}/start") => {
            let exam = open_exam(env, who).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/student/exams/{exam}/start"),
                    access,
                ),
                &json!({ "token": "123456" }),
            ))
            .await
        }
        (Verb::Get, "/api/v1/student/exams/{id}/paper") => {
            let exam = running_exam(env, who).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/student/exams/{exam}/paper"),
                access,
            )))
            .await
        }
        (Verb::Get, "/api/v1/student/exams/{id}/state") => {
            let exam = open_exam(env, who).await;
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/student/exams/{exam}/state"),
                access,
            )))
            .await
        }
        (Verb::Put, "/api/v1/student/exams/{id}/answers/{qid}") => {
            let exam = running_exam(env, who).await;
            let question = insert_paper_essay(env, &exam).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/student/exams/{exam}/answers/{question}"),
                    access,
                ),
                &json!({ "version": 1, "value": "Uji otorisasi" }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/student/exams/{id}/answers/sync") => {
            let exam = running_exam(env, who).await;
            let question = insert_paper_essay(env, &exam).await;
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/student/exams/{exam}/answers/sync"),
                    access,
                ),
                &json!({ "answers": [
                    { "question_id": question, "version": 1, "value": "Uji otorisasi" },
                ] }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/student/exams/{id}/submit") => {
            let exam = running_exam(env, who).await;
            env.send(
                request(
                    route.verb,
                    &format!("/api/v1/student/exams/{exam}/submit"),
                    access,
                )
                .header("Idempotency-Key", Uuid::new_v4().to_string())
                .body(Body::empty())
                .expect("request"),
            )
            .await
        }
        (Verb::Post, "/api/v1/student/exams/{id}/violations")
        | (Verb::Post, "/api/v1/student/exams/{id}/indicators") => {
            let exam = running_exam(env, who).await;
            let (kind, report) = if route.path.ends_with("/violations") {
                ("violations", "tab_hidden")
            } else {
                ("indicators", "render_stalled")
            };
            env.send(json_body(
                request(
                    route.verb,
                    &format!("/api/v1/student/exams/{exam}/{kind}"),
                    access,
                ),
                &json!({
                    "client_event_id": "0193a000-0000-7000-8000-000000000e01",
                    "type": report,
                    "occurred_at": "2026-12-23T08:00:00Z",
                }),
            ))
            .await
        }
        (Verb::Post, "/api/v1/student/exams/{id}/warnings/{wid}/ack") => {
            let exam = running_exam(env, who).await;
            let warning: Option<String> = sqlx::query_scalar(
                "INSERT INTO exam_warnings (tenant_id, id, exam_id, participant_id, message,
                                            created_by)
                 SELECT p.tenant_id, gen_random_uuid(), p.exam_id, p.id, 'Uji otorisasi.', s.user_id
                   FROM exam_participants p
                   JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
                  WHERE p.tenant_id = $1::uuid AND p.exam_id = $2::uuid
                 RETURNING id::text",
            )
            .bind(A)
            .bind(&exam)
            .fetch_optional(&mut env.superuser().await)
            .await
            .expect("teguran");
            let warning = warning.unwrap_or_default();
            env.send(empty(request(
                route.verb,
                &format!("/api/v1/student/exams/{exam}/warnings/{warning}/ack"),
                access,
            )))
            .await
        }
        // Rute lain tanpa parameter path dan tanpa body.
        _ => env.send(empty(request(route.verb, route.path, access))).await,
    };
    Outcome {
        status: reply.status.as_u16(),
        body: reply.body,
    }
}

/// Nama tahun ajaran yang belum dipakai di lingkungan uji (`3000/3001`, `3001/3002`, …).
fn next_year_name() -> String {
    static NEXT: AtomicU16 = AtomicU16::new(3000);
    let first = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{first}/{}", first + 1)
}

/// Tahun ajaran nonaktif baru di tenant A, ditulis langsung sebagai superuser.
async fn insert_year(env: &Env) -> String {
    sqlx::query_scalar(
        "INSERT INTO academic_years (tenant_id, id, name, start_date, end_date)
         VALUES ($1::uuid, gen_random_uuid(), $2, '2030-07-15', '2031-06-30')
         RETURNING id::text",
    )
    .bind(A)
    .bind(next_year_name())
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("tahun ajaran")
}

/// Kode kelas yang belum dipakai di lingkungan uji (`AUTHZ-1`, `AUTHZ-2`, …).
fn next_class_code() -> String {
    static NEXT: AtomicU16 = AtomicU16::new(1);
    format!("AUTHZ-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Kelas tingkat 10 baru di tenant A (SMA), ditulis langsung sebagai superuser.
async fn insert_class(env: &Env) -> String {
    sqlx::query_scalar(
        "INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ($1::uuid, gen_random_uuid(), $2, 10)
         RETURNING id::text",
    )
    .bind(A)
    .bind(next_class_code())
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("kelas")
}

/// Kode mapel atau jenis ujian yang belum dipakai di lingkungan uji (`AZ1`, `AZ2`, …).
fn next_master_code() -> String {
    static NEXT: AtomicU16 = AtomicU16::new(1);
    format!("AZ{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Baris baru di `table` (`subjects` atau `exam_types`) tenant A, ditulis langsung sebagai
/// superuser. `table` hanya berasal dari kasus di atas, bukan dari masukan.
async fn insert_coded(env: &Env, table: &str) -> String {
    let sql = format!(
        "INSERT INTO {table} (tenant_id, id, code, name)
         VALUES ($1::uuid, gen_random_uuid(), $2, 'Uji Otorisasi')
         RETURNING id::text"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(A)
        .bind(next_master_code())
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("data master berkode")
}

/// Paket soal baru tenant A milik `who` (tanpa login: pengguna publik), dengan mapel dan jenis
/// ujian baru, ditulis langsung sebagai superuser bersama penghitung nomornya agar salinan
/// mendapat nomor berikutnya. Mengembalikan ID-nya.
async fn insert_package(env: &Env, who: Option<&Login>) -> String {
    let subject = insert_coded(env, "subjects").await;
    let exam_type = insert_coded(env, "exam_types").await;
    let mut su = env.superuser().await;
    let owner: String = match who {
        Some(login) => login.user.clone(),
        None => sqlx::query_scalar(
            "SELECT id::text FROM users WHERE tenant_id = $1::uuid AND username = $2",
        )
        .bind(A)
        .bind(PUBLIC_USER)
        .fetch_one(&mut su)
        .await
        .expect("pengguna publik"),
    };
    sqlx::query_scalar(
        "WITH prefix AS (
             SELECT s.code || '-X-' || e.code AS value
               FROM subjects s, exam_types e
              WHERE s.id = $2::uuid AND e.id = $3::uuid
         ), counter AS (
             INSERT INTO question_package_counters (tenant_id, prefix, last_number)
             SELECT $1::uuid, value, 1 FROM prefix
         )
         INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                        exam_type_id, owner_id)
         SELECT $1::uuid, gen_random_uuid(), value || '-001', 'Uji Otorisasi', $2::uuid, 10,
                $3::uuid, $4::uuid
           FROM prefix
         RETURNING id::text",
    )
    .bind(A)
    .bind(&subject)
    .bind(&exam_type)
    .bind(&owner)
    .fetch_one(&mut su)
    .await
    .expect("paket soal")
}

/// Soal PG baru (dua opsi, satu kunci) di paket `package` tenant A, ditulis langsung sebagai
/// superuser. Mengembalikan ID-nya.
async fn insert_question(env: &Env, package: &str) -> String {
    let mut su = env.superuser().await;
    let question: String = sqlx::query_scalar(
        "INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by)
         SELECT $1::uuid, gen_random_uuid(), p.id, 'multiple_choice', 'Uji otorisasi?', 1,
                p.owner_id
           FROM question_packages p
          WHERE p.tenant_id = $1::uuid AND p.id = $2::uuid
         RETURNING id::text",
    )
    .bind(A)
    .bind(package)
    .fetch_one(&mut su)
    .await
    .expect("soal");
    sqlx::query(
        "INSERT INTO question_options (tenant_id, id, question_id, sort_order, content, is_correct)
         VALUES ($1::uuid, gen_random_uuid(), $2::uuid, 1, 'Ya', true),
                ($1::uuid, gen_random_uuid(), $2::uuid, 2, 'Tidak', false)",
    )
    .bind(A)
    .bind(&question)
    .execute(&mut su)
    .await
    .expect("opsi");
    question
}

/// Wacana baru di paket `package` tenant A, ditulis langsung sebagai superuser. Mengembalikan
/// ID-nya.
async fn insert_passage(env: &Env, package: &str) -> String {
    sqlx::query_scalar(
        "INSERT INTO passages (tenant_id, id, package_id, title, content, created_by)
         SELECT $1::uuid, gen_random_uuid(), p.id, 'Uji otorisasi', 'Bacalah.', p.owner_id
           FROM question_packages p
          WHERE p.tenant_id = $1::uuid AND p.id = $2::uuid
         RETURNING id::text",
    )
    .bind(A)
    .bind(package)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("wacana")
}

/// Body ujian yang sah untuk paket `package` (mapel dan jenis ujian paket).
async fn exam_body(env: &Env, package: &str) -> Value {
    let (subject, exam_type): (String, String) = sqlx::query_as(
        "SELECT subject_id::text, exam_type_id::text FROM question_packages
          WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(A)
    .bind(package)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("mapel paket");
    json!({
        "title": "Uji otorisasi",
        "subject_id": subject,
        "exam_type_id": exam_type,
        "package_id": package,
        "duration_minutes": 60,
        "kkm": 70,
    })
}

/// Ujian di paket `package` milik pemilik paket, ditulis langsung sebagai superuser.
async fn insert_exam(env: &Env, package: &str) -> String {
    sqlx::query_scalar(
        "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                            duration_minutes, kkm, token, created_by)
         SELECT $1::uuid, gen_random_uuid(), 'Uji otorisasi', p.subject_id, p.exam_type_id, p.id,
                60, 70, '123456', p.owner_id
           FROM question_packages p
          WHERE p.tenant_id = $1::uuid AND p.id = $2::uuid
         RETURNING id::text",
    )
    .bind(A)
    .bind(package)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("ujian")
}

/// Ujian bertoken `123456` yang jendelanya sedang buka bagi `who` sebagai siswa: akun `who` diberi
/// baris siswa (sekali), lalu ujian baru memuat kelas dan sesinya. Tanpa `who`, ujian yang tidak
/// diikuti siapa pun.
/// Ujian terbuka dengan pelaku sebagai peserta `berlangsung`. Baris peserta ditulis langsung, agar
/// kasus tetap satu request (satu log penolakan bagi bukan pemegang).
async fn running_exam(env: &Env, who: Option<&Login>) -> String {
    let exam = open_exam(env, who).await;
    if let Some(login) = who {
        sqlx::query(
            "INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status,
                                            started_at)
             SELECT $1::uuid, gen_random_uuid(), $2::uuid, id, 'berlangsung', now()
               FROM students WHERE tenant_id = $1::uuid AND user_id = $3::uuid",
        )
        .bind(A)
        .bind(&exam)
        .bind(&login.user)
        .execute(&mut env.superuser().await)
        .await
        .expect("peserta berlangsung");
    }
    exam
}

/// Mengubah status peserta [`running_exam`] secara langsung.
async fn set_participants(env: &Env, exam: &str, status: &str) {
    sqlx::query(
        "UPDATE exam_participants
            SET status = $3, finished_at = CASE WHEN $3 = 'selesai' THEN now() END
          WHERE tenant_id = $1::uuid AND exam_id = $2::uuid",
    )
    .bind(A)
    .bind(exam)
    .bind(status)
    .execute(&mut env.superuser().await)
    .await
    .expect("status peserta");
}

/// Peserta [`running_exam`]; kosong bila ujiannya tanpa peserta.
async fn running_participant(env: &Env, exam: &str) -> String {
    let participant: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM exam_participants
          WHERE tenant_id = $1::uuid AND exam_id = $2::uuid",
    )
    .bind(A)
    .bind(exam)
    .fetch_optional(&mut env.superuser().await)
    .await
    .expect("peserta");
    participant.unwrap_or_default()
}

/// Peserta `berlangsung` milik siswa lain, karena Keluarkan mencabut semua sesi pesertanya.
async fn other_participant(env: &Env, exam: &str) -> String {
    let student = insert_student(env).await;
    sqlx::query_scalar(
        "INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status, started_at)
         VALUES ($1::uuid, gen_random_uuid(), $2::uuid, $3::uuid, 'berlangsung', now())
         RETURNING id::text",
    )
    .bind(A)
    .bind(exam)
    .bind(student)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("peserta lain")
}

/// Soal uraian di paket ujian itu dan di paper semua pesertanya.
async fn insert_paper_essay(env: &Env, exam: &str) -> String {
    let mut su = env.superuser().await;
    let question: String = sqlx::query_scalar(
        "INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by)
         SELECT tenant_id, gen_random_uuid(), package_id, 'essay', 'Uji otorisasi', 1, created_by
           FROM exams WHERE tenant_id = $1::uuid AND id = $2::uuid
         RETURNING id::text",
    )
    .bind(A)
    .bind(exam)
    .fetch_one(&mut su)
    .await
    .expect("soal uraian");
    sqlx::query(
        "INSERT INTO participant_question_orders (tenant_id, participant_id, question_id, position)
         SELECT tenant_id, id, $3::uuid, 1 FROM exam_participants
          WHERE tenant_id = $1::uuid AND exam_id = $2::uuid",
    )
    .bind(A)
    .bind(exam)
    .bind(&question)
    .execute(&mut su)
    .await
    .expect("urutan soal");
    question
}

async fn open_exam(env: &Env, who: Option<&Login>) -> String {
    let package = insert_package(env, None).await;
    let exam = insert_exam(env, &package).await;
    let Some(login) = who else {
        return exam;
    };
    let class = insert_class(env).await;
    let slot = insert_slot(env, "exam_session_slots").await;
    let mut su = env.superuser().await;
    sqlx::query(
        "INSERT INTO students (tenant_id, id, user_id, name, class_id, session_slot_id,
                               card_password_enc)
         VALUES ($1::uuid, gen_random_uuid(), $2::uuid, 'Uji Otorisasi', $3::uuid, $4::uuid,
                 decode(repeat('01', 40), 'hex'))
         ON CONFLICT (tenant_id, user_id) DO NOTHING",
    )
    .bind(A)
    .bind(&login.user)
    .bind(class)
    .bind(slot)
    .execute(&mut su)
    .await
    .expect("siswa");
    sqlx::query(
        "INSERT INTO exam_classes (tenant_id, exam_id, class_id)
         SELECT $1::uuid, $2::uuid, class_id FROM students
          WHERE tenant_id = $1::uuid AND user_id = $3::uuid",
    )
    .bind(A)
    .bind(&exam)
    .bind(&login.user)
    .execute(&mut su)
    .await
    .expect("kelas ujian");
    sqlx::query(
        "INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
         SELECT $1::uuid, $2::uuid, session_slot_id, now() - interval '1 hour',
                now() + interval '1 hour'
           FROM students
          WHERE tenant_id = $1::uuid AND user_id = $3::uuid",
    )
    .bind(A)
    .bind(&exam)
    .bind(&login.user)
    .execute(&mut su)
    .await
    .expect("jendela ujian");
    exam
}

/// Nama sesi atau ruang yang belum dipakai di lingkungan uji (`Uji Otorisasi 1`, …).
fn next_slot_name() -> String {
    static NEXT: AtomicU16 = AtomicU16::new(1);
    format!("Uji Otorisasi {}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Baris baru di `table` (`exam_session_slots` atau `rooms`) tenant A, ditulis langsung sebagai
/// superuser. `table` hanya berasal dari kasus di atas, bukan dari masukan.
/// Baris `job_runs` tenant A milik `user`; mengembalikan ID-nya.
async fn insert_job_run(env: &Env, user: &str) -> String {
    sqlx::query_scalar(
        "INSERT INTO job_runs (tenant_id, id, kind, created_by, total)
         VALUES ($1::uuid, gen_random_uuid(), 'import_students', $2::uuid, 0)
         RETURNING id::text",
    )
    .bind(A)
    .bind(user)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("job_runs")
}

async fn insert_slot(env: &Env, table: &str) -> String {
    let sql = format!(
        "INSERT INTO {table} (tenant_id, id, name, capacity)
         VALUES ($1::uuid, gen_random_uuid(), $2, 30)
         RETURNING id::text"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(A)
        .bind(next_slot_name())
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("sesi atau ruang")
}

/// Username siswa yang belum dipakai di lingkungan uji (`uji-siswa-1`, …).
fn next_student_username() -> String {
    static NEXT: AtomicU16 = AtomicU16::new(1);
    format!("uji-siswa-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Siswa baru tenant A beserta akunnya, ditulis langsung sebagai superuser. Hash dan ciphertext
/// sintetis.
async fn insert_student(env: &Env) -> String {
    let class_id = insert_class(env).await;
    sqlx::query_scalar(
        "WITH account AS (
             INSERT INTO users (tenant_id, id, username, password_hash, role)
             VALUES ($1::uuid, gen_random_uuid(), $2, '$argon2id$sintetis', 'siswa')
             RETURNING id
         )
         INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
         SELECT $1::uuid, gen_random_uuid(), account.id, 'Uji Otorisasi', $3::uuid,
                decode(repeat('01', 40), 'hex')
           FROM account
         RETURNING id::text",
    )
    .bind(A)
    .bind(next_student_username())
    .bind(class_id)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("siswa")
}

fn next_staff_username() -> String {
    static NEXT: AtomicU16 = AtomicU16::new(1);
    format!("uji-staf-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Akun guru baru tenant A tanpa profil dan tanpa penugasan, ditulis langsung sebagai superuser.
async fn insert_staff(env: &Env) -> String {
    env.add_user_as(A, &next_staff_username(), PASSWORD, "guru", "active")
        .await
}

/// ID dan izin langsung peran `key` tenant A.
pub(crate) async fn role_permissions(env: &Env, key: &str) -> (String, Vec<String>) {
    let mut su = env.superuser().await;
    let id: String =
        sqlx::query_scalar("SELECT id::text FROM roles WHERE tenant_id = $1::uuid AND key = $2")
            .bind(A)
            .bind(key)
            .fetch_one(&mut su)
            .await
            .expect("peran");
    let keys = sqlx::query_scalar(
        "SELECT permission_key FROM role_permissions
          WHERE tenant_id = $1::uuid AND role_id = $2::uuid ORDER BY 1",
    )
    .bind(A)
    .bind(&id)
    .fetch_all(&mut su)
    .await
    .expect("izin peran");
    (id, keys)
}

async fn public_user(env: &Env) -> String {
    sqlx::query_scalar("SELECT id::text FROM users WHERE tenant_id = $1::uuid AND username = $2")
        .bind(A)
        .bind(PUBLIC_USER)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("pengguna publik")
}

/// Katalog izin dan peran sistem tenant A (seperti `ezcbt-migrator`), lalu satu pengguna per peran
/// sistem ditambah pengguna untuk kasus publik. Mengembalikan peran, ID, dan nama pengguna.
pub(crate) async fn seed(env: &Env) -> Vec<(UserRole, String, String)> {
    let mut su = env.superuser().await;
    for def in PERMISSIONS {
        let scopes: Vec<&str> = def.scopes.iter().map(|scope| scope.as_str()).collect();
        sqlx::query("INSERT INTO permissions (key, sensitivity, scopes) VALUES ($1, $2, $3)")
            .bind(def.key)
            .bind(def.sensitivity.as_str())
            .bind(scopes)
            .execute(&mut su)
            .await
            .expect("izin katalog");
    }
    let mut users = Vec::new();
    for def in SYSTEM_ROLES {
        let username = format!("authz-{}", def.key());
        let id = env
            .add_user_as(A, &username, PASSWORD, def.key(), "active")
            .await;
        users.push((def.role, id, username));
    }
    env.add_user_as(A, PUBLIC_USER, PASSWORD, "guru", "active")
        .await;
    PgRbacStore::new(env.app_pool().await)
        .seed_system_roles(
            TenantId::from_uuid(Uuid::parse_str(A).expect("uuid")),
            SYSTEM_ROLES,
            Actor::System,
        )
        .await
        .expect("peran sistem");
    users
}

/// Izin peran sistem `role` beserta warisannya (PRD 3.2).
fn grants(role: UserRole) -> BTreeSet<&'static str> {
    let def = SYSTEM_ROLES
        .iter()
        .find(|def| def.role == role)
        .expect("peran sistem");
    let mut keys: BTreeSet<_> = def.permissions.iter().copied().collect();
    for parent in def.inherits {
        keys.extend(grants(*parent));
    }
    keys
}

#[tokio::test]
async fn setiap_entri_registri_punya_kasus_dengan_deklarasi_yang_diharapkan() {
    let env = setup().await;
    let registered: BTreeSet<_> = env
        .routes
        .iter()
        .map(|route| (route.verb.as_str(), route.path))
        .collect();
    assert_eq!(registered.len(), env.routes.len(), "entri registri ganda");
    let cases: BTreeSet<_> = CASES
        .iter()
        .map(|(verb, path, _)| (verb.as_str(), *path))
        .collect();
    assert_eq!(registered, cases, "registri dan kasus uji berbeda");
    for route in &env.routes {
        assert_eq!(
            declared(route.access),
            expected(route),
            "{} {}",
            route.verb.as_str(),
            route.path
        );
    }
}

#[tokio::test]
async fn rute_publik_dan_terautentikasi() {
    // Object storage asli, agar URL media bertanda tangan mendapat 2xx.
    let env = setup_with_storage().await;
    let users = seed(&env).await;
    let (_, id, username) = users
        .iter()
        .find(|(role, _, _)| *role == UserRole::Guru)
        .expect("guru");
    let who = login(&env, id, username).await;

    // Logout mencabut sesi, jadi dijalankan terakhir.
    let mut routes = env.routes.clone();
    routes.sort_by_key(|route| route.path == "/api/v1/auth/logout");
    for route in &routes {
        let name = format!("{} {}", route.verb.as_str(), route.path);
        match expected(route) {
            Expect::Public => {
                let outcome = run(&env, route, None).await;
                assert!(outcome.granted(), "{name} tanpa token: {}", outcome.status);
            }
            Expect::Authenticated => {
                let denied = run(&env, route, None).await;
                assert_eq!(denied.status, 401, "{name} tanpa token");
                assert_eq!(denied.body["code"], "token_expired", "{name}");
                let allowed = run(&env, route, Some(&who)).await;
                assert!(
                    allowed.granted(),
                    "{name} dengan token: {} {}",
                    allowed.status,
                    allowed.body
                );
            }
            Expect::Perm(_) | Expect::Platform(_) => {}
        }
    }
}

#[tokio::test]
async fn rute_berizin_matriks_peran_sistem() {
    // Object storage asli, agar pemegang `questions:create` mendapat 2xx dari upload media.
    let env = setup_with_storage().await;
    let users = seed(&env).await;
    let routes: Vec<_> = env
        .routes
        .iter()
        .filter_map(|route| match expected(route) {
            Expect::Perm(key) => Some((*route, key)),
            _ => None,
        })
        .collect();
    assert!(!routes.is_empty());

    for (route, _) in &routes {
        let denied = run(&env, route, None).await;
        assert_eq!(denied.status, 401, "{} tanpa token", route.path);
    }

    for (role, id, username) in &users {
        let who = login(&env, id, username).await;
        let held = grants(*role);
        let mut refused = 0_i64;
        for (route, key) in &routes {
            let name = format!(
                "{} {} sebagai {}",
                route.verb.as_str(),
                route.path,
                role.as_str()
            );
            let outcome = run(&env, route, Some(&who)).await;
            if held.contains(key) {
                assert!(
                    outcome.granted(),
                    "{name}: {} {}",
                    outcome.status,
                    outcome.body
                );
            } else {
                refused += 1;
                assert_eq!(outcome.status, 403, "{name}");
                assert_eq!(outcome.body["code"], "forbidden", "{name}");
                assert_eq!(outcome.body["details"]["permission"], *key, "{name}");
            }
        }
        let logged: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM authz_decision_logs
              WHERE tenant_id = $1::uuid AND user_id = $2::uuid AND decision = 'deny'
                AND rbac_granted = false AND cardinality(policy_ids) = 0
                AND resource_type = 'Tenant' AND mode = 'enforce'",
        )
        .bind(A)
        .bind(&who.user)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("log keputusan");
        assert_eq!(logged, refused, "log penolakan {}", role.as_str());
    }
}

/// Request rute platform di `host`, dibentuk agar berhasil bila akses diberikan.
fn platform_request(
    route: &RouteInfo,
    host: &str,
    access: Option<&str>,
    plan: &str,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(route.verb.as_str())
        .header(HOST, host);
    if let Some(access) = access {
        builder = builder.header(AUTHORIZATION, format!("Bearer {access}"));
    }
    let tenant = format!("/api/v1/platform/tenants/{A}");
    match (route.verb, route.path) {
        (Verb::Post, "/api/v1/platform/tenants") => {
            let unique = Uuid::new_v4().simple().to_string();
            json_body(
                builder.uri(route.path),
                &json!({
                    "slug": format!("authz-{}", &unique[..12]),
                    "npsn": unique[..8].to_uppercase(),
                    "name": "Sekolah Uji Authz",
                    "timezone": "Asia/Jakarta",
                    "education_level": "sma",
                    "plan_id": plan,
                    "admin_username": "admin",
                }),
            )
        }
        // Tanpa perubahan: mengembalikan tenant apa adanya.
        (Verb::Patch, "/api/v1/platform/tenants/{id}") => {
            json_body(builder.uri(tenant), &json!({}))
        }
        (Verb::Post, "/api/v1/platform/tenants/{id}/impersonate") => json_body(
            builder.uri(format!("{tenant}/impersonate")),
            &json!({ "reason": "uji suite otorisasi" }),
        ),
        _ => empty(builder.uri(route.path)),
    }
}

/// Access token pengguna platform lewat `POST /auth/login` di host konsol (Q-099).
async fn platform_login(env: &Env, username: &str) -> String {
    let reply = env
        .send(json_body(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(HOST, CONSOLE_HOST),
            &json!({ "username": username, "password": PASSWORD, "device_id": "perangkat-authz" }),
        ))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "login {username}: {}",
        reply.body
    );
    reply.body["access_token"]
        .as_str()
        .expect("access_token")
        .to_owned()
}

#[tokio::test]
async fn rute_platform_menurut_peran_platform() {
    let env = setup().await;
    // Katalog izin untuk seed peran sistem tenant yang dibuat kasus provisioning.
    seed(&env).await;
    let routes: Vec<_> = env
        .routes
        .iter()
        .filter_map(|route| match expected(route) {
            Expect::Platform(role) => Some((*route, role)),
            _ => None,
        })
        .collect();
    assert!(!routes.is_empty());
    let plan: String = sqlx::query_scalar("SELECT id::text FROM plans WHERE code = 'pro'")
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("paket");
    let mut users = Vec::new();
    for role in [PlatformRole::SuperAdmin, PlatformRole::Support] {
        let username = format!("authz-{}", role.as_str());
        let id = env
            .add_platform_user(&username, PASSWORD, role.as_str())
            .await;
        users.push((role, id, platform_login(&env, &username).await));
    }

    for (route, _) in &routes {
        let name = format!("{} {}", route.verb.as_str(), route.path);
        let denied = env
            .send(platform_request(route, CONSOLE_HOST, None, &plan))
            .await;
        assert_eq!(
            denied.status,
            StatusCode::UNAUTHORIZED,
            "{name} tanpa token"
        );
        // Rute platform tidak dilayani di host tenant (token platform di sana sudah ditolak
        // resolusi host sebagai `tenant_mismatch`, BE §5.2).
        let tenant_host = env.send(platform_request(route, HOST_A, None, &plan)).await;
        assert_eq!(
            tenant_host.status,
            StatusCode::NOT_FOUND,
            "{name} di host tenant"
        );
    }

    for (role, id, access) in &users {
        let mut refused = 0_i64;
        for (route, required) in &routes {
            let name = format!(
                "{} {} sebagai {}",
                route.verb.as_str(),
                route.path,
                role.as_str()
            );
            let outcome = env
                .send(platform_request(route, CONSOLE_HOST, Some(access), &plan))
                .await;
            if role.covers(*required) {
                assert!(
                    outcome.status.is_success(),
                    "{name}: {} {}",
                    outcome.status,
                    outcome.body
                );
            } else {
                refused += 1;
                assert_eq!(outcome.status, StatusCode::FORBIDDEN, "{name}");
                assert_eq!(outcome.body["code"], "forbidden", "{name}");
            }
        }
        let logged: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM platform_audit_logs
              WHERE actor_platform_user_id = $1::uuid AND action = 'platform:forbidden'",
        )
        .bind(id)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("audit penolakan");
        assert_eq!(logged, refused, "audit penolakan {}", role.as_str());
    }
}

/// Laporan cakupan rute (F0-26, TASKLIST G0), dibandingkan dengan berkas yang di-commit.
const COVERAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/authz/COVERAGE.md");
const PLATFORM_ROLES: [PlatformRole; 2] = [PlatformRole::SuperAdmin, PlatformRole::Support];

/// Tabel Markdown dari [`CASES`]: deklarasi setiap rute beserta kasus positif dan negatif yang
/// dijalankan suite ini. [`CASES`] sama dengan registri (tes kelengkapan di atas).
fn coverage_report() -> String {
    use std::fmt::Write as _;

    let count = |wanted: fn(&Expect) -> bool| CASES.iter().filter(|(_, _, e)| wanted(e)).count();
    let mut out = String::from(
        "# Laporan cakupan rute\n\n\
         Dihasilkan tes `laporan_cakupan_rute_mutakhir` di `tests/authz/routes.rs` dari registri \
         rute dan kasus suite otorisasi;\njangan disunting tangan. Perbarui dengan \
         `UPDATE_AUTHZ_COVERAGE=1 cargo test -p ezcbt-api --test e2e authz::laporan`.\n\n",
    );
    let _ = writeln!(
        out,
        "Jumlah rute: {} (publik {}, terautentikasi {}, berizin {}, platform {}). Setiap rute \
         punya kasus positif dan negatif.\n",
        CASES.len(),
        count(|e| matches!(e, Expect::Public)),
        count(|e| matches!(e, Expect::Authenticated)),
        count(|e| matches!(e, Expect::Perm(_))),
        count(|e| matches!(e, Expect::Platform(_))),
    );
    out.push_str("| Metode | Path | Akses | Positif (2xx) | Negatif |\n");
    out.push_str("| --- | --- | --- | --- | --- |\n");
    for (verb, path, expect) in CASES {
        let (access, positive, negative) = match *expect {
            Expect::Public => (
                "publik".to_owned(),
                "tanpa token".to_owned(),
                "– (rute publik)".to_owned(),
            ),
            Expect::Authenticated => (
                "terautentikasi".to_owned(),
                "token sah".to_owned(),
                "tanpa token: 401 `token_expired`".to_owned(),
            ),
            Expect::Perm(key) => {
                let (held, other): (Vec<_>, Vec<_>) = SYSTEM_ROLES
                    .iter()
                    .partition(|def| grants(def.role).contains(key));
                let names = |defs: &[&domain::authz::catalog::SystemRoleDef]| {
                    defs.iter()
                        .map(|def| format!("`{}`", def.key()))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                (
                    format!("izin `{key}`"),
                    names(&held),
                    format!(
                        "tanpa token: 401; {}: 403 `forbidden` + `authz_decision_logs`",
                        names(&other)
                    ),
                )
            }
            Expect::Platform(required) => {
                let (held, other): (Vec<_>, Vec<_>) = PLATFORM_ROLES
                    .iter()
                    .partition(|role| role.covers(required));
                let names = |roles: &[&PlatformRole]| {
                    roles
                        .iter()
                        .map(|role| format!("`{}`", role.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let refused = if other.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; {}: 403 `forbidden` + `platform_audit_logs`",
                        names(&other)
                    )
                };
                (
                    format!("platform `{}`", required.as_str()),
                    names(&held),
                    format!("tanpa token: 401; host tenant: 404{refused}"),
                )
            }
        };
        let _ = writeln!(
            out,
            "| {} | `{path}` | {access} | {positive} | {negative} |",
            verb.as_str()
        );
    }
    out
}

#[test]
fn laporan_cakupan_rute_mutakhir() {
    let report = coverage_report();
    if std::env::var_os("UPDATE_AUTHZ_COVERAGE").is_some() {
        std::fs::write(COVERAGE, &report).expect("tulis laporan cakupan");
        return;
    }
    let committed = std::fs::read_to_string(COVERAGE)
        .expect("tests/authz/COVERAGE.md")
        .replace("\r\n", "\n");
    assert!(
        committed == report,
        "tests/authz/COVERAGE.md usang; jalankan ulang dengan UPDATE_AUTHZ_COVERAGE=1"
    );
}
