//! F1-03.1: guru dan staf `/api/v1/admin/system-users` (PRD MST-08, SET-05, 3.4; Q-109, Q-142)
//! dengan PostgreSQL dan Dragonfly asli: akun beserta penugasan peran awalnya, password yang hanya
//! tampil bila dibuat server, pencabutan sesi, proteksi akun sendiri/admin utama/admin terakhir,
//! pencegahan naik hak lewat peran kustom, daftar berhalaman, dan isolasi tenant. Akses per peran
//! diuji suite `tests/authz`. Semua data sintetis.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use serde_json::{Value, json};

use crate::authz::{Login, PASSWORD, login, role_permissions, seed};
use crate::support::{A, Env, HOST_A, Reply, setup};

const B: &str = "0193a000-0000-7000-8000-00000000b001";
const PATH: &str = "/api/v1/admin/system-users";

/// Lingkungan dengan peran sistem; admin yang masuk adalah admin utama tenant A.
async fn prepared() -> (Env, Login) {
    let env = setup().await;
    let users = seed(&env).await;
    let (_, id, username) = users
        .iter()
        .find(|(role, _, _)| *role == UserRole::AdminSekolah)
        .expect("admin");
    let admin = login(&env, id, username).await;
    (env, admin)
}

async fn call(env: &Env, method: Method, path: &str, access: &str, body: Option<Value>) -> Reply {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {access}"));
    let request = match body {
        Some(body) => request
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).expect("json"))),
        None => request.body(Body::empty()),
    };
    env.send(request.expect("request")).await
}

async fn create(env: &Env, who: &Login, body: Value) -> Reply {
    call(env, Method::POST, PATH, &who.access, Some(body)).await
}

async fn patch(env: &Env, who: &Login, id: &str, body: Value) -> Reply {
    let path = format!("{PATH}/{id}");
    call(env, Method::PATCH, &path, &who.access, Some(body)).await
}

async fn delete(env: &Env, who: &Login, id: &str) -> Reply {
    let path = format!("{PATH}/{id}");
    call(env, Method::DELETE, &path, &who.access, None).await
}

async fn list(env: &Env, who: &Login, query: &str) -> Reply {
    let path = format!("{PATH}{query}");
    let reply = call(env, Method::GET, &path, &who.access, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply
}

fn usernames(reply: &Reply) -> Vec<&str> {
    reply.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["username"].as_str().expect("username"))
        .collect()
}

/// Akun baru dengan password [`PASSWORD`]; mengembalikan ID-nya.
pub async fn account(env: &Env, who: &Login, username: &str, role: &str) -> String {
    let reply = create(
        env,
        who,
        json!({ "username": username, "name": username, "role": role, "password": PASSWORD }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body["id"].as_str().expect("id").to_owned()
}

pub async fn try_login(env: &Env, username: &str, password: &str) -> Reply {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/login")
        .header(HOST, HOST_A)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "username": username, "password": password }).to_string(),
        ));
    env.send(request.expect("request")).await
}

pub async fn me(env: &Env, access: &str) -> StatusCode {
    call(env, Method::GET, "/api/v1/auth/me", access, None)
        .await
        .status
}

pub async fn sql(env: &Env, sql: String) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut env.superuser().await)
        .await
        .expect("sql");
}

/// Peran kustom `key` milik tenant A dengan izin `keys`, ditugaskan ke `user`.
pub async fn custom_role(env: &Env, key: &str, keys: &[&str], user: &str) {
    let keys = keys.join("','");
    sql(
        env,
        format!(
            "INSERT INTO roles (tenant_id, id, key, name)
                 VALUES ('{A}', gen_random_uuid(), '{key}', '{key}');
             INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth)
                 SELECT tenant_id, id, id, 0 FROM roles WHERE tenant_id = '{A}' AND key = '{key}';
             INSERT INTO role_permissions (tenant_id, role_id, permission_key)
                 SELECT r.tenant_id, r.id, p.key FROM roles r, permissions p
                  WHERE r.tenant_id = '{A}' AND r.key = '{key}' AND p.key IN ('{keys}');"
        ),
    )
    .await;
    assign(env, key, user).await;
}

