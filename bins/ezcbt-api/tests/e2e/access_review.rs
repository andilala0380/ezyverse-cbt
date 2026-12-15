//! F0-17: `/api/v1/admin/access/*` (tinjauan akses, simulasi, divergensi) dengan PostgreSQL dan
//! Dragonfly asli: autentikasi, izin `access:review`, dan bentuk respons Q-080 s.d. Q-083.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};

use crate::support::{A, Env, HOST_A, Reply, setup};

const PASSWORD: &str = "kata-sandi-uji-1";
const ROLE: &str = "0193a000-0000-7000-8000-0000000017a1";

/// Peran kustom sintetis `peninjau` (`access:review` bercakupan tenant) untuk `user`.
async fn seed_reviewer(env: &Env, user: &str) {
    let sql = format!(
        "INSERT INTO permissions (key, sensitivity, scopes) VALUES
             ('access:review', 'normal', ARRAY['tenant']);
         INSERT INTO roles (tenant_id, id, key, name) VALUES
             ('{A}', '{ROLE}', 'peninjau', 'Peninjau');
         INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth) VALUES
             ('{A}', '{ROLE}', '{ROLE}', 0);
         INSERT INTO role_permissions (tenant_id, role_id, permission_key) VALUES
             ('{A}', '{ROLE}', 'access:review');
         INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, valid_from) VALUES
             ('{A}', gen_random_uuid(), '{user}', '{ROLE}', 'tenant', now());"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut env.superuser().await)
        .await
        .expect("seed peninjau");
}

impl Env {
    async fn review_token(&self, username: &str) -> String {
        let body =
            json!({ "username": username, "password": PASSWORD, "device_id": "perangkat-uji" });
        let reply = self
            .send(
                Request::post("/api/v1/auth/login")
                    .header(HOST, HOST_A)
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&body).expect("json")))
                    .expect("request"),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body["access_token"]
            .as_str()
            .expect("access_token")
            .to_owned()
    }

    async fn review_call(
        &self,
        method: Method,
        path: &str,
        access: Option<&str>,
        body: Option<Value>,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/v1/admin/access/{path}"))
            .header(HOST, HOST_A);
        if let Some(access) = access {
            request = request.header(AUTHORIZATION, format!("Bearer {access}"));
        }
        let request = match body {
            Some(body) => request
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&body).expect("json"))),
            None => request.body(Body::empty()),
        };
        self.send(request.expect("request")).await
    }
}

