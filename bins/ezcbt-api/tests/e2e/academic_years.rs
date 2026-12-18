//! F1-01.1: tahun ajaran `/api/v1/admin/academic-years` (PRD MST-07, Q-110) dengan PostgreSQL
//! asli: tahun pertama otomatis aktif, aktivasi menonaktifkan yang lain, tepat satu tahun aktif
//! meski ada aktivasi atau pembuatan bersamaan, soft delete, dan isolasi tenant. Akses per peran
//! diuji suite `tests/authz`.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use serde_json::{Value, json};

use crate::authz::{Login, login, seed};
use crate::support::{A, Env, HOST_A, NODES, Reply, setup};

const B: &str = "0193a000-0000-7000-8000-00000000b001";
const PATH: &str = "/api/v1/admin/academic-years";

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

async fn create(env: &Env, who: &Login, name: &str) -> Reply {
    call(
        env,
        Method::POST,
        PATH,
        who,
        Some(json!({ "name": name, "start_date": "2026-07-13", "end_date": "2027-06-30" })),
    )
    .await
}

fn id_of(reply: &Reply) -> String {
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

/// Nama tahun ajaran aktif tenant `tenant` yang belum dihapus, langsung dari database.
async fn active_names(env: &Env, tenant: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT name FROM academic_years
          WHERE tenant_id = $1::uuid AND is_active AND deleted_at IS NULL ORDER BY name",
    )
    .bind(tenant)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("tahun aktif")
}

#[tokio::test]
async fn tahun_pertama_aktif_dan_aktivasi_menonaktifkan_yang_lain() {
    let (env, admin) = prepared().await;

    let first = create(&env, &admin, "2025/2026").await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    assert_eq!(
        first.body["is_active"], true,
        "tahun pertama otomatis aktif"
    );
    assert_eq!(first.body["start_date"], "2026-07-13");
    assert_eq!(first.body["end_date"], "2027-06-30");
    let second = create(&env, &admin, "2026/2027").await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.body);
    assert_eq!(second.body["is_active"], false);

    let list = call(&env, Method::GET, PATH, &admin, None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let names: Vec<&str> = list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["name"].as_str())
        .collect();
    assert_eq!(names, ["2026/2027", "2025/2026"], "terbaru dulu");

    let second_path = format!("{PATH}/{}", id_of(&second));
    let activated = call(
        &env,
        Method::PATCH,
        &second_path,
        &admin,
        Some(json!({ "is_active": true })),
    )
    .await;
    assert_eq!(activated.status, StatusCode::OK, "{}", activated.body);
    assert_eq!(activated.body["is_active"], true);
    assert_eq!(active_names(&env, A).await, ["2026/2027"]);

    // Mengaktifkan tahun yang sudah aktif tidak mengubah apa pun.
    let again = call(
        &env,
        Method::PATCH,
        &second_path,
        &admin,
        Some(json!({ "is_active": true })),
    )
    .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(active_names(&env, A).await, ["2026/2027"]);

    // Menonaktifkan tanpa mengaktifkan tahun lain ditolak (Q-110).
    let deactivate = call(
        &env,
        Method::PATCH,
        &second_path,
        &admin,
        Some(json!({ "is_active": false })),
    )
    .await;
    assert_eq!(
        fields(&deactivate),
        json!([{ "field": "is_active", "code": "invalid" }])
    );
    assert_eq!(active_names(&env, A).await, ["2026/2027"]);
}

#[tokio::test]
async fn aktivasi_bersamaan_menyisakan_tepat_satu_tahun_aktif() {
    let (env, admin) = prepared().await;
    let mut paths = Vec::new();
    for first in 2020..2026 {
        let reply = create(&env, &admin, &format!("{first}/{}", first + 1)).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        paths.push(format!("{PATH}/{}", id_of(&reply)));
    }

    for _round in 0..5 {
        let send = |i: usize| {
            env.send_to(
                i % NODES,
                request(
                    Method::PATCH,
                    &paths[i],
                    &admin,
                    Some(json!({ "is_active": true })),
                ),
            )
        };
        let (a, b, c, d, e, f) = tokio::join!(send(0), send(1), send(2), send(3), send(4), send(5));
        for reply in [a, b, c, d, e, f] {
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        }
        assert_eq!(
            active_names(&env, A).await.len(),
            1,
            "tepat satu tahun aktif"
        );
    }
}

#[tokio::test]
async fn pembuatan_pertama_bersamaan_hanya_satu_yang_aktif() {
    let (env, admin) = prepared().await;
    let send = |i: usize, name: &str| {
        env.send_to(
            i % NODES,
            request(
                Method::POST,
                PATH,
                &admin,
                Some(json!({ "name": name, "start_date": "2026-07-13", "end_date": "2027-06-30" })),
            ),
        )
    };
    let (a, b, c) = tokio::join!(
        send(0, "2024/2025"),
        send(1, "2025/2026"),
        send(2, "2026/2027")
    );
    let active = [a, b, c]
        .iter()
        .inspect(|reply| assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body))
        .filter(|reply| reply.body["is_active"] == true)
        .count();
    assert_eq!(active, 1);
    assert_eq!(active_names(&env, A).await.len(), 1);
}

