//! F1-01.3: mata pelajaran `/api/v1/admin/subjects` dan jenis ujian `/api/v1/admin/exam-types`
//! (PRD MST-09, Q-112) dengan PostgreSQL asli: kode dikapitalkan sebelum disimpan dan diperiksa
//! keunikannya (juga saat pembuatan bersamaan), soft delete, dan isolasi tenant. Setiap tes
//! dijalankan untuk kedua entitas. Akses per peran diuji suite `tests/authz`.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use serde_json::{Value, json};

use crate::authz::{Login, login, seed};
use crate::support::{A, Env, HOST_A, NODES, Reply, setup};

const B: &str = "0193a000-0000-7000-8000-00000000b001";

/// Path API dan tabelnya.
const ENTITIES: [(&str, &str); 2] = [
    ("/api/v1/admin/subjects", "subjects"),
    ("/api/v1/admin/exam-types", "exam_types"),
];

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

async fn create(env: &Env, who: &Login, path: &str, code: &str, name: &str) -> Reply {
    call(
        env,
        Method::POST,
        path,
        who,
        Some(json!({ "code": code, "name": name })),
    )
    .await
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
    json!([{ "field": "code", "code": "taken" }])
}

/// Kode yang belum dihapus di `table` tenant `tenant`, langsung dari database. `table` hanya
/// berasal dari [`ENTITIES`].
async fn stored_codes(env: &Env, table: &str, tenant: &str) -> Vec<String> {
    let sql = format!(
        "SELECT code FROM {table} WHERE tenant_id = $1::uuid AND deleted_at IS NULL ORDER BY code"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(tenant)
        .fetch_all(&mut env.superuser().await)
        .await
        .expect("kode")
}

#[tokio::test]
async fn kode_dikapitalkan_unik_dan_daftar_urut_kode() {
    let (env, admin) = prepared().await;
    for (path, table) in ENTITIES {
        let first = create(&env, &admin, path, " bing ", "  Bahasa Inggris ").await;
        assert_eq!(first.status, StatusCode::CREATED, "{path}: {}", first.body);
        assert_eq!(first.body["code"], "BING");
        assert_eq!(first.body["name"], "Bahasa Inggris");

        for code in ["BING", "bing", " Bing"] {
            let again = create(&env, &admin, path, code, "Lain").await;
            assert_eq!(fields(&again), taken(), "{path}: {code}");
        }
        for code in ["mtk", "ipa7"] {
            let reply = create(&env, &admin, path, code, "Nama sama boleh").await;
            assert_eq!(reply.status, StatusCode::CREATED, "{path}: {}", reply.body);
        }
        let list = call(&env, Method::GET, path, &admin, None).await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.body);
        let codes: Vec<&str> = list.body["items"]
            .as_array()
            .expect("items")
            .iter()
            .filter_map(|item| item["code"].as_str())
            .collect();
        assert_eq!(codes, ["BING", "IPA7", "MTK"], "{path}: urut kode");
        assert_eq!(stored_codes(&env, table, A).await, ["BING", "IPA7", "MTK"]);
    }
}

#[tokio::test]
async fn validasi_field() {
    let (env, admin) = prepared().await;
    for (path, _) in ENTITIES {
        let empty = call(&env, Method::POST, path, &admin, Some(json!({}))).await;
        assert_eq!(
            fields(&empty),
            json!([
                { "field": "code", "code": "required" },
                { "field": "name", "code": "required" },
            ]),
            "{path}"
        );
        // `-` adalah pemisah kode paket soal (QB-01), sehingga ditolak.
        for code in ["B-ING", "B ING", "ABCDEFGHIJK", "BAHASAé"] {
            let bad = create(&env, &admin, path, code, &"n".repeat(101)).await;
            assert_eq!(
                fields(&bad),
                json!([
                    { "field": "code", "code": "invalid" },
                    { "field": "name", "code": "invalid" },
                ]),
                "{path}: {code}"
            );
        }
    }
}

#[tokio::test]
async fn pembuatan_bersamaan_dengan_kode_sama_hanya_berhasil_sekali() {
    let (env, admin) = prepared().await;
    for (path, table) in ENTITIES {
        for _round in 0..3 {
            let codes = [" psat ", "PSAT", "psat"];
            let send = |i: usize| {
                env.send_to(
                    i % NODES,
                    request(
                        Method::POST,
                        path,
                        &admin,
                        Some(json!({ "code": codes[i], "name": "Penilaian" })),
                    ),
                )
            };
            let (a, b, c) = tokio::join!(send(0), send(1), send(2));
            let created = [&a, &b, &c]
                .into_iter()
                .filter(|reply| reply.status == StatusCode::CREATED)
                .count();
            assert_eq!(created, 1, "{path}: {} {} {}", a.body, b.body, c.body);
            for reply in [&a, &b, &c] {
                if reply.status != StatusCode::CREATED {
                    assert_eq!(fields(reply), taken());
                }
            }
            assert_eq!(stored_codes(&env, table, A).await, ["PSAT"]);
            let sql = format!("UPDATE {table} SET deleted_at = now() WHERE tenant_id = $1::uuid");
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(A)
                .execute(&mut env.superuser().await)
                .await
                .expect("bersihkan");
        }
    }
}