async fn assign(env: &Env, role: &str, user: &str) {
    sql(
        env,
        format!(
            "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type)
                 SELECT tenant_id, gen_random_uuid(), '{user}', id, 'tenant'
                   FROM roles WHERE tenant_id = '{A}' AND key = '{role}'"
        ),
    )
    .await;
}

fn assert_constraint(reply: &Reply, constraint: &str) {
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "constraint_violation");
    assert_eq!(reply.body["details"]["constraint"], constraint);
}

fn assert_needs_access_manage(reply: &Reply) {
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(reply.body["details"]["permission"], "access:manage");
}

#[tokio::test]
async fn akun_dibuat_dengan_penugasan_awal_dan_password_buatan_server_sekali_tampil() {
    let (env, admin) = prepared().await;
    let reply = create(
        &env,
        &admin,
        json!({ "username": " budi.santoso ", "name": " Budi Santoso ", "role": "guru" }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let id = reply.body["id"].as_str().expect("id").to_owned();
    let password = reply.body["generated_password"].as_str().expect("password");
    assert_eq!(password.chars().count(), 20);
    assert_eq!(reply.body["username"], "budi.santoso");
    assert_eq!(reply.body["name"], "Budi Santoso");
    assert_eq!(reply.body["role"], "guru");
    assert_eq!(reply.body["status"], "active");
    assert_eq!(reply.body["is_primary"], false);

    // Langsung bisa masuk dengan izin guru.
    let session = try_login(&env, "budi.santoso", password).await;
    assert_eq!(session.status, StatusCode::OK, "{}", session.body);
    let access = session.body["access_token"].as_str().expect("token");
    let packages = call(
        &env,
        Method::GET,
        "/api/v1/admin/question-packages",
        access,
        None,
    )
    .await;
    assert_eq!(packages.status, StatusCode::OK, "{}", packages.body);

    let listed = list(&env, &admin, "?q=budi").await;
    assert_eq!(usernames(&listed), ["budi.santoso"]);
    assert!(listed.body["items"][0].get("generated_password").is_none());

    // Akun dan penugasannya diaudit; password tidak ada di audit maupun disimpan sebagai teks.
    let audit: Vec<(String, String)> = sqlx::query_as(
        "SELECT action, details::text FROM audit_logs
          WHERE tenant_id = $1::uuid AND actor_id = $2::uuid
            AND (resource_id = $3 OR details->>'user_id' = $3) ORDER BY 1",
    )
    .bind(A)
    .bind(&admin.user)
    .bind(&id)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("audit");
    let actions: Vec<&str> = audit.iter().map(|(action, _)| action.as_str()).collect();
    assert_eq!(actions, ["access:manage", "user:create"]);
    assert!(audit.iter().all(|(_, details)| !details.contains(password)));
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1::uuid")
        .bind(&id)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("hash");
    assert!(hash.starts_with("$argon2id$"));

    // Username unik terhadap semua akun tanpa membedakan huruf besar/kecil.
    let taken = create(
        &env,
        &admin,
        json!({ "username": "BUDI.Santoso", "name": "Budi", "role": "guru" }),
    )
    .await;
    assert_eq!(taken.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        taken.body["details"]["fields"],
        json!([{ "field": "username", "code": "taken" }])
    );
}

#[tokio::test]
async fn ganti_password_dan_nonaktif_mencabut_sesi() {
    let (env, admin) = prepared().await;
    let id = account(&env, &admin, "guru-1", "guru").await;
    let old = login(&env, &id, "guru-1").await;

    // Mengubah nama saja tidak mencabut sesi.
    let renamed = patch(&env, &admin, &id, json!({ "name": "Guru Satu" })).await;
    assert_eq!(renamed.body["name"], "Guru Satu", "{}", renamed.body);
    assert_eq!(renamed.body["generated_password"], Value::Null);
    assert_eq!(me(&env, &old.access).await, StatusCode::OK);

    let changed = patch(&env, &admin, &id, json!({ "password": "password-baru-1" })).await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert!(!changed.body.to_string().contains("password-baru-1"));
    assert_eq!(me(&env, &old.access).await, StatusCode::UNAUTHORIZED);
    let stale = try_login(&env, "guru-1", PASSWORD).await;
    assert_eq!(stale.status, StatusCode::UNAUTHORIZED);
    let fresh = try_login(&env, "guru-1", "password-baru-1").await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.body);

    let off = patch(&env, &admin, &id, json!({ "is_active": false })).await;
    assert_eq!(off.body["status"], "inactive", "{}", off.body);
    let access = fresh.body["access_token"].as_str().expect("token");
    assert_eq!(me(&env, access).await, StatusCode::UNAUTHORIZED);
    let denied = try_login(&env, "guru-1", "password-baru-1").await;
    assert_eq!(denied.body["code"], "invalid_credentials");

    // Aktif kembali dengan password buatan server.
    let on = patch(
        &env,
        &admin,
        &id,
        json!({ "is_active": true, "password": "" }),
    )
    .await;
    assert_eq!(on.body["status"], "active", "{}", on.body);
    let generated = on.body["generated_password"].as_str().expect("password");
    let again = try_login(&env, "guru-1", generated).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
}

#[tokio::test]
async fn akun_sendiri_admin_utama_dan_admin_terakhir_dilindungi() {
    let (env, primary) = prepared().await;
    let second = account(&env, &primary, "admin-2", "admin_sekolah").await;
    let second_login = login(&env, &second, "admin-2").await;
    let listed = list(&env, &primary, "?role=admin_sekolah").await;
    let flags: Vec<(&str, bool)> = listed.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| {
            (
                item["username"].as_str().expect("username"),
                item["is_primary"].as_bool().expect("is_primary"),
            )
        })
        .collect();
    assert_eq!(flags, [("admin-2", false), ("authz-admin_sekolah", true)]);

    let off = json!({ "is_active": false });
    for (who, target, constraint) in [
        (&primary, &primary.user, "self_account"),
        (&second_login, &second, "self_account"),
        (&second_login, &primary.user, "primary_admin"),
    ] {
        assert_constraint(&patch(&env, who, target, off.clone()).await, constraint);
        assert_constraint(&delete(&env, who, target).await, constraint);
    }

    // Admin bermasa berlaku tidak menggantikan admin tetap terakhir (Q-062).
    let temporary = account(&env, &primary, "admin-3", "admin_sekolah").await;
    let temporary_login = login(&env, &temporary, "admin-3").await;
    sql(
        &env,
        format!(
            "UPDATE user_role_assignments SET valid_until = now() + interval '1 day'
              WHERE user_id = '{temporary}';
             UPDATE users SET status = 'inactive' WHERE id = '{}'",
            primary.user
        ),
    )
    .await;
    assert_constraint(
        &patch(&env, &temporary_login, &second, off.clone()).await,
        "cardinality_min_active",
    );
    assert_constraint(
        &delete(&env, &temporary_login, &second).await,
        "cardinality_min_active",
    );
    assert_eq!(me(&env, &second_login.access).await, StatusCode::OK);
}

