//! F0-16: `GET`/`PUT /api/v1/auth/session/roles`, `GET /api/v1/auth/me`, dan
//! `role_switch_required` pada login, dengan PostgreSQL dan Dragonfly asli.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};

use crate::support::{A, Env, HOST_A, Reply, setup};

const PASSWORD: &str = "kata-sandi-uji-1";
const ROLE_X: &str = "0193a000-0000-7000-8000-0000000016a1";
const ROLE_Y: &str = "0193a000-0000-7000-8000-0000000016a2";
const DSD: &str = "0193a000-0000-7000-8000-0000000016d1";
const EXAM: &str = "0193a000-0000-7000-8000-0000000016e1";

/// Dua peran kustom sintetis yang ditugaskan ke `user` dan dibatasi DSD (paling banyak satu aktif):
/// `peran_x` (`master:view` bercakupan tenant) dan `peran_y` (`exams:view` bercakupan ujian).
async fn seed_roles(env: &Env, user: &str) {
    let sql = format!(
        "INSERT INTO permissions (key, sensitivity, scopes) VALUES
             ('master:view', 'normal', ARRAY['tenant']),
             ('exams:view', 'normal', ARRAY['tenant', 'exam']);
         INSERT INTO roles (tenant_id, id, key, name) VALUES
             ('{A}', '{ROLE_X}', 'peran_x', 'Peran X'),
             ('{A}', '{ROLE_Y}', 'peran_y', 'Peran Y');
         INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth) VALUES
             ('{A}', '{ROLE_X}', '{ROLE_X}', 0),
             ('{A}', '{ROLE_Y}', '{ROLE_Y}', 0);
         INSERT INTO role_permissions (tenant_id, role_id, permission_key) VALUES
             ('{A}', '{ROLE_X}', 'master:view'),
             ('{A}', '{ROLE_Y}', 'exams:view');
         INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, exam_id, valid_from) VALUES
             ('{A}', gen_random_uuid(), '{user}', '{ROLE_X}', 'tenant', NULL, now()),
             ('{A}', gen_random_uuid(), '{user}', '{ROLE_Y}', 'exam', '{EXAM}', now());
         INSERT INTO sod_constraints (tenant_id, id, kind, role_ids, max_count) VALUES
             ('{A}', '{DSD}', 'dsd', ARRAY['{ROLE_X}', '{ROLE_Y}']::uuid[], 1);"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut env.superuser().await)
        .await
        .expect("seed peran");
}

impl Env {
    async fn login_token(&self, username: &str) -> Reply {
        let body =
            json!({ "username": username, "password": PASSWORD, "device_id": "perangkat-uji" });
        self.send(
            Request::post("/api/v1/auth/login")
                .header(HOST, HOST_A)
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&body).expect("json")))
                .expect("request"),
        )
        .await
    }

    async fn auth_call(
        &self,
        method: Method,
        path: &str,
        access: &str,
        body: Option<Value>,
    ) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1/auth/{path}"))
            .header(HOST, HOST_A)
            .header(AUTHORIZATION, format!("Bearer {access}"));
        let request = match body {
            Some(body) => request
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&body).expect("json"))),
            None => request.body(Body::empty()),
        };
        self.send(request.expect("request")).await
    }
}

fn role(id: &str, key: &str, name: &str, active: bool) -> Value {
    json!({ "id": id, "key": key, "name": name, "active": active })
}

#[tokio::test]
async fn ganti_peran_sesi_dan_auth_me() {
    let env = setup().await;
    let user = env.add_user(A, "staf-a", PASSWORD, "active").await;
    seed_roles(&env, &user).await;

    let login = env.login_token("staf-a").await;
    assert_eq!(login.status, StatusCode::OK, "{}", login.body);
    assert_eq!(login.body["role_switch_required"], json!(true));
    let access = login.body["access_token"]
        .as_str()
        .expect("access_token")
        .to_owned();

    // Junior sama banyak: urut key, peran_x menang; peran_y dilewati DSD (Q-072).
    let reply = env
        .auth_call(Method::GET, "session/roles", &access, None)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body,
        json!({
            "roles": [
                role(ROLE_X, "peran_x", "Peran X", true),
                role(ROLE_Y, "peran_y", "Peran Y", false),
            ],
            "role_switch_required": true,
        })
    );

    let me = env.auth_call(Method::GET, "me", &access, None).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(
        me.body,
        json!({
            "user": { "id": user, "username": "staf-a", "role": "siswa" },
            "roles": [
                role(ROLE_X, "peran_x", "Peran X", true),
                role(ROLE_Y, "peran_y", "Peran Y", false),
            ],
            "role_switch_required": true,
            "permissions": [{ "key": "master:view", "scopes": [{ "type": "tenant" }] }],
        })
    );

    // Galat validasi dan DSD (Q-071, Q-075).
    for (body, code) in [
        (json!({ "role_ids": [] }), "required"),
        (json!({}), "required"),
        (json!({ "role_ids": ["bukan-uuid"] }), "invalid"),
        (json!({ "role_ids": [EXAM] }), "invalid"),
    ] {
        let reply = env
            .auth_call(Method::PUT, "session/roles", &access, Some(body))
            .await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.body
        );
        assert_eq!(reply.body["code"], json!("validation_failed"));
        assert_eq!(
            reply.body["details"]["fields"],
            json!([{ "field": "role_ids", "code": code }])
        );
    }
    let reply = env
        .auth_call(
            Method::PUT,
            "session/roles",
            &access,
            Some(json!({ "role_ids": [ROLE_X, ROLE_Y] })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], json!("constraint_violation"));
    assert_eq!(
        reply.body["details"],
        json!({ "constraint": "dsd", "constraint_id": DSD })
    );

    let reply = env
        .auth_call(
            Method::PUT,
            "session/roles",
            &access,
            Some(json!({ "role_ids": [ROLE_Y] })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body,
        json!({
            "roles": [
                role(ROLE_X, "peran_x", "Peran X", false),
                role(ROLE_Y, "peran_y", "Peran Y", true),
            ],
            "role_switch_required": false,
        })
    );

    // Izin efektif langsung mengikuti peran aktif baru, termasuk cakupannya.
    let me = env.auth_call(Method::GET, "me", &access, None).await;
    assert_eq!(
        me.body["permissions"],
        json!([{ "key": "exams:view", "scopes": [{ "type": "exam", "exam_id": EXAM }] }])
    );
    assert_eq!(me.body["role_switch_required"], json!(false));

    // Tanpa token: 401.
    let reply = env
        .send(
            Request::get("/api/v1/auth/me")
                .header(HOST, HOST_A)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}
