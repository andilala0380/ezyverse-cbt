//! F0-28: API Kontrol Akses `/api/v1/admin/access/*` dengan PostgreSQL dan Dragonfly asli:
//! bentuk respons Q-094 s.d. Q-098, audit dengan pelaku, izin dan kebijakan terkunci, dan batasan
//! penugasan. Akses per peran diuji suite `tests/authz`.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, login, role_permissions, seed};
use crate::support::{A, Env, HOST_A, Reply, TEST_POLICY, setup};

/// Pengguna seed per peran sistem.
struct Users(Vec<(UserRole, String, String)>);

impl Users {
    fn id(&self, role: UserRole) -> &str {
        self.0
            .iter()
            .find(|(held, _, _)| *held == role)
            .map(|(_, id, _)| id.as_str())
            .expect("pengguna peran")
    }

    async fn login(&self, env: &Env, role: UserRole) -> Login {
        let (_, id, username) = self
            .0
            .iter()
            .find(|(held, _, _)| *held == role)
            .expect("pengguna peran");
        login(env, id, username).await
    }
}

async fn prepared() -> (Env, Users, Login) {
    let env = setup().await;
    let users = Users(seed(&env).await);
    let admin = users.login(&env, UserRole::AdminSekolah).await;
    (env, users, admin)
}

pub(crate) async fn call(
    env: &Env,
    method: Method,
    path: &str,
    who: &Login,
    body: Option<Value>,
) -> Reply {
    let request = Request::builder()
        .method(method)
        .uri(format!("/api/v1/admin/access/{path}"))
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access));
    let request = match body {
        Some(body) => request
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).expect("json"))),
        None => request.body(Body::empty()),
    };
    env.send(request.expect("request")).await
}

fn field_error(reply: &Reply, field: &str) {
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], "validation_failed");
    assert_eq!(
        reply.body["details"]["fields"],
        json!([{ "field": field, "code": "invalid" }])
    );
}

/// Entri `audit_logs` `access:manage` oleh `actor` untuk `resource_type`.
async fn audited(env: &Env, actor: &str, resource_type: &str) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT details FROM audit_logs
          WHERE tenant_id = $1::uuid AND action = 'access:manage' AND actor_kind = 'user'
            AND actor_id = $2::uuid AND resource_type = $3
          ORDER BY created_at",
    )
    .bind(A)
    .bind(actor)
    .bind(resource_type)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("audit")
}

#[tokio::test]
async fn katalog_izin_dan_peran() {
    let (env, _users, admin) = prepared().await;

    let permissions = call(&env, Method::GET, "permissions", &admin, None).await;
    assert_eq!(permissions.status, StatusCode::OK, "{}", permissions.body);
    let items = permissions.body["items"].as_array().expect("items");
    let keys: Vec<&str> = items
        .iter()
        .filter_map(|item| item["key"].as_str())
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);
    let manage = items
        .iter()
        .find(|item| item["key"] == "access:manage")
        .expect("access:manage");
    assert_eq!(
        *manage,
        json!({ "key": "access:manage", "sensitivity": "locked", "scopes": ["tenant"] })
    );

    let roles = call(&env, Method::GET, "roles", &admin, None).await;
    assert_eq!(roles.status, StatusCode::OK, "{}", roles.body);
    let roles = roles.body["items"].as_array().expect("items");
    let order: Vec<&str> = roles.iter().filter_map(|r| r["key"].as_str()).collect();
    assert_eq!(
        order,
        [
            "admin_sekolah",
            "operator",
            "koordinator_kurikulum",
            "proktor",
            "guru",
            "pengawas",
            "siswa",
            // Peran impersonasi platform (Q-101): tanpa junior, seri menurut key.
            "support"
        ]
    );
    let top = &roles[0];
    assert_eq!(top["is_system"], true);
    assert_eq!(top["parents"][0]["key"], "operator");
    let direct = top["permissions"].as_array().expect("permissions");
    assert!(direct.contains(&json!("access:manage")));
    let inherited = top["inherited_permissions"].as_array().expect("inherited");
    assert!(inherited.contains(&json!("exams:monitor")));
    assert!(inherited.iter().all(|key| !direct.contains(key)));
}

