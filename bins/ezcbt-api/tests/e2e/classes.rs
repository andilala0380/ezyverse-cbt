//! F1-01.2: kelas `/api/v1/admin/classes` (PRD MST-04, Q-111) dengan PostgreSQL asli: kode
//! dinormalisasi sebelum disimpan dan diperiksa keunikannya (juga saat pembuatan bersamaan),
//! tingkat mengikuti jenjang tenant atau `tenant_settings.grade_levels`, soft delete, dan isolasi
//! tenant. Akses per peran diuji suite `tests/authz`.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use serde_json::{Value, json};

use crate::authz::{Login, login, seed};
use crate::support::{A, Env, HOST_A, NODES, Reply, setup};

const B: &str = "0193a000-0000-7000-8000-00000000b001";
const PATH: &str = "/api/v1/admin/classes";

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

fn request(method: Method, path: &str, who: &Login, body: Option<Value>) -> Request<Body> {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access));
    match body {
        Some(body) => request
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).expect("json"))),
        None => request.body(Body::empty()),
    }
    .expect("request")
}

async fn call(env: &Env, method: Method, path: &str, who: &Login, body: Option<Value>) -> Reply {
    env.send(request(method, path, who, body)).await
}

async fn create(env: &Env, who: &Login, body: Value) -> Reply {
    call(env, Method::POST, PATH, who, Some(body)).await
}

fn id_of(reply: &Reply) -> String {
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body["id"].as_str().expect("id").to_owned()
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

fn taken() -> Value {
    json!([{ "field": "class_code", "code": "taken" }])
}

/// Kode kelas tenant `tenant` yang belum dihapus, langsung dari database.
async fn stored_codes(env: &Env, tenant: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT class_code FROM classes
          WHERE tenant_id = $1::uuid AND deleted_at IS NULL ORDER BY class_code",
    )
    .bind(tenant)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("kode kelas")
}