#[tokio::test]
async fn dua_admin_saling_menonaktifkan_bersamaan_menyisakan_satu() {
    let (env, primary) = prepared().await;
    let first = account(&env, &primary, "admin-1", "admin_sekolah").await;
    let second = account(&env, &primary, "admin-2", "admin_sekolah").await;
    let first_login = login(&env, &first, "admin-1").await;
    let second_login = login(&env, &second, "admin-2").await;
    sql(
        &env,
        format!(
            "UPDATE users SET status = 'inactive' WHERE id = '{}'",
            primary.user
        ),
    )
    .await;
    let (one, two) = tokio::join!(
        patch(&env, &first_login, &second, json!({ "is_active": false })),
        patch(&env, &second_login, &first, json!({ "is_active": false })),
    );
    let accepted = [&one, &two]
        .iter()
        .filter(|reply| reply.status == StatusCode::OK)
        .count();
    assert_eq!(accepted, 1, "{} / {}", one.body, two.body);
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM users
          WHERE tenant_id = $1::uuid AND role = 'admin_sekolah' AND status = 'active'",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("admin aktif");
    assert_eq!(active, 1);
}

#[tokio::test]
async fn peran_kustom_users_manage_tidak_dapat_naik_hak() {
    let (env, admin) = prepared().await;
    let clerk = account(&env, &admin, "tata-usaha", "guru").await;
    custom_role(&env, "tata_usaha", &["users:view", "users:manage"], &clerk).await;
    let clerk = login(&env, &clerk, "tata-usaha").await;

    // Akun Admin Sekolah baru, dan pengambilalihan akun berperan terkunci.
    assert_needs_access_manage(
        &create(
            &env,
            &clerk,
            json!({ "username": "admin-gelap", "name": "X", "role": "admin_sekolah", "password": PASSWORD }),
        )
        .await,
    );
    let second = account(&env, &admin, "admin-2", "admin_sekolah").await;
    let operator = account(&env, &admin, "operator-2", "operator").await;
    // Admin lewat penugasan: `users.role`-nya tetap guru.
    let promoted = account(&env, &admin, "guru-admin", "guru").await;
    assign(&env, "admin_sekolah", &promoted).await;
    // Peran kustom yang mewarisi peran terkunci ikut dilindungi.
    let heir = account(&env, &admin, "guru-waris", "guru").await;
    custom_role(&env, "wakil", &["master:view"], &heir).await;
    let (operator_role, _) = role_permissions(&env, "operator").await;
    sql(
        &env,
        format!(
            "INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth)
                 SELECT tenant_id, id, '{operator_role}', 1 FROM roles
                  WHERE tenant_id = '{A}' AND key = 'wakil'"
        ),
    )
    .await;
    for target in [&admin.user, &second, &operator, &promoted, &heir] {
        for body in [
            json!({ "password": "ambil-alih-1" }),
            json!({ "is_active": false }),
            json!({ "name": "Diubah" }),
        ] {
            assert_needs_access_manage(&patch(&env, &clerk, target, body).await);
        }
        assert_needs_access_manage(&delete(&env, &clerk, target).await);
    }
    // Tidak ada yang berubah: password lama tetap berlaku.
    login(&env, &second, "admin-2").await;

    // Akun biasa tetap dapat dikelola, dan admin dapat mengelola semuanya.
    let teacher = account(&env, &clerk, "guru-baru", "guru").await;
    let gone = delete(&env, &clerk, &teacher).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.body);
    let ok = patch(&env, &admin, &operator, json!({ "name": "Operator Dua" })).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
}

