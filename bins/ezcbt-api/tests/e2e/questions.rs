//! F1-05.2: soal `/api/v1/admin/question-packages/{id}/questions` (PRD QB-03, QB-07, QB-12; Q-126
//! opsi a) dengan PostgreSQL asli: soal berkunci opsi tanpa kunci ditolak `missing_answer_key` dengan
//! nomor soal, opsi kembar ditolak `duplicate_options`, urutan dan nomor soal tetap setelah soal
//! disunting atau soal lain dihapus, ID opsi bertahan, hak ubah mengikuti paket, rujukan media, salin
//! paket beserta soal, dan isolasi tenant. Akses per izin diuji suite `tests/authz`.

use application::ports::questions::QuestionStore as _;
use axum::http::{Method, StatusCode};
use domain::question_bank::{QuestionId, QuestionPackageId};
use infrastructure::postgres::PgQuestions;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::Login;
use crate::question_packages::{
    B, PACKAGES, Users, bing_psat, call, create, fields, id, prepared, request, tenant,
};
use crate::support::{A, Env, NODES, Reply};

/// Paket baru milik `who` dengan mapel BING dan jenis ujian PSAT (dibuat sekali per `users`).
async fn package_of(users: &Users, who: &Login, master: &(String, String)) -> String {
    id(&create(&users.env, who, &master.0, &master.1, "Paket soal").await)
}

fn questions_path(package: &str) -> String {
    format!("{PACKAGES}/{package}/questions")
}

fn choice(kind: &str, options: &[(&str, bool)]) -> Value {
    json!({
        "type": kind,
        "content": "Ibu kota Indonesia adalah …",
        "options": options
            .iter()
            .map(|(content, is_correct)| json!({ "content": content, "is_correct": is_correct }))
            .collect::<Vec<_>>(),
    })
}

fn valid_choice() -> Value {
    choice(
        "multiple_choice",
        &[("Jakarta", true), ("Bandung", false), ("Surabaya", false)],
    )
}

async fn post(env: &Env, who: &Login, package: &str, body: Value) -> Reply {
    call(env, Method::POST, &questions_path(package), who, Some(body)).await
}

async fn created(env: &Env, who: &Login, package: &str, body: Value) -> Value {
    let reply = post(env, who, package, body).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body
}

/// `(id, number)` soal paket menurut daftar.
async fn listed(env: &Env, who: &Login, package: &str) -> Vec<(String, u64)> {
    let reply = call(env, Method::GET, &questions_path(package), who, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| {
            (
                item["id"].as_str().expect("id").to_owned(),
                item["number"].as_u64().expect("number"),
            )
        })
        .collect()
}

fn numbered(reply: &Reply, code: &str) -> Value {
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], code, "{}", reply.body);
    reply.body["details"]["numbers"].clone()
}

#[tokio::test]
async fn soal_tanpa_kunci_dan_opsi_kembar_ditolak_dengan_nomor_soal() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    created(env, &users.guru, &package, valid_choice()).await;
    created(env, &users.guru, &package, valid_choice()).await;

    for kind in ["multiple_choice", "complex_multiple_choice", "true_false"] {
        let reply = post(
            env,
            &users.guru,
            &package,
            choice(kind, &[("Benar", false), ("Salah", false)]),
        )
        .await;
        assert_eq!(numbered(&reply, "missing_answer_key"), json!([3]), "{kind}");
    }
    let reply = post(
        env,
        &users.guru,
        &package,
        choice(
            "multiple_choice",
            &[("Jakarta", true), ("  jakarta ", false)],
        ),
    )
    .await;
    assert_eq!(numbered(&reply, "duplicate_options"), json!([3]));
    let reply = post(
        env,
        &users.guru,
        &package,
        json!({
            "type": "matching",
            "content": "Jodohkan.",
            "pairs": [
                { "left_content": "Jakarta", "right_content": "DKI" },
                { "left_content": "Bandung", "right_content": "dki" },
            ],
        }),
    )
    .await;
    assert_eq!(numbered(&reply, "duplicate_options"), json!([3]));

    // Galat field didahulukan.
    let reply = post(
        env,
        &users.guru,
        &package,
        json!({ "type": "multiple_choice", "content": "", "options": [{ "content": "A" }] }),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "content", "code": "required" },
            { "field": "options", "code": "invalid" },
        ])
    );
    let reply = post(env, &users.guru, &package, json!({ "type": "esai" })).await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "type", "code": "invalid" }])
    );
    assert_eq!(listed(env, &users.guru, &package).await.len(), 2);
}