#[tokio::test]
async fn izin_peran_diganti_diaudit_dan_izin_terkunci_ditolak() {
    let (env, users, admin) = prepared().await;
    let (pengawas, before) = role_permissions(&env, "pengawas").await;

    let replaced = call(
        &env,
        Method::PUT,
        &format!("roles/{pengawas}/permissions"),
        &admin,
        Some(json!({ "permission_keys": ["exams:view", "audit:view"] })),
    )
    .await;
    assert_eq!(replaced.status, StatusCode::OK, "{}", replaced.body);
    assert_eq!(replaced.body["key"], "pengawas");
    assert_eq!(
        replaced.body["permissions"],
        json!(["audit:view", "exams:view"])
    );
    let entries = audited(&env, users.id(UserRole::AdminSekolah), "role").await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["added"], json!(["audit:view"]));
    let removed: Vec<String> = before
        .into_iter()
        .filter(|key| key != "exams:view")
        .collect();
    assert_eq!(entries[0]["removed"], json!(removed));

    // Daftar yang sama: 200 tanpa audit baru.
    let same = call(
        &env,
        Method::PUT,
        &format!("roles/{pengawas}/permissions"),
        &admin,
        Some(json!({ "permission_keys": ["audit:view", "exams:view"] })),
    )
    .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(
        audited(&env, users.id(UserRole::AdminSekolah), "role")
            .await
            .len(),
        1
    );

    // Izin terkunci tidak dapat dicabut.
    let (operator, held) = role_permissions(&env, "operator").await;
    let without: Vec<&String> = held
        .iter()
        .filter(|key| *key != "credentials:decrypt")
        .collect();
    let locked = call(
        &env,
        Method::PUT,
        &format!("roles/{operator}/permissions"),
        &admin,
        Some(json!({ "permission_keys": without })),
    )
    .await;
    assert_eq!(locked.status, StatusCode::FORBIDDEN, "{}", locked.body);
    assert_eq!(locked.body["code"], "forbidden");
    assert_eq!(locked.body["details"]["permission"], "credentials:decrypt");
    assert_eq!(role_permissions(&env, "operator").await.1, held);

    let unknown = call(
        &env,
        Method::PUT,
        &format!("roles/{pengawas}/permissions"),
        &admin,
        Some(json!({ "permission_keys": ["exams:view", "bukan:izin"] })),
    )
    .await;
    field_error(&unknown, "permission_keys");
    let missing_body = call(
        &env,
        Method::PUT,
        &format!("roles/{pengawas}/permissions"),
        &admin,
        Some(json!({})),
    )
    .await;
    field_error(&missing_body, "permission_keys");
    let missing = call(
        &env,
        Method::PUT,
        &format!("roles/{}/permissions", Uuid::now_v7()),
        &admin,
        Some(json!({ "permission_keys": [] })),
    )
    .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{}", missing.body);
}