#[tokio::test]
async fn penugasan_awal_tunduk_kardinalitas_dan_tidak_meninggalkan_akun() {
    let (env, admin) = prepared().await;
    let (proctor, _) = role_permissions(&env, "proktor").await;
    // Seed sudah punya satu proktor aktif.
    sql(
        &env,
        format!(
            "INSERT INTO role_cardinality (tenant_id, role_id, min_active, max_active)
                 VALUES ('{A}', '{proctor}', 0, 1)
             ON CONFLICT (tenant_id, role_id) DO UPDATE SET max_active = 1"
        ),
    )
    .await;
    let body = json!({ "username": "proktor-2", "name": "Proktor Dua", "role": "proktor" });
    assert_constraint(
        &create(&env, &admin, body.clone()).await,
        "cardinality_max_active",
    );
    assert!(usernames(&list(&env, &admin, "?q=proktor-2").await).is_empty());

    // Menonaktifkan proktor lama memberi tempat, dan yang lama tidak dapat aktif kembali.
    let listed = list(&env, &admin, "?role=proktor").await;
    let old = listed.body["items"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let off = patch(&env, &admin, &old, json!({ "is_active": false })).await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    let added = create(&env, &admin, body).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
    assert_constraint(
        &patch(&env, &admin, &old, json!({ "is_active": true })).await,
        "cardinality_max_active",
    );
}

#[tokio::test]
async fn daftar_urut_bersaringan_dan_akun_tanpa_profil() {
    let (env, admin) = prepared().await;
    for (username, name) in [("z-1", "Guru 10"), ("z-2", "guru 2"), ("z-3", "Ani")] {
        let reply = create(
            &env,
            &admin,
            json!({ "username": username, "name": name, "role": "guru", "password": PASSWORD }),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    }
    // Akun siswa dan akun tenant lain tidak pernah tampil atau dapat diubah.
    let student = env
        .add_user_as(A, "siswa-x", PASSWORD, "siswa", "active")
        .await;
    let foreign = env
        .add_user_as(B, "guru-b", PASSWORD, "guru", "active")
        .await;
    for id in [student.as_str(), foreign.as_str(), "bukan-uuid"] {
        let reply = patch(&env, &admin, id, json!({ "name": "X" })).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
        assert_eq!(delete(&env, &admin, id).await.status, StatusCode::NOT_FOUND);
    }

    let all = list(&env, &admin, "?limit=100").await;
    let expected = usernames(&all);
    // Bernama lebih dulu (urutan alami), lalu tanpa nama menurut username.
    assert_eq!(expected[..3], ["z-3", "z-2", "z-1"]);
    assert_eq!(expected[3], "authz-admin_sekolah");
    assert_eq!(all.body["items"][3]["name"], Value::Null);
    assert!(!expected.contains(&"siswa-x") && !expected.contains(&"guru-b"));

    let mut paged = Vec::new();
    let mut query = "?limit=2".to_owned();
    loop {
        let page = list(&env, &admin, &query).await;
        paged.extend(usernames(&page).into_iter().map(str::to_owned));
        match page.body["next_cursor"].as_str() {
            Some(cursor) => query = format!("?limit=2&cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(paged, expected);

    // Akun tanpa profil dapat diberi nama, dan bila dihapus hilang dari daftar.
    let find = |username: &str| {
        all.body["items"]
            .as_array()
            .expect("items")
            .iter()
            .find(|item| item["username"] == username)
            .and_then(|item| item["id"].as_str())
            .expect("akun")
            .to_owned()
    };
    let teacher = find("authz-guru");
    let named = patch(&env, &admin, &teacher, json!({ "name": "Bu Guru" })).await;
    assert_eq!(named.body["name"], "Bu Guru", "{}", named.body);
    let supervisor = find("authz-pengawas");
    let off = patch(&env, &admin, &supervisor, json!({ "is_active": false })).await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    assert_eq!(
        usernames(&list(&env, &admin, "?is_active=false").await),
        ["authz-pengawas"]
    );
    let deleted = delete(&env, &admin, &supervisor).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert!(usernames(&list(&env, &admin, "?q=pengawas").await).is_empty());
    let again = delete(&env, &admin, &supervisor).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    // Username akun terhapus tetap terpakai (Q-114).
    let reused = create(
        &env,
        &admin,
        json!({ "username": "authz-pengawas", "name": "Baru", "role": "pengawas" }),
    )
    .await;
    assert_eq!(reused.body["details"]["fields"][0]["code"], "taken");

    let bad = call(
        &env,
        Method::GET,
        &format!("{PATH}?role=siswa&is_active=ya"),
        &admin.access,
        None,
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}
