//! F1-02.1: siswa `/api/v1/admin/students` (PRD MST-01, AUTH-10, Q-114) dengan PostgreSQL dan
//! Dragonfly asli: akun login peran `siswa`, password Kartu Login yang di-hash dan dienkripsi DEK
//! tenant (BE §8.6) tanpa pernah dikembalikan, validasi dan keunikan, daftar urut kelas lalu nama
//! dengan saringan dan cursor, nonaktif dan hapus yang mencabut sesi, SSD Siswa ↔ staf, serta
//! isolasi tenant. Akses per peran diuji suite `tests/authz`. Semua data sintetis.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use domain::student::CardPassword;
use infrastructure::crypto::{Dek, WrappedDek, card_password_aad};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, login, role_permissions, seed};
use crate::support::{A, Env, HOST_A, NODES, Reply, keys, setup};

const B: &str = "0193a000-0000-7000-8000-00000000b001";
const PATH: &str = "/api/v1/admin/students";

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

fn request(method: Method, path: &str, access: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, HOST_A);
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

async fn call(env: &Env, method: Method, path: &str, who: &Login, body: Option<Value>) -> Reply {
    env.send(request(method, path, Some(&who.access), body))
        .await
}

async fn create(env: &Env, who: &Login, body: Value) -> Reply {
    call(env, Method::POST, PATH, who, Some(body)).await
}

async fn patch(env: &Env, who: &Login, id: &str, body: Value) -> Reply {
    call(env, Method::PATCH, &format!("{PATH}/{id}"), who, Some(body)).await
}

async fn list(env: &Env, who: &Login, query: &str) -> Reply {
    call(env, Method::GET, &format!("{PATH}{query}"), who, None).await
}

fn created(reply: &Reply) -> (String, String) {
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    (
        reply.body["id"].as_str().expect("id").to_owned(),
        reply.body["user_id"].as_str().expect("user_id").to_owned(),
    )
}

fn fields(reply: &Reply) -> Value {
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], "validation_failed");
    reply.body["details"]["fields"].clone()
}

fn names(reply: &Reply) -> Vec<String> {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["name"].as_str().expect("name").to_owned())
        .collect()
}

/// Kelas tenant langsung lewat superuser; mengembalikan ID-nya.
async fn class(env: &Env, tenant: &str, code: &str, grade: i16) -> String {
    sqlx::query_scalar(
        "INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ($1::uuid, uuidv7(), $2, $3) RETURNING id::text",
    )
    .bind(tenant)
    .bind(code)
    .bind(grade)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("kelas")
}

async fn student_login(env: &Env, username: &str, password: &str) -> Reply {
    env.send(request(
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "username": username, "password": password, "device_id": "perangkat-siswa" })),
    ))
    .await
}

async fn logout(env: &Env, access: &str) -> Reply {
    env.send(request(
        Method::POST,
        "/api/v1/auth/logout",
        Some(access),
        None,
    ))
    .await
}

fn access_token(reply: &Reply) -> String {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["access_token"]
        .as_str()
        .expect("access_token")
        .to_owned()
}

/// DEK tenant, dibuka dengan KEK uji.
pub(crate) async fn dek(env: &Env, tenant: &str) -> Dek {
    let (bytes, kek_version): (Vec<u8>, i32) =
        sqlx::query_as("SELECT dek_wrapped, dek_kek_version FROM tenants WHERE id = $1::uuid")
            .bind(tenant)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("DEK");
    keys()
        .unwrap_dek(
            Uuid::parse_str(tenant).expect("uuid"),
            &WrappedDek { bytes, kek_version },
        )
        .expect("buka DEK")
}

pub(crate) async fn ciphertext(env: &Env, student: &str) -> Vec<u8> {
    sqlx::query_scalar("SELECT card_password_enc FROM students WHERE id = $1::uuid")
        .bind(student)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("ciphertext")
}

pub(crate) fn aad(tenant: &str, student: &str) -> Vec<u8> {
    card_password_aad(
        Uuid::parse_str(tenant).expect("uuid"),
        Uuid::parse_str(student).expect("uuid"),
    )
}