#[tokio::test]
async fn validasi_nama_unik_dan_tanggal() {
    let (env, admin) = prepared().await;

    let empty = call(&env, Method::POST, PATH, &admin, Some(json!({}))).await;
    assert_eq!(
        fields(&empty),
        json!([
            { "field": "name", "code": "required" },
            { "field": "start_date", "code": "required" },
            { "field": "end_date", "code": "required" },
        ])
    );
    let bad = call(
        &env,
        Method::POST,
        PATH,
        &admin,
        Some(json!({ "name": "2026/2028", "start_date": "2027-06-30", "end_date": "2026-07-13" })),
    )
    .await;
    assert_eq!(
        fields(&bad),
        json!([
            { "field": "name", "code": "invalid" },
            { "field": "end_date", "code": "invalid" },
        ])
    );

    let year = create(&env, &admin, "2026/2027").await;
    assert_eq!(year.status, StatusCode::CREATED, "{}", year.body);
    let other = create(&env, &admin, "2025/2026").await;
    assert_eq!(other.status, StatusCode::CREATED, "{}", other.body);
    assert_eq!(
        fields(&create(&env, &admin, "2026/2027").await),
        json!([{ "field": "name", "code": "taken" }])
    );
    let other_path = format!("{PATH}/{}", id_of(&other));
    let rename = call(
        &env,
        Method::PATCH,
        &other_path,
        &admin,
        Some(json!({ "name": "2026/2027" })),
    )
    .await;
    assert_eq!(
        fields(&rename),
        json!([{ "field": "name", "code": "taken" }])
    );

    // Hanya satu tanggal dikirim: digabung dengan nilai tersimpan, lalu diperiksa.
    let inverted = call(
        &env,
        Method::PATCH,
        &other_path,
        &admin,
        Some(json!({ "start_date": "2027-07-01" })),
    )
    .await;
    assert_eq!(
        fields(&inverted),
        json!([{ "field": "end_date", "code": "invalid" }])
    );
    let moved = call(
        &env,
        Method::PATCH,
        &other_path,
        &admin,
        Some(json!({ "start_date": "2025-07-14", "end_date": "2026-06-30", "name": "2025/2026" })),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
    assert_eq!(moved.body["start_date"], "2025-07-14");
    assert_eq!(moved.body["end_date"], "2026-06-30");
}

#[tokio::test]
async fn hapus_lunak_dan_tahun_aktif_tidak_dapat_dihapus() {
    let (env, admin) = prepared().await;
    let active = create(&env, &admin, "2026/2027").await;
    let old = create(&env, &admin, "2025/2026").await;
    let active_path = format!("{PATH}/{}", id_of(&active));
    let old_path = format!("{PATH}/{}", id_of(&old));

    let refused = call(&env, Method::DELETE, &active_path, &admin, None).await;
    assert_eq!(
        fields(&refused),
        json!([{ "field": "is_active", "code": "invalid" }])
    );

    let deleted = call(&env, Method::DELETE, &old_path, &admin, None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    let deleted_at: Option<String> = sqlx::query_scalar(
        "SELECT deleted_at::text FROM academic_years WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(A)
    .bind(id_of(&old))
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("baris tetap ada");
    assert!(deleted_at.is_some(), "soft delete (BE §10.5)");

    let list = call(&env, Method::GET, PATH, &admin, None).await;
    assert_eq!(list.body["items"].as_array().map(Vec::len), Some(1));
    for (method, body) in [
        (Method::DELETE, None),
        (Method::PATCH, Some(json!({ "is_active": true }))),
    ] {
        let gone = call(&env, method, &old_path, &admin, body).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND, "{}", gone.body);
        assert_eq!(gone.body["code"], "not_found");
    }
    // Nama tahun yang dihapus boleh dipakai lagi.
    let reused = create(&env, &admin, "2025/2026").await;
    assert_eq!(reused.status, StatusCode::CREATED, "{}", reused.body);
    assert_eq!(reused.body["is_active"], false);
}

#[tokio::test]
async fn tahun_ajaran_tenant_lain_tidak_terlihat_dan_tidak_dapat_diubah() {
    let (env, admin) = prepared().await;
    let foreign: String = sqlx::query_scalar(
        "INSERT INTO academic_years (tenant_id, id, name, start_date, end_date, is_active)
         VALUES ($1::uuid, gen_random_uuid(), '2026/2027', '2026-07-13', '2027-06-30', true)
         RETURNING id::text",
    )
    .bind(B)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("tahun tenant B");

    let list = call(&env, Method::GET, PATH, &admin, None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body["items"], json!([]));

    let path = format!("{PATH}/{foreign}");
    for (method, body) in [
        (Method::PATCH, Some(json!({ "name": "2030/2031" }))),
        (Method::DELETE, None),
    ] {
        let reply = call(&env, method, &path, &admin, body).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    }
    // Tahun pertama tenant A tetap otomatis aktif: tahun aktif tenant B tidak dihitung.
    let own = create(&env, &admin, "2026/2027").await;
    assert_eq!(own.status, StatusCode::CREATED, "{}", own.body);
    assert_eq!(own.body["is_active"], true);
    assert_eq!(active_names(&env, B).await, ["2026/2027"]);
    let untouched: (String, Option<String>) = sqlx::query_as(
        "SELECT name, deleted_at::text FROM academic_years WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(B)
    .bind(&foreign)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("tahun tenant B");
    assert_eq!(untouched, ("2026/2027".to_owned(), None));
}