#[tokio::test]
async fn ubah_dan_hapus_lunak() {
    let (env, admin) = prepared().await;
    for (path, table) in ENTITIES {
        let first = create(&env, &admin, path, "BING", "Bahasa Inggris").await;
        let second = create(&env, &admin, path, "MTK", "Matematika").await;
        let first_path = format!("{path}/{}", id_of(&first));
        let second_path = format!("{path}/{}", id_of(&second));

        let clash = call(
            &env,
            Method::PATCH,
            &second_path,
            &admin,
            Some(json!({ "code": "bing" })),
        )
        .await;
        assert_eq!(fields(&clash), taken(), "{path}");
        let blank = call(
            &env,
            Method::PATCH,
            &second_path,
            &admin,
            Some(json!({ "code": " ", "name": "" })),
        )
        .await;
        assert_eq!(
            fields(&blank),
            json!([
                { "field": "code", "code": "required" },
                { "field": "name", "code": "required" },
            ])
        );

        // Hanya field yang dikirim yang berubah.
        let renamed = call(
            &env,
            Method::PATCH,
            &second_path,
            &admin,
            Some(json!({ "name": " Matematika Wajib " })),
        )
        .await;
        assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
        assert_eq!(renamed.body["code"], "MTK");
        assert_eq!(renamed.body["name"], "Matematika Wajib");
        let recoded = call(
            &env,
            Method::PATCH,
            &second_path,
            &admin,
            Some(json!({ "code": "mtkw" })),
        )
        .await;
        assert_eq!(recoded.status, StatusCode::OK, "{}", recoded.body);
        assert_eq!(recoded.body["code"], "MTKW");
        assert_eq!(recoded.body["name"], "Matematika Wajib");

        let deleted = call(&env, Method::DELETE, &first_path, &admin, None).await;
        assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
        let sql = format!(
            "SELECT deleted_at::text FROM {table} WHERE tenant_id = $1::uuid AND id = $2::uuid"
        );
        let deleted_at: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(A)
            .bind(id_of(&first))
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("baris tetap ada");
        assert!(deleted_at.is_some(), "{path}: soft delete (BE §10.5)");

        let list = call(&env, Method::GET, path, &admin, None).await;
        assert_eq!(list.body["items"].as_array().map(Vec::len), Some(1));
        for (method, body) in [
            (Method::DELETE, None),
            (Method::PATCH, Some(json!({ "name": "Lagi" }))),
        ] {
            let gone = call(&env, method.clone(), &first_path, &admin, body.clone()).await;
            assert_eq!(gone.status, StatusCode::NOT_FOUND, "{}", gone.body);
            assert_eq!(gone.body["code"], "not_found");
            let garbage = call(&env, method, &format!("{path}/bukan-uuid"), &admin, body).await;
            assert_eq!(garbage.status, StatusCode::NOT_FOUND, "{}", garbage.body);
        }
        // Kode yang dihapus boleh dipakai lagi.
        let reused = create(&env, &admin, path, "bing", "Bahasa Inggris").await;
        assert_eq!(reused.status, StatusCode::CREATED, "{}", reused.body);
        assert_eq!(stored_codes(&env, table, A).await, ["BING", "MTKW"]);
    }
}

#[tokio::test]
async fn data_tenant_lain_tidak_terlihat_dan_tidak_dapat_diubah() {
    let (env, admin) = prepared().await;
    for (path, table) in ENTITIES {
        let sql = format!(
            "INSERT INTO {table} (tenant_id, id, code, name)
             VALUES ($1::uuid, gen_random_uuid(), 'BING', 'Bahasa Inggris')
             RETURNING id::text"
        );
        let foreign: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(B)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("data tenant B");

        let list = call(&env, Method::GET, path, &admin, None).await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.body);
        assert_eq!(list.body["items"], json!([]), "{path}");

        let item = format!("{path}/{foreign}");
        for (method, body) in [
            (Method::PATCH, Some(json!({ "name": "Diubah" }))),
            (Method::DELETE, None),
        ] {
            let reply = call(&env, method, &item, &admin, body).await;
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
        }
        // Kode unik per tenant: kode yang sama di tenant B tidak menghalangi tenant A.
        let own = create(&env, &admin, path, "bing", "Bahasa Inggris").await;
        assert_eq!(own.status, StatusCode::CREATED, "{}", own.body);
        assert_eq!(stored_codes(&env, table, B).await, ["BING"]);
        let sql = format!(
            "SELECT name FROM {table} WHERE tenant_id = $1::uuid AND id = $2::uuid AND deleted_at IS NULL"
        );
        let name: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(B)
            .bind(&foreign)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("data tenant B utuh");
        assert_eq!(name, "Bahasa Inggris");
    }
}