#[tokio::test]
async fn penugasan_dibuat_didaftar_dan_dicabut() {
    let (env, users, admin) = prepared().await;
    let (pengawas, _) = role_permissions(&env, "pengawas").await;
    let (guru, _) = role_permissions(&env, "guru").await;
    let teacher = users.id(UserRole::Guru).to_owned();

    let created = call(
        &env,
        Method::POST,
        "assignments",
        &admin,
        Some(json!({ "user_id": teacher, "role_id": pengawas, "scope": { "type": "tenant" } })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["user"]["id"], teacher.as_str());
    assert_eq!(created.body["role"]["key"], "pengawas");
    assert_eq!(created.body["scope"], json!({ "type": "tenant" }));
    assert_eq!(created.body["valid_until"], Value::Null);
    assert_eq!(
        created.body["granted_by"]["id"],
        users.id(UserRole::AdminSekolah)
    );
    let id = created.body["id"].as_str().expect("id").to_owned();
    assert_eq!(
        audited(
            &env,
            users.id(UserRole::AdminSekolah),
            "user_role_assignment"
        )
        .await
        .len(),
        1
    );

    let listed = call(
        &env,
        Method::GET,
        &format!("assignments?user_id={teacher}"),
        &admin,
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.body);
    let roles: Vec<&str> = listed.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["role"]["key"].as_str())
        .collect();
    assert_eq!(roles, ["guru", "pengawas"]);
    assert_eq!(listed.body["next_cursor"], Value::Null);
    let first = call(&env, Method::GET, "assignments?limit=1", &admin, None).await;
    assert_eq!(first.body["items"].as_array().map(Vec::len), Some(1));
    let cursor = first.body["next_cursor"].as_str().expect("next_cursor");
    let second = call(
        &env,
        Method::GET,
        &format!("assignments?limit=1&cursor={cursor}"),
        &admin,
        None,
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    assert_ne!(second.body["items"][0]["id"], first.body["items"][0]["id"]);

    // SSD Siswa ↔ staf (Q-060).
    let ssd = call(
        &env,
        Method::POST,
        "assignments",
        &admin,
        Some(json!({
            "user_id": users.id(UserRole::Siswa),
            "role_id": guru,
            "scope": { "type": "tenant" },
        })),
    )
    .await;
    assert_eq!(ssd.status, StatusCode::CONFLICT, "{}", ssd.body);
    assert_eq!(ssd.body["code"], "constraint_violation");
    assert_eq!(ssd.body["details"]["constraint"], "ssd_student_staff");

    // Cakupan bukan `tenant` butuh rujukannya (Q-140); rujukan yang tidak ada → 404.
    let exam_scope = call(
        &env,
        Method::POST,
        "assignments",
        &admin,
        Some(json!({ "user_id": teacher, "role_id": pengawas, "scope": { "type": "exam" } })),
    )
    .await;
    assert_eq!(
        exam_scope.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        exam_scope.body
    );
    assert_eq!(
        exam_scope.body["details"]["fields"],
        json!([{ "field": "scope.exam_id", "code": "required" }])
    );
    let unknown_type = call(
        &env,
        Method::POST,
        "assignments",
        &admin,
        Some(json!({ "user_id": teacher, "role_id": pengawas, "scope": { "type": "ruang" } })),
    )
    .await;
    field_error(&unknown_type, "scope");
    let missing_class = call(
        &env,
        Method::POST,
        "assignments",
        &admin,
        Some(json!({
            "user_id": teacher,
            "role_id": pengawas,
            "scope": { "type": "class", "class_id": "0193a000-0000-7000-8000-00000000c1a5" },
        })),
    )
    .await;
    assert_eq!(
        missing_class.status,
        StatusCode::NOT_FOUND,
        "{}",
        missing_class.body
    );
    assert_eq!(missing_class.body["details"]["entity"], "class");
    let bad_query = call(&env, Method::GET, "assignments?role_id=bukan", &admin, None).await;
    field_error(&bad_query, "role_id");

    let revoked = call(
        &env,
        Method::DELETE,
        &format!("assignments/{id}"),
        &admin,
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT, "{}", revoked.body);
    let again = call(
        &env,
        Method::DELETE,
        &format!("assignments/{id}"),
        &admin,
        None,
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND, "{}", again.body);
    assert_eq!(
        audited(
            &env,
            users.id(UserRole::AdminSekolah),
            "user_role_assignment"
        )
        .await
        .len(),
        2
    );
}

#[tokio::test]
async fn batasan_dan_mode_kebijakan() {
    let (env, users, admin) = prepared().await;

    let constraints = call(&env, Method::GET, "constraints", &admin, None).await;
    assert_eq!(constraints.status, StatusCode::OK, "{}", constraints.body);
    let sod = constraints.body["sod"].as_array().expect("sod");
    assert_eq!(sod.len(), 7);
    for row in sod {
        assert_eq!(row["kind"], "ssd");
        assert_eq!(row["max_count"], 1);
        assert_eq!(row["is_system"], true);
    }
    let conflict: Vec<_> = sod
        .iter()
        .filter(|row| row["constraint"] == "ssd_package_author_proctor")
        .collect();
    assert_eq!(conflict.len(), 1, "{sod:?}");
    assert_eq!(conflict[0]["enabled"], false);
    assert_eq!(
        sod.iter()
            .filter(|row| row["constraint"] == "ssd_student_staff" && row["enabled"] == true)
            .count(),
        6
    );
    assert_eq!(
        constraints.body["cardinality"],
        json!([{
            "role": constraints.body["cardinality"][0]["role"],
            "min_active": 1,
            "max_active": null,
            "active_count": 1,
        }])
    );
    assert_eq!(
        constraints.body["cardinality"][0]["role"]["key"],
        "admin_sekolah"
    );

    let policies = call(&env, Method::GET, "policies", &admin, None).await;
    assert_eq!(policies.status, StatusCode::OK, "{}", policies.body);
    let ids: Vec<&str> = policies.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "ABAC-02",
            "ABAC-03",
            "ABAC-04",
            "ABAC-05",
            "ABAC-06",
            "ABAC-07",
            "BASE",
            TEST_POLICY
        ]
    );

    let changed = call(
        &env,
        Method::PATCH,
        &format!("policies/{TEST_POLICY}"),
        &admin,
        Some(json!({ "mode": "shadow" })),
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(
        changed.body,
        json!({
            "id": TEST_POLICY,
            "mode": "shadow",
            "default_mode": "off",
            "locked": false,
            "params": {},
        })
    );
    assert_eq!(
        audited(&env, users.id(UserRole::AdminSekolah), "authz_policy")
            .await
            .len(),
        1
    );

    let locked = call(
        &env,
        Method::PATCH,
        "policies/ABAC-03",
        &admin,
        Some(json!({ "mode": "off" })),
    )
    .await;
    assert_eq!(locked.status, StatusCode::FORBIDDEN, "{}", locked.body);
    assert_eq!(locked.body["details"]["policy_id"], "ABAC-03");
    let unknown = call(
        &env,
        Method::PATCH,
        "policies/UJI-99",
        &admin,
        Some(json!({ "mode": "off" })),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.body);
    let params = call(
        &env,
        Method::PATCH,
        &format!("policies/{TEST_POLICY}"),
        &admin,
        Some(json!({ "mode": "off", "params": { "batas": 1 } })),
    )
    .await;
    field_error(&params, "params");
    let mode = call(
        &env,
        Method::PATCH,
        &format!("policies/{TEST_POLICY}"),
        &admin,
        Some(json!({ "mode": "audit" })),
    )
    .await;
    field_error(&mode, "mode");
}
