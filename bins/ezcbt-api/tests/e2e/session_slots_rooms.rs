//! F1-01.4: sesi ujian `/api/v1/admin/session-slots` dan ruang ujian `/api/v1/admin/rooms`
//! (PRD MST-06, Q-113) dengan PostgreSQL asli: daftar urut alami, nama unik tanpa membedakan
//! huruf besar/kecil (juga saat pembuatan bersamaan), kapasitas opsional yang dapat dikosongkan,
//! soft delete, dan isolasi tenant. Setiap tes dijalankan untuk kedua entitas. Akses per peran
//! diuji suite `tests/authz`.

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use serde_json::{Value, json};

use crate::authz::{Login, login, seed};
use crate::support::{A, Env, HOST_A, NODES, Reply, setup};

const B: &str = "0193a000-0000-7000-8000-00000000b001";

/// Path API, tabel, dan awalan nama contoh.
const ENTITIES: [(&str, &str, &str); 2] = [
    ("/api/v1/admin/session-slots", "exam_session_slots", "Sesi"),
    ("/api/v1/admin/rooms", "rooms", "Ruang"),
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

async fn create(env: &Env, who: &Login, path: &str, body: Value) -> Reply {
    call(env, Method::POST, path, who, Some(body)).await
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
    json!([{ "field": "name", "code": "taken" }])
}

fn names(list: &Reply) -> Vec<String> {
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .collect()
}

/// Nama yang belum dihapus di `table` tenant `tenant`, langsung dari database. `table` hanya
/// berasal dari [`ENTITIES`].
async fn stored_names(env: &Env, table: &str, tenant: &str) -> Vec<String> {
    let sql = format!(
        "SELECT name FROM {table} WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          ORDER BY name COLLATE \"C\""
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(tenant)
        .fetch_all(&mut env.superuser().await)
        .await
        .expect("nama")
}

#[tokio::test]
async fn daftar_urut_alami_dan_nama_unik_tanpa_beda_huruf() {
    let (env, admin) = prepared().await;
    for (path, _, prefix) in ENTITIES {
        for n in [10, 2, 1, 11, 3] {
            let reply = create(
                &env,
                &admin,
                path,
                json!({ "name": format!("{prefix} {n}") }),
            )
            .await;
            assert_eq!(reply.status, StatusCode::CREATED, "{path}: {}", reply.body);
        }
        let lab = create(
            &env,
            &admin,
            path,
            json!({ "name": "  Lab B ", "capacity": 36 }),
        )
        .await;
        assert_eq!(lab.status, StatusCode::CREATED, "{}", lab.body);
        assert_eq!(lab.body["name"], "Lab B");
        assert_eq!(lab.body["capacity"], 36);

        let list = call(&env, Method::GET, path, &admin, None).await;
        let expected: Vec<String> = std::iter::once("Lab B".to_owned())
            .chain([1, 2, 3, 10, 11].map(|n| format!("{prefix} {n}")))
            .collect();
        assert_eq!(names(&list), expected, "{path}: urut alami");
        assert_eq!(list.body["items"][1]["capacity"], Value::Null);

        for name in [
            format!("{prefix} 1"),
            format!("{} 1", prefix.to_uppercase()),
            "lab b".to_owned(),
        ] {
            let again = create(&env, &admin, path, json!({ "name": name })).await;
            assert_eq!(fields(&again), taken(), "{path}: {name}");
        }
    }
}

#[tokio::test]
async fn validasi_field() {
    let (env, admin) = prepared().await;
    for (path, _, _) in ENTITIES {
        let empty = call(&env, Method::POST, path, &admin, Some(json!({}))).await;
        assert_eq!(
            fields(&empty),
            json!([{ "field": "name", "code": "required" }]),
            "{path}"
        );
        for capacity in [0, -1, 10_000] {
            let bad = create(
                &env,
                &admin,
                path,
                json!({ "name": "n".repeat(65), "capacity": capacity }),
            )
            .await;
            assert_eq!(
                fields(&bad),
                json!([
                    { "field": "name", "code": "invalid" },
                    { "field": "capacity", "code": "invalid" },
                ]),
                "{path}: {capacity}"
            );
        }
        let edge = create(
            &env,
            &admin,
            path,
            json!({ "name": "é".repeat(64), "capacity": 9999 }),
        )
        .await;
        assert_eq!(edge.status, StatusCode::CREATED, "{path}: {}", edge.body);
        let null = create(
            &env,
            &admin,
            path,
            json!({ "name": "Tanpa", "capacity": null }),
        )
        .await;
        assert_eq!(null.status, StatusCode::CREATED, "{}", null.body);
        assert_eq!(null.body["capacity"], Value::Null);
    }
}

#[tokio::test]
async fn pembuatan_bersamaan_dengan_nama_sama_hanya_berhasil_sekali() {
    let (env, admin) = prepared().await;
    for (path, table, _) in ENTITIES {
        for _round in 0..3 {
            let names = [" Sesi Pagi ", "SESI PAGI", "sesi pagi"];
            let send = |i: usize| {
                env.send_to(
                    i % NODES,
                    request(
                        Method::POST,
                        path,
                        &admin,
                        Some(json!({ "name": names[i] })),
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
            assert_eq!(stored_names(&env, table, A).await.len(), 1);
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
async fn ubah_kapasitas_dikosongkan_dan_hapus_lunak() {
    let (env, admin) = prepared().await;
    for (path, table, prefix) in ENTITIES {
        let first = create(
            &env,
            &admin,
            path,
            json!({ "name": format!("{prefix} 1"), "capacity": 30 }),
        )
        .await;
        let second = create(&env, &admin, path, json!({ "name": format!("{prefix} 2") })).await;
        let first_path = format!("{path}/{}", id_of(&first));
        let second_path = format!("{path}/{}", id_of(&second));

        let clash = call(
            &env,
            Method::PATCH,
            &second_path,
            &admin,
            Some(json!({ "name": format!("{} 1", prefix.to_lowercase()) })),
        )
        .await;
        assert_eq!(fields(&clash), taken(), "{path}");
        let blank = call(
            &env,
            Method::PATCH,
            &second_path,
            &admin,
            Some(json!({ "name": " ", "capacity": 0 })),
        )
        .await;
        assert_eq!(
            fields(&blank),
            json!([
                { "field": "name", "code": "required" },
                { "field": "capacity", "code": "invalid" },
            ])
        );

        // Hanya field yang dikirim yang berubah; `null` mengosongkan kapasitas.
        let resized = call(
            &env,
            Method::PATCH,
            &first_path,
            &admin,
            Some(json!({ "capacity": 40 })),
        )
        .await;
        assert_eq!(resized.status, StatusCode::OK, "{}", resized.body);
        assert_eq!(resized.body["name"], format!("{prefix} 1"));
        assert_eq!(resized.body["capacity"], 40);
        let renamed = call(
            &env,
            Method::PATCH,
            &first_path,
            &admin,
            Some(json!({ "name": format!(" {prefix} Satu ") })),
        )
        .await;
        assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
        assert_eq!(renamed.body["name"], format!("{prefix} Satu"));
        assert_eq!(renamed.body["capacity"], 40);
        let cleared = call(
            &env,
            Method::PATCH,
            &first_path,
            &admin,
            Some(json!({ "capacity": null })),
        )
        .await;
        assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
        assert_eq!(cleared.body["capacity"], Value::Null);
        assert_eq!(cleared.body["name"], format!("{prefix} Satu"));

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
        assert_eq!(names(&list), [format!("{prefix} 2")]);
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
        // Nama yang dihapus boleh dipakai lagi.
        let reused = create(
            &env,
            &admin,
            path,
            json!({ "name": format!("{prefix} satu") }),
        )
        .await;
        assert_eq!(reused.status, StatusCode::CREATED, "{}", reused.body);
        assert_eq!(
            stored_names(&env, table, A).await,
            [format!("{prefix} 2"), format!("{prefix} satu")]
        );
    }
}

#[tokio::test]
async fn data_tenant_lain_tidak_terlihat_dan_tidak_dapat_diubah() {
    let (env, admin) = prepared().await;
    for (path, table, prefix) in ENTITIES {
        let sql = format!(
            "INSERT INTO {table} (tenant_id, id, name, capacity)
             VALUES ($1::uuid, gen_random_uuid(), $2, 20)
             RETURNING id::text"
        );
        let foreign: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(B)
            .bind(format!("{prefix} 1"))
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
        // Nama unik per tenant: nama yang sama di tenant B tidak menghalangi tenant A.
        let own = create(&env, &admin, path, json!({ "name": format!("{prefix} 1") })).await;
        assert_eq!(own.status, StatusCode::CREATED, "{}", own.body);
        assert_eq!(stored_names(&env, table, B).await, [format!("{prefix} 1")]);
        let sql = format!(
            "SELECT capacity FROM {table} WHERE tenant_id = $1::uuid AND id = $2::uuid AND deleted_at IS NULL"
        );
        let capacity: Option<i32> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(B)
            .bind(&foreign)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("data tenant B utuh");
        assert_eq!(capacity, Some(20));
    }
}