#[tokio::test]
async fn siswa_dibuat_dengan_akun_peran_siswa_dan_password_terenkripsi() {
    let (env, admin) = prepared().await;
    let kelas = class(&env, A, "X-IPA-1", 10).await;

    let reply = create(
        &env,
        &admin,
        json!({
            "username": " ani.lestari ",
            "nisn": "0012345678",
            "name": " Ani Lestari ",
            "religion": "Islam",
            "class_id": kelas,
            "password": "kartu-ani-1",
        }),
    )
    .await;
    let (ani, ani_user) = created(&reply);
    let body = &reply.body;
    assert_eq!(body["username"], "ani.lestari");
    assert_eq!(body["nisn"], "0012345678");
    assert_eq!(body["name"], "Ani Lestari");
    assert_eq!(body["religion"], "Islam");
    assert_eq!(body["class_id"], json!(kelas));
    assert_eq!(body["session_slot_id"], Value::Null);
    assert_eq!(body["room_id"], Value::Null);
    assert_eq!(body["status"], "active");
    let text = body.to_string();
    assert!(
        !text.contains("password") && !text.contains("kartu-ani-1"),
        "{text}"
    );

    // Akun peran `siswa` dengan penugasan peran sistem `siswa` cakupan tenant, tercatat di audit.
    let mut su = env.superuser().await;
    let (role, hash): (String, String) =
        sqlx::query_as("SELECT role, password_hash FROM users WHERE id = $1::uuid")
            .bind(&ani_user)
            .fetch_one(&mut su)
            .await
            .expect("akun");
    assert_eq!(role, "siswa");
    assert!(hash.starts_with("$argon2id$"), "{hash}");
    let assigned: (String, String, Option<String>) = sqlx::query_as(
        "SELECT r.key, a.scope_type, a.granted_by::text
           FROM user_role_assignments a JOIN roles r ON r.tenant_id = a.tenant_id AND r.id = a.role_id
          WHERE a.user_id = $1::uuid",
    )
    .bind(&ani_user)
    .fetch_one(&mut su)
    .await
    .expect("penugasan");
    assert_eq!(
        assigned,
        (
            "siswa".to_owned(),
            "tenant".to_owned(),
            Some(admin.user.clone())
        )
    );
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs
          WHERE action = 'access:manage' AND resource_type = 'user_role_assignment'
            AND details ->> 'user_id' = $1 AND actor_id = $2::uuid",
    )
    .bind(&ani_user)
    .bind(&admin.user)
    .fetch_one(&mut su)
    .await
    .expect("audit");
    assert_eq!(audited, 1);

    // Password yang diketik: login berhasil, ciphertext terbuka hanya dengan DEK dan ID siswanya.
    access_token(&student_login(&env, "ani.lestari", "kartu-ani-1").await);
    let dek_a = dek(&env, A).await;
    let sealed = ciphertext(&env, &ani).await;
    assert_eq!(
        dek_a.decrypt_field(&aad(A, &ani), &sealed).expect("buka"),
        b"kartu-ani-1"
    );

    // Password kosong: dibuat server, 8 karakter tanpa huruf/angka yang membingungkan.
    let reply = create(
        &env,
        &admin,
        json!({ "username": "budi", "name": "Budi", "class_id": kelas, "password": "" }),
    )
    .await;
    let (budi, _) = created(&reply);
    let generated = String::from_utf8(
        dek_a
            .decrypt_field(&aad(A, &budi), &ciphertext(&env, &budi).await)
            .expect("buka"),
    )
    .expect("utf-8");
    assert_eq!(generated.len(), CardPassword::GENERATED_LEN);
    assert!(
        generated
            .bytes()
            .all(|b| CardPassword::GENERATED_ALPHABET.contains(&b)),
        "{generated}"
    );
    access_token(&student_login(&env, "budi", &generated).await);

    // Ciphertext tidak dapat dipindah: ID siswa lain atau DEK tenant lain gagal membukanya.
    assert!(dek_a.decrypt_field(&aad(A, &budi), &sealed).is_err());
    assert!(dek_a.decrypt_field(&aad(B, &ani), &sealed).is_err());
    assert!(
        dek(&env, B)
            .await
            .decrypt_field(&aad(A, &ani), &sealed)
            .is_err()
    );
    sqlx::query("UPDATE students SET card_password_enc = $2 WHERE id = $1::uuid")
        .bind(&budi)
        .bind(&sealed)
        .execute(&mut su)
        .await
        .expect("salin ciphertext");
    assert!(
        dek_a
            .decrypt_field(&aad(A, &budi), &ciphertext(&env, &budi).await)
            .is_err()
    );
}