#[tokio::test]
async fn urutan_dan_nomor_tetap_setelah_disunting_dan_dihapus() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let first = created(env, &users.guru, &package, valid_choice()).await;
    let second = created(
        env,
        &users.guru,
        &package,
        json!({
            "type": "multiple_true_false",
            "content": "Tentukan benar atau salah.",
            "statements": [
                { "content": "Air mendidih pada 100 °C", "is_true": true },
                { "content": "Matahari mengelilingi Bumi", "is_true": false },
            ],
        }),
    )
    .await;
    let third = created(
        env,
        &users.guru,
        &package,
        json!({
            "type": "essay",
            "content": "Jelaskan siklus air.",
            "explanation": "Rubrik: penguapan, kondensasi, presipitasi.",
            "weight": 2.5,
        }),
    )
    .await;
    assert_eq!(second["number"], 2);
    assert_eq!(third["weight"], 2.5);
    let order: Vec<String> = [&first, &second, &third].iter().map(|q| id(q)).collect();
    let before = listed(env, &users.guru, &package).await;
    assert_eq!(
        before,
        vec![
            (order[0].clone(), 1),
            (order[1].clone(), 2),
            (order[2].clone(), 3)
        ]
    );

    // Menyunting soal kedua: nomor dan urutan tetap, ID pernyataan yang dikirim kembali bertahan.
    let kept = second["statements"][1]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let path = format!("{}/{}", questions_path(&package), order[1]);
    let reply = call(
        env,
        Method::PUT,
        &path,
        &users.guru,
        Some(json!({
            "content": "Tentukan benar atau salah pernyataan berikut.",
            "statements": [
                { "id": kept, "content": "Bumi mengelilingi Matahari", "is_true": true },
                { "content": "Bulan memancarkan cahaya sendiri", "is_true": false },
            ],
        })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["number"], 2);
    assert_eq!(reply.body["type"], "multiple_true_false");
    assert_eq!(reply.body["statements"][0]["id"], kept.as_str());
    assert_eq!(
        reply.body["statements"][0]["content"],
        "Bumi mengelilingi Matahari"
    );
    assert_eq!(reply.body["statements"].as_array().map(Vec::len), Some(2));
    assert_eq!(listed(env, &users.guru, &package).await, before);

    // Tipe tidak dapat diubah; kunci hilang saat menyunting menyebut nomor soal itu.
    let reply = call(
        env,
        Method::PUT,
        &path,
        &users.guru,
        Some(json!({ "type": "essay", "content": "Ubah tipe" })),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "type", "code": "invalid" }])
    );
    let first_path = format!("{}/{}", questions_path(&package), order[0]);
    let option = first["options"][0]["id"].as_str().expect("id");
    let reply = call(
        env,
        Method::PUT,
        &first_path,
        &users.guru,
        Some(json!({
            "content": "Ibu kota?",
            "options": [{ "id": option, "content": "Jakarta" }, { "content": "Medan" }],
        })),
    )
    .await;
    assert_eq!(numbered(&reply, "missing_answer_key"), json!([1]));

    // Soal pertama dihapus: soal lain bergeser nomor tetapi urutannya tetap; soal baru di akhir.
    let reply = call(env, Method::DELETE, &first_path, &users.guru, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let reply = call(env, Method::GET, &first_path, &users.guru, None).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.body["details"]["entity"], "question");
    let fourth = created(env, &users.guru, &package, valid_choice()).await;
    assert_eq!(fourth["number"], 3);
    assert_eq!(
        listed(env, &users.guru, &package).await,
        vec![
            (order[1].clone(), 1),
            (order[2].clone(), 2),
            (id(&fourth), 3)
        ]
    );

    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs
          WHERE tenant_id = $1::uuid AND resource_type = 'question'
          ORDER BY created_at, id",
    )
    .bind(A)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("audit");
    assert_eq!(
        actions,
        [
            "question:create",
            "question:create",
            "question:create",
            "question:update",
            "question:delete",
            "question:create",
        ]
    );
}