#[tokio::test]
async fn kode_dinormalisasi_unik_dan_daftar_urut_tingkat() {
    let (env, admin) = prepared().await;

    let first = create(
        &env,
        &admin,
        json!({ "class_code": " x ipa_1 ", "major": "  IPA ", "grade_level": 10 }),
    )
    .await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    assert_eq!(first.body["class_code"], "X-IPA-1");
    assert_eq!(first.body["major"], "IPA");
    assert_eq!(first.body["grade_level"], 10);
    assert_eq!(stored_codes(&env, A).await, ["X-IPA-1"]);

    // Keunikan diperiksa pada bentuk yang sudah dinormalisasi.
    for code in ["X-IPA-1", "x  ipa 1", "x_IPA__1"] {
        let again = create(
            &env,
            &admin,
            json!({ "class_code": code, "grade_level": 11 }),
        )
        .await;
        assert_eq!(fields(&again), taken(), "{code}");
    }

    for body in [
        json!({ "class_code": "xii", "grade_level": 12 }),
        json!({ "class_code": "XI-IPS-1", "major": "IPS", "grade_level": 11 }),
        json!({ "class_code": "x ipa 2", "major": "IPA", "grade_level": 10 }),
    ] {
        let reply = create(&env, &admin, body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    }
    let list = call(&env, Method::GET, PATH, &admin, None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let items: Vec<(Value, Value, Value)> = list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| {
            (
                item["grade_level"].clone(),
                item["class_code"].clone(),
                item["major"].clone(),
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            (json!(10), json!("X-IPA-1"), json!("IPA")),
            (json!(10), json!("X-IPA-2"), json!("IPA")),
            (json!(11), json!("XI-IPS-1"), json!("IPS")),
            (json!(12), json!("XII"), Value::Null),
        ],
        "urut tingkat lalu kode"
    );
}

#[tokio::test]
async fn validasi_field_dan_tingkat_tenant() {
    let (env, admin) = prepared().await;

    let empty = create(&env, &admin, json!({})).await;
    assert_eq!(
        fields(&empty),
        json!([
            { "field": "class_code", "code": "required" },
            { "field": "grade_level", "code": "required" },
        ])
    );
    // Tenant A berjenjang SMA (10–12): tingkat SMP ditolak.
    let bad = create(
        &env,
        &admin,
        json!({ "class_code": "X--1", "major": "J".repeat(65), "grade_level": 7 }),
    )
    .await;
    assert_eq!(
        fields(&bad),
        json!([
            { "field": "class_code", "code": "invalid" },
            { "field": "major", "code": "invalid" },
            { "field": "grade_level", "code": "invalid" },
        ])
    );
    let twelve = create(
        &env,
        &admin,
        json!({ "class_code": "XII-1", "grade_level": 12 }),
    )
    .await;
    let twelve_path = format!("{PATH}/{}", id_of(&twelve));

    // `tenant_settings.grade_levels` menggantikan bawaan jenjang (PRD 4.6).
    sqlx::query("UPDATE tenant_settings SET grade_levels = '{10,11}' WHERE tenant_id = $1::uuid")
        .bind(A)
        .execute(&mut env.superuser().await)
        .await
        .expect("tingkat tenant");
    let refused = create(
        &env,
        &admin,
        json!({ "class_code": "XII-2", "grade_level": 12 }),
    )
    .await;
    assert_eq!(
        fields(&refused),
        json!([{ "field": "grade_level", "code": "invalid" }])
    );
    let eleven = create(
        &env,
        &admin,
        json!({ "class_code": "XI-1", "grade_level": 11 }),
    )
    .await;
    let eleven_path = format!("{PATH}/{}", id_of(&eleven));
    let moved = call(
        &env,
        Method::PATCH,
        &eleven_path,
        &admin,
        Some(json!({ "grade_level": 12 })),
    )
    .await;
    assert_eq!(
        fields(&moved),
        json!([{ "field": "grade_level", "code": "invalid" }])
    );
    // Kelas yang sudah ada tidak terpengaruh, dan field lain tetap dapat diubah.
    let renamed = call(
        &env,
        Method::PATCH,
        &twelve_path,
        &admin,
        Some(json!({ "class_code": "xii mipa" })),
    )
    .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["class_code"], "XII-MIPA");
    assert_eq!(renamed.body["grade_level"], 12);
}

#[tokio::test]
async fn pembuatan_bersamaan_dengan_kode_sama_hanya_berhasil_sekali() {
    let (env, admin) = prepared().await;
    for _round in 0..3 {
        let codes = ["x ipa 9", "X-IPA-9", "x_ipa_9"];
        let send = |i: usize| {
            env.send_to(
                i % NODES,
                request(
                    Method::POST,
                    PATH,
                    &admin,
                    Some(json!({ "class_code": codes[i], "grade_level": 10 })),
                ),
            )
        };
        let (a, b, c) = tokio::join!(send(0), send(1), send(2));
        let created = [&a, &b, &c]
            .into_iter()
            .filter(|reply| reply.status == StatusCode::CREATED)
            .count();
        assert_eq!(created, 1, "{} {} {}", a.body, b.body, c.body);
        for reply in [&a, &b, &c] {
            if reply.status != StatusCode::CREATED {
                assert_eq!(fields(reply), taken());
            }
        }
        assert_eq!(stored_codes(&env, A).await, ["X-IPA-9"]);
        sqlx::query("UPDATE classes SET deleted_at = now() WHERE tenant_id = $1::uuid")
            .bind(A)
            .execute(&mut env.superuser().await)
            .await
            .expect("bersihkan");
    }
}

#[tokio::test]
async fn ubah_dan_hapus_lunak() {
    let (env, admin) = prepared().await;
    let first = create(
        &env,
        &admin,
        json!({ "class_code": "X-1", "grade_level": 10 }),
    )
    .await;
    let second = create(
        &env,
        &admin,
        json!({ "class_code": "X-2", "major": "IPA", "grade_level": 10 }),
    )
    .await;
    let first_path = format!("{PATH}/{}", id_of(&first));
    let second_path = format!("{PATH}/{}", id_of(&second));

    let clash = call(
        &env,
        Method::PATCH,
        &second_path,
        &admin,
        Some(json!({ "class_code": "x 1" })),
    )
    .await;
    assert_eq!(fields(&clash), taken());
    let blank = call(
        &env,
        Method::PATCH,
        &second_path,
        &admin,
        Some(json!({ "class_code": " " })),
    )
    .await;
    assert_eq!(
        fields(&blank),
        json!([{ "field": "class_code", "code": "required" }])
    );

    // Hanya field yang dikirim yang berubah; string kosong mengosongkan jurusan.
    let cleared = call(
        &env,
        Method::PATCH,
        &second_path,
        &admin,
        Some(json!({ "major": "", "grade_level": 11 })),
    )
    .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["class_code"], "X-2");
    assert_eq!(cleared.body["major"], Value::Null);
    assert_eq!(cleared.body["grade_level"], 11);
    let unchanged = call(&env, Method::PATCH, &second_path, &admin, Some(json!({}))).await;
    assert_eq!(unchanged.status, StatusCode::OK, "{}", unchanged.body);
    assert_eq!(unchanged.body["class_code"], "X-2");
    assert_eq!(unchanged.body["grade_level"], 11);

    let deleted = call(&env, Method::DELETE, &first_path, &admin, None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    let deleted_at: Option<String> = sqlx::query_scalar(
        "SELECT deleted_at::text FROM classes WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(A)
    .bind(id_of(&first))
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("baris tetap ada");
    assert!(deleted_at.is_some(), "soft delete (BE §10.5)");

    let list = call(&env, Method::GET, PATH, &admin, None).await;
    assert_eq!(list.body["items"].as_array().map(Vec::len), Some(1));
    for (method, body) in [
        (Method::DELETE, None),
        (Method::PATCH, Some(json!({ "grade_level": 12 }))),
    ] {
        let gone = call(&env, method.clone(), &first_path, &admin, body.clone()).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND, "{}", gone.body);
        assert_eq!(gone.body["code"], "not_found");
        let garbage = call(&env, method, &format!("{PATH}/bukan-uuid"), &admin, body).await;
        assert_eq!(garbage.status, StatusCode::NOT_FOUND, "{}", garbage.body);
    }
    // Kode kelas yang dihapus boleh dipakai lagi.
    let reused = create(
        &env,
        &admin,
        json!({ "class_code": "x-1", "grade_level": 12 }),
    )
    .await;
    assert_eq!(reused.status, StatusCode::CREATED, "{}", reused.body);
    assert_eq!(stored_codes(&env, A).await, ["X-1", "X-2"]);
}

#[tokio::test]
async fn kelas_tenant_lain_tidak_terlihat_dan_tidak_dapat_diubah() {
    let (env, admin) = prepared().await;
    let foreign: String = sqlx::query_scalar(
        "INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ($1::uuid, gen_random_uuid(), 'X-1', 7)
         RETURNING id::text",
    )
    .bind(B)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("kelas tenant B");

    let list = call(&env, Method::GET, PATH, &admin, None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body["items"], json!([]));

    let path = format!("{PATH}/{foreign}");
    for (method, body) in [
        (Method::PATCH, Some(json!({ "class_code": "Y-1" }))),
        (Method::DELETE, None),
    ] {
        let reply = call(&env, method, &path, &admin, body).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    }
    // Kode unik per tenant: kode yang sama di tenant B tidak menghalangi tenant A.
    let own = create(
        &env,
        &admin,
        json!({ "class_code": "x 1", "grade_level": 10 }),
    )
    .await;
    assert_eq!(own.status, StatusCode::CREATED, "{}", own.body);
    let untouched: (String, Option<String>) = sqlx::query_as(
        "SELECT class_code, deleted_at::text FROM classes WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(B)
    .bind(&foreign)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("kelas tenant B");
    assert_eq!(untouched, ("X-1".to_owned(), None));
}