#[tokio::test]
async fn validasi_dan_keunikan_username_serta_nisn() {
    let (env, admin) = prepared().await;
    let kelas = class(&env, A, "X-IPA-1", 10).await;
    let dihapus = class(&env, A, "X-IPA-2", 10).await;
    sqlx::query("UPDATE classes SET deleted_at = now() WHERE id = $1::uuid")
        .bind(&dihapus)
        .execute(&mut env.superuser().await)
        .await
        .expect("hapus kelas");

    assert_eq!(
        fields(&create(&env, &admin, json!({})).await),
        json!([
            { "field": "username", "code": "required" },
            { "field": "name", "code": "required" },
            { "field": "class_id", "code": "required" },
        ])
    );
    assert_eq!(
        fields(
            &create(
                &env,
                &admin,
                json!({
                    "username": "ab",
                    "nisn": "12345",
                    "name": "x".repeat(101),
                    "religion": "islam",
                    "class_id": "bukan-uuid",
                    "password": "12345",
                }),
            )
            .await
        ),
        json!([
            { "field": "username", "code": "invalid" },
            { "field": "nisn", "code": "invalid" },
            { "field": "name", "code": "invalid" },
            { "field": "religion", "code": "invalid" },
            { "field": "class_id", "code": "invalid" },
            { "field": "password", "code": "invalid" },
        ])
    );

    created(
        &create(
            &env,
            &admin,
            json!({ "username": "Citra", "nisn": "0000000001", "name": "Citra", "class_id": kelas }),
        )
        .await,
    );
    // Username unik di antara semua akun tenant (juga staf) tanpa membedakan huruf besar/kecil;
    // master data yang dihapus atau tidak dikenal ditolak.
    assert_eq!(
        fields(
            &create(
                &env,
                &admin,
                json!({
                    "username": "AUTHZ-guru",
                    "nisn": "0000000001",
                    "name": "Dewi",
                    "class_id": dihapus,
                    "session_slot_id": Uuid::now_v7().to_string(),
                    "room_id": Uuid::now_v7().to_string(),
                }),
            )
            .await
        ),
        json!([
            { "field": "username", "code": "taken" },
            { "field": "nisn", "code": "taken" },
            { "field": "class_id", "code": "invalid" },
            { "field": "session_slot_id", "code": "invalid" },
            { "field": "room_id", "code": "invalid" },
        ])
    );
    assert_eq!(
        fields(
            &create(
                &env,
                &admin,
                json!({ "username": "citra", "name": "C", "class_id": kelas })
            )
            .await
        ),
        json!([{ "field": "username", "code": "taken" }])
    );

    // Pembuatan bersamaan dengan username yang sama: tepat satu berhasil (indeks unik).
    let names = [" kembar ", "KEMBAR", "Kembar"];
    let send = |i: usize| {
        env.send_to(
            i % NODES,
            request(
                Method::POST,
                PATH,
                Some(&admin.access),
                Some(json!({ "username": names[i], "name": "Kembar", "class_id": kelas })),
            ),
        )
    };
    let (a, b, c) = tokio::join!(send(0), send(1), send(2));
    let ok = [&a, &b, &c]
        .into_iter()
        .filter(|reply| reply.status == StatusCode::CREATED)
        .count();
    assert_eq!(ok, 1, "{} {} {}", a.body, b.body, c.body);
    for reply in [&a, &b, &c] {
        if reply.status != StatusCode::CREATED {
            assert_eq!(
                fields(reply),
                json!([{ "field": "username", "code": "taken" }])
            );
        }
    }
}