#[tokio::test]
async fn soal_yang_dibuat_bersamaan_tidak_bentrok_urutan() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let path = questions_path(&package);
    for _round in 0..2 {
        let send = |i: usize| {
            env.send_to(
                i % NODES,
                request(Method::POST, &path, &users.guru, Some(valid_choice())),
            )
        };
        let replies = tokio::join!(send(0), send(1), send(2), send(3));
        for reply in [&replies.0, &replies.1, &replies.2, &replies.3] {
            assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        }
    }
    let numbers: Vec<u64> = listed(env, &users.guru, &package)
        .await
        .into_iter()
        .map(|(_, number)| number)
        .collect();
    assert_eq!(numbers, (1..=8).collect::<Vec<_>>());
}

#[tokio::test]
async fn hak_ubah_soal_mengikuti_paket() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let theirs = package_of(&users, &users.guru_b, &master).await;
    let question = created(env, &users.guru_b, &theirs, valid_choice()).await;
    let path = format!("{}/{}", questions_path(&theirs), id(&question));

    // Tidak dibagikan: paket dan soalnya tidak terlihat.
    for (method, target, body) in [
        (Method::GET, questions_path(&theirs), None),
        (Method::POST, questions_path(&theirs), Some(valid_choice())),
        (Method::GET, path.clone(), None),
        (Method::DELETE, path.clone(), None),
    ] {
        let reply = call(env, method.clone(), &target, &users.guru, body).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method} {target}");
        assert_eq!(reply.body["details"]["entity"], "question_package");
    }

    // Dibagikan (lihat atau salin): soal terlihat, tetapi tidak dapat diubah.
    let reply = call(
        env,
        Method::PUT,
        &format!("{PACKAGES}/{theirs}/shares"),
        &users.guru_b,
        Some(json!({ "shares": [{ "user_id": users.guru.user, "mode": "copy" }] })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(listed(env, &users.guru, &theirs).await.len(), 1);
    let reply = call(env, Method::GET, &path, &users.guru, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["options"][0]["is_correct"], true);
    for (method, target, body) in [
        (Method::POST, questions_path(&theirs), Some(valid_choice())),
        (Method::PUT, path.clone(), Some(valid_choice())),
        (Method::DELETE, path.clone(), None),
    ] {
        let reply = call(env, method.clone(), &target, &users.guru, body).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {target}");
        assert_eq!(reply.body["code"], "forbidden");
    }

    // Admin Sekolah (cabang kurikulum) boleh mengubah soal paket siapa pun (ADR-0009).
    let reply = call(env, Method::PUT, &path, &users.admin, Some(valid_choice())).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = post(env, &users.admin, &theirs, valid_choice()).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
}

/// Media soal tenant A tanpa objek di storage (cukup barisnya untuk pemeriksaan rujukan).
async fn insert_media(env: &Env, category: &str) -> String {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO media_assets (tenant_id, id, category, kind, content_type, ext, size_bytes,
                                   storage_key, created_by)
         SELECT $1::uuid, $2, $3, 'image', 'image/png', 'png', 64,
                'tenants/' || $1 || '/' || $3 || '/' || $2 || '.png', id
           FROM users WHERE tenant_id = $1::uuid ORDER BY created_at, id LIMIT 1",
    )
    .bind(A)
    .bind(id)
    .bind(category)
    .execute(&mut env.superuser().await)
    .await
    .expect("media uji");
    id.to_string()
}