#[tokio::test]
async fn tinjauan_akses_butuh_login_dan_izin_access_review() {
    let env = setup().await;
    let reviewer = env.add_user(A, "peninjau-a", PASSWORD, "active").await;
    let other = env.add_user(A, "biasa-a", PASSWORD, "active").await;
    seed_reviewer(&env, &reviewer).await;

    let anonymous = env
        .review_call(Method::GET, "divergences", None, None)
        .await;
    assert_eq!(
        anonymous.status,
        StatusCode::UNAUTHORIZED,
        "{}",
        anonymous.body
    );

    let plain = env.review_token("biasa-a").await;
    let denied = env
        .review_call(
            Method::GET,
            "review/permissions/access:review",
            Some(&plain),
            None,
        )
        .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN, "{}", denied.body);
    assert_eq!(denied.body["code"], "forbidden");
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM authz_decision_logs
          WHERE action = 'access:review' AND decision = 'deny' AND user_id = $1::uuid",
    )
    .bind(&other)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("log");
    assert_eq!(logged, 1);

    let access = env.review_token("peninjau-a").await;
    let holders = env
        .review_call(
            Method::GET,
            "review/permissions/access:review",
            Some(&access),
            None,
        )
        .await;
    assert_eq!(holders.status, StatusCode::OK, "{}", holders.body);
    assert_eq!(
        holders.body["permission"],
        json!({ "key": "access:review", "sensitivity": "normal" })
    );
    let items = holders.body["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["user"]["id"], json!(reviewer));
    assert_eq!(items[0]["user"]["username"], "peninjau-a");
    assert_eq!(items[0]["assigned_role"]["key"], "peninjau");
    assert_eq!(items[0]["source_role"]["id"], ROLE);
    assert_eq!(items[0]["path"], json!(["peninjau"]));
    assert_eq!(items[0]["scope"], json!({ "type": "tenant" }));
    assert_eq!(items[0]["valid_until"], Value::Null);
    assert_eq!(holders.body["next_cursor"], Value::Null);
    assert!(holders.body["policies"].is_array());

    let unknown = env
        .review_call(
            Method::GET,
            "review/permissions/tidak:ada",
            Some(&access),
            None,
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.body);

    let bad_limit = env
        .review_call(
            Method::GET,
            "review/permissions/access:review?limit=0",
            Some(&access),
            None,
        )
        .await;
    assert_eq!(bad_limit.status, StatusCode::UNPROCESSABLE_ENTITY);

    let user = env
        .review_call(
            Method::GET,
            &format!("review/users/{other}"),
            Some(&access),
            None,
        )
        .await;
    assert_eq!(user.status, StatusCode::OK, "{}", user.body);
    assert_eq!(
        user.body,
        json!({
            "user": { "id": other, "username": "biasa-a", "role": "siswa", "status": "active" },
            "assignments": [],
        })
    );
    let missing = env
        .review_call(Method::GET, "review/users/bukan-uuid", Some(&access), None)
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{}", missing.body);
}

#[tokio::test]
async fn simulasi_dan_divergensi() {
    let env = setup().await;
    let reviewer = env.add_user(A, "peninjau-b", PASSWORD, "active").await;
    let other = env.add_user(A, "biasa-b", PASSWORD, "active").await;
    seed_reviewer(&env, &reviewer).await;
    let access = env.review_token("peninjau-b").await;
    let simulate = |user: &str, resource: Value| json!({ "user_id": user, "permission": "access:review", "resource": resource });

    let allowed = env
        .review_call(
            Method::POST,
            "simulate",
            Some(&access),
            Some(simulate(&reviewer, json!({ "type": "tenant" }))),
        )
        .await;
    assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.body);
    assert_eq!(allowed.body["decision"], "allow");
    assert_eq!(allowed.body["rbac_granted"], true);
    assert_eq!(allowed.body["reason"], "allowed");

    let denied = env
        .review_call(
            Method::POST,
            "simulate",
            Some(&access),
            Some(simulate(&other, json!({ "type": "tenant" }))),
        )
        .await;
    assert_eq!(denied.status, StatusCode::OK, "{}", denied.body);
    assert_eq!(
        denied.body,
        json!({ "decision": "deny", "rbac_granted": false, "policy_ids": [], "reason": "no_grant" })
    );

    let wrong_kind = env
        .review_call(
            Method::POST,
            "simulate",
            Some(&access),
            Some(simulate(&other, json!({ "type": "exam", "id": other }))),
        )
        .await;
    assert_eq!(wrong_kind.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Simulasi tidak menulis log keputusan; hanya pemeriksaan `access:review` yang izin biasa.
    let simulated: i64 =
        sqlx::query_scalar("SELECT count(*) FROM authz_decision_logs WHERE user_id = $1::uuid")
            .bind(&other)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("log");
    assert_eq!(simulated, 0);

    let divergences = env
        .review_call(Method::GET, "divergences?limit=10", Some(&access), None)
        .await;
    assert_eq!(divergences.status, StatusCode::OK, "{}", divergences.body);
    assert_eq!(
        divergences.body,
        json!({ "items": [], "next_cursor": null })
    );

    let bad_from = env
        .review_call(Method::GET, "divergences?from=kemarin", Some(&access), None)
        .await;
    assert_eq!(bad_from.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_from.body["details"]["fields"][0]["field"], "from");
}