#[tokio::test]
async fn daftar_urut_kelas_lalu_nama_dengan_saringan_dan_cursor() {
    let (env, admin) = prepared().await;
    let xi = class(&env, A, "XI-IPS-1", 11).await;
    let x2 = class(&env, A, "X-IPA-2", 10).await;
    let x1 = class(&env, A, "X-IPA-1", 10).await;
    for (username, name, kelas, nisn) in [
        ("sis10", "Siswa 10", &x1, Some("0000000010")),
        ("sis2", "Siswa 2", &x1, None),
        ("eka", "Eka", &x2, None),
        ("adi", "Adi", &xi, Some("0000000099")),
    ] {
        created(
            &create(
                &env,
                &admin,
                json!({ "username": username, "name": name, "class_id": kelas, "nisn": nisn }),
            )
            .await,
        );
    }
    // Siswa tenant B tidak terlihat dan tidak dapat diubah dari tenant A.
    let kelas_b = class(&env, B, "VII-A", 7).await;
    let user_b = env
        .add_user(B, "siswa-b", "kata-sandi-uji-1", "active")
        .await;
    let student_b: String = sqlx::query_scalar(
        "INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
         VALUES ($1::uuid, uuidv7(), $2::uuid, 'Siswa B', $3::uuid, decode(repeat('01', 40), 'hex'))
         RETURNING id::text",
    )
    .bind(B)
    .bind(&user_b)
    .bind(&kelas_b)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("siswa B");

    let all = list(&env, &admin, "").await;
    assert_eq!(names(&all), ["Siswa 2", "Siswa 10", "Eka", "Adi"]);
    assert_eq!(all.body["next_cursor"], Value::Null);
    assert_eq!(
        names(&list(&env, &admin, &format!("?class_id={x1}")).await),
        ["Siswa 2", "Siswa 10"]
    );
    for (q, expected) in [
        ("SISWA", vec!["Siswa 2", "Siswa 10"]),
        ("0099", vec!["Adi"]),
        ("ek", vec!["Eka"]),
        ("%", vec![]),
    ] {
        assert_eq!(
            names(&list(&env, &admin, &format!("?q={q}")).await),
            expected,
            "{q}"
        );
    }

    let mut seen = Vec::new();
    let mut query = "?limit=1".to_owned();
    loop {
        let page = list(&env, &admin, &query).await;
        seen.extend(names(&page));
        match page.body["next_cursor"].as_str() {
            Some(cursor) => query = format!("?limit=1&cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(seen, ["Siswa 2", "Siswa 10", "Eka", "Adi"]);

    for query in [
        "?limit=0",
        "?limit=101",
        "?limit=x",
        "?cursor=zz",
        "?class_id=x",
    ] {
        assert_eq!(
            list(&env, &admin, query).await.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{query}"
        );
    }
    let reply = patch(&env, &admin, &student_b, json!({ "name": "Diubah" })).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    let reply = call(
        &env,
        Method::DELETE,
        &format!("{PATH}/{student_b}"),
        &admin,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    let reply = patch(&env, &admin, "bukan-uuid", json!({})).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
}

#[tokio::test]
async fn ubah_nonaktif_dan_hapus_mencabut_sesi() {
    let (env, admin) = prepared().await;
    let x1 = class(&env, A, "X-IPA-1", 10).await;
    let x2 = class(&env, A, "X-IPA-2", 10).await;
    let reply = create(
        &env,
        &admin,
        json!({
            "username": "fajar", "nisn": "0000000005", "name": "Fajar", "religion": "Kristen",
            "class_id": x1, "password": "kartu-fajar",
        }),
    )
    .await;
    let (id, _) = created(&reply);

    // Mengubah username, kelas, dan mengosongkan field opsional.
    let reply = patch(
        &env,
        &admin,
        &id,
        json!({ "username": "fajar.r", "class_id": x2, "nisn": null, "religion": null }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["username"], "fajar.r");
    assert_eq!(reply.body["class_id"], json!(x2));
    assert_eq!(reply.body["nisn"], Value::Null);
    assert_eq!(reply.body["religion"], Value::Null);
    let access = access_token(&student_login(&env, "fajar.r", "kartu-fajar").await);

    // Nonaktif: sesi dicabut dan login ditolak; aktif kembali bisa login.
    let reply = patch(&env, &admin, &id, json!({ "is_active": false })).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["status"], "inactive");
    assert_eq!(logout(&env, &access).await.body["code"], "session_revoked");
    assert_eq!(
        student_login(&env, "fajar.r", "kartu-fajar").await.body["code"],
        "invalid_credentials"
    );
    let reply = patch(&env, &admin, &id, json!({ "is_active": true })).await;
    assert_eq!(reply.body["status"], "active", "{}", reply.body);
    let access = access_token(&student_login(&env, "fajar.r", "kartu-fajar").await);

    // Hapus: sesi dicabut, akun nonaktif, username tetap terpakai.
    let reply = call(&env, Method::DELETE, &format!("{PATH}/{id}"), &admin, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(logout(&env, &access).await.body["code"], "session_revoked");
    assert_eq!(
        student_login(&env, "fajar.r", "kartu-fajar").await.body["code"],
        "invalid_credentials"
    );
    assert!(names(&list(&env, &admin, "").await).is_empty());
    let reply = patch(&env, &admin, &id, json!({ "name": "Lagi" })).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    assert_eq!(
        fields(
            &create(
                &env,
                &admin,
                json!({ "username": "Fajar.R", "name": "F", "class_id": x1 })
            )
            .await
        ),
        json!([{ "field": "username", "code": "taken" }])
    );
    // NISN siswa yang dihapus boleh dipakai lagi.
    created(
        &create(
            &env,
            &admin,
            json!({ "username": "gita", "nisn": "0000000005", "name": "Gita", "class_id": x1 }),
        )
        .await,
    );
}

/// Q-144: kelas, sesi, dan ruang yang sudah dihapus dari master tetap terbaca namanya, dan data
/// siswa lain masih dapat diubah tanpa mengirim ulang rujukan lama itu.
#[tokio::test]
async fn nama_master_yang_dihapus_tetap_terbaca() {
    let (env, admin) = prepared().await;
    let kelas = class(&env, A, "X-IPA-1", 10).await;
    let mut master = Vec::new();
    for (path, name) in [("session-slots", "Sesi 1"), ("rooms", "Lab A")] {
        let path = format!("/api/v1/admin/{path}");
        let reply = call(
            &env,
            Method::POST,
            &path,
            &admin,
            Some(json!({ "name": name })),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        let id = reply.body["id"].as_str().expect("id").to_owned();
        master.push((format!("{path}/{id}"), id));
    }
    let reply = create(
        &env,
        &admin,
        json!({
            "username": "ani",
            "name": "Ani",
            "class_id": kelas,
            "session_slot_id": master[0].1,
            "room_id": master[1].1,
        }),
    )
    .await;
    let (ani, _) = created(&reply);
    let check = |body: &Value| {
        assert_eq!(body["class_code"], "X-IPA-1", "{body}");
        assert_eq!(body["session_slot_name"], "Sesi 1", "{body}");
        assert_eq!(body["room_name"], "Lab A", "{body}");
    };
    check(&reply.body);

    let class_path = format!("/api/v1/admin/classes/{kelas}");
    for path in [&class_path, &master[0].0, &master[1].0] {
        let reply = call(&env, Method::DELETE, path, &admin, None).await;
        assert_eq!(
            reply.status,
            StatusCode::NO_CONTENT,
            "{path}: {}",
            reply.body
        );
    }
    let reply = list(&env, &admin, "").await;
    assert_eq!(names(&reply), ["Ani"]);
    check(&reply.body["items"][0]);

    let reply = patch(&env, &admin, &ani, json!({ "name": "Ani Baru" })).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["name"], "Ani Baru");
    check(&reply.body);
    let reply = patch(&env, &admin, &ani, json!({ "room_id": master[1].1 })).await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "room_id", "code": "invalid" }])
    );
    let reply = patch(
        &env,
        &admin,
        &ani,
        json!({ "session_slot_id": null, "room_id": null }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["session_slot_name"], Value::Null);
    assert_eq!(reply.body["room_name"], Value::Null);
}

#[tokio::test]
async fn siswa_tidak_dapat_diberi_peran_staf() {
    let (env, admin) = prepared().await;
    let kelas = class(&env, A, "X-IPA-1", 10).await;
    let reply = create(
        &env,
        &admin,
        json!({ "username": "hana", "name": "Hana", "class_id": kelas }),
    )
    .await;
    let (_, user) = created(&reply);
    let (guru, _) = role_permissions(&env, "guru").await;
    let reply = call(
        &env,
        Method::POST,
        "/api/v1/admin/access/assignments",
        &admin,
        Some(json!({ "user_id": user, "role_id": guru, "scope": { "type": "tenant" } })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "constraint_violation");
    assert_eq!(reply.body["details"]["constraint"], "ssd_student_staff");
}