#[tokio::test]
async fn rujukan_media_dan_salin_paket_beserta_soal() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let media = insert_media(env, "media").await;
    let photo = insert_media(env, "photos").await;
    let missing = Uuid::now_v7().to_string();

    let mut body = valid_choice();
    body["content"] = json!(format!("Perhatikan gambar ![peta](media:{media}) berikut."));
    let first = created(env, &users.guru, &package, body).await;
    let url = first["media"][media.as_str()].as_str().expect("url media");
    assert!(
        url.starts_with(&format!("/api/v1/media/{media}?exp=")),
        "{url}"
    );

    // Rujukan ke media yang tidak ada atau foto siswa ditolak pada field-nya.
    let mut body = valid_choice();
    body["explanation"] = json!(format!("![](media:{missing})"));
    body["options"][1]["content"] = json!(format!("![](media:{photo})"));
    let reply = post(env, &users.guru, &package, body).await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "explanation", "code": "invalid" },
            { "field": "options[1].content", "code": "invalid" },
        ])
    );

    let second = created(
        env,
        &users.guru,
        &package,
        json!({
            "type": "matching",
            "content": "Jodohkan provinsi dan ibu kotanya.",
            "pairs": [
                { "left_content": "Jawa Barat", "right_content": "Bandung" },
                { "left_content": "Jawa Timur", "right_content": "Surabaya" },
            ],
        }),
    )
    .await;
    let deleted = created(env, &users.guru, &package, valid_choice()).await;
    let reply = call(
        env,
        Method::DELETE,
        &format!("{}/{}", questions_path(&package), id(&deleted)),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);

    // Salinan memuat soal yang belum dihapus, urutan sama, ID baru.
    let reply = call(
        env,
        Method::POST,
        &format!("{PACKAGES}/{package}/copy"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let copy = id(&reply.body);
    let reply = call(env, Method::GET, &questions_path(&copy), &users.guru, None).await;
    let items = reply.body["items"].as_array().expect("items").clone();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["type"], "multiple_choice");
    assert_eq!(items[0]["content"], first["content"]);
    assert_eq!(items[0]["options"][0]["is_correct"], true);
    assert_ne!(items[0]["id"], first["id"]);
    assert_ne!(items[0]["options"][0]["id"], first["options"][0]["id"]);
    assert!(items[0]["media"][media.as_str()].is_string());
    assert_eq!(items[1]["type"], "matching");
    let contents = |question: &Value| -> Vec<(Value, Value)> {
        question["pairs"]
            .as_array()
            .expect("pairs")
            .iter()
            .map(|pair| (pair["left_content"].clone(), pair["right_content"].clone()))
            .collect()
    };
    assert_eq!(contents(&items[1]), contents(&second));
    assert_ne!(items[1]["pairs"][0]["id"], second["pairs"][0]["id"]);
    assert_eq!(
        items
            .iter()
            .map(|q| q["number"].clone())
            .collect::<Vec<_>>(),
        [json!(1), json!(2)]
    );
}

#[tokio::test]
async fn soal_terisolasi_per_tenant() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let question = created(env, &users.guru, &package, valid_choice()).await;
    let package_id = QuestionPackageId::from_uuid(Uuid::parse_str(&package).expect("uuid"));
    let question_id = QuestionId::from_uuid(Uuid::parse_str(&id(&question)).expect("uuid"));
    let store = PgQuestions::new(env.app_pool().await);
    assert!(
        store
            .find(tenant(A), package_id, question_id)
            .await
            .expect("find")
            .is_some()
    );
    assert_eq!(
        store
            .find(tenant(B), package_id, question_id)
            .await
            .expect("find"),
        None
    );
    assert_eq!(
        store.next_number(tenant(B), package_id).await.expect("n"),
        1
    );
}
