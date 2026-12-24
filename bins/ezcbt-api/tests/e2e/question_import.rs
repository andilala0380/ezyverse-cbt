//! F1-06.1: import soal massal `POST /api/v1/admin/question-packages/{id}/questions/bulk` (PRD
//! QB-08, QB-09, QB-10; Q-136 opsi a) dengan PostgreSQL, Dragonfly, dan Garage asli: semua soal
//! divalidasi saat permintaan (galat per soal `questions[i]`, `missing_answer_key` dengan nomor),
//! `package_locked`, 409 `duplicates` beserta rinciannya bila `duplicate_mode` kosong, lalu 202 dan
//! job `import_questions` yang dijalankan seperti worker: soal disimpan dalam satu transaksi menurut
//! urutan berkas, duplikat dilewati (`skip`) atau tetap disimpan (`all`), dan berkas dihapus.
//! Idempotency-Key. Akses per peran diuji suite `tests/authz`. Semua data sintetis.

use application::question_bank::import::RunQuestionImport;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::tenant::TenantId;
use infrastructure::dragonfly::DragonflyPublisher;
use infrastructure::postgres::{PgQuestions, PgTenantJobs};
use infrastructure::s3::S3Storage;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::Login;
use crate::question_packages::{PACKAGES, Users, bing_psat, call, create, id, prepared_in};
use crate::questions::started_exam;
use crate::support::{Env, HOST_A, Reply, setup_with_storage};

fn bulk_path(package: &str) -> String {
    format!("{PACKAGES}/{package}/questions/bulk")
}

fn bulk_request(who: &Login, package: &str, key: Option<&str>, body: &Value) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(bulk_path(package))
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access))
        .header(CONTENT_TYPE, "application/json");
    if let Some(key) = key {
        request = request.header("Idempotency-Key", key);
    }
    request
        .body(Body::from(serde_json::to_vec(body).expect("json")))
        .expect("request")
}

async fn bulk(env: &Env, who: &Login, package: &str, body: &Value) -> Reply {
    let key = Uuid::new_v4().to_string();
    env.send(bulk_request(who, package, Some(&key), body)).await
}

fn choice(content: &str, options: &[(&str, bool)]) -> Value {
    json!({
        "type": "multiple_choice",
        "content": content,
        "options": options
            .iter()
            .map(|(content, is_correct)| json!({ "content": content, "is_correct": is_correct }))
            .collect::<Vec<_>>(),
    })
}

fn capital() -> Value {
    choice(
        "Ibu kota Indonesia adalah …",
        &[("Jakarta", true), ("Bandung", false)],
    )
}

fn document(mode: Option<&str>, questions: Vec<Value>) -> Value {
    let mut body = json!({ "format": "docx", "questions": questions });
    if let Some(mode) = mode {
        body["duplicate_mode"] = json!(mode);
    }
    body
}

fn job_id(reply: &Reply) -> String {
    assert_eq!(reply.status, StatusCode::ACCEPTED, "{}", reply.body);
    reply.body["job_id"].as_str().expect("job_id").to_owned()
}

fn fields(reply: &Reply) -> Vec<(String, String)> {
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], "validation_failed", "{}", reply.body);
    reply.body["details"]["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .map(|f| {
            (
                f["field"].as_str().expect("field").to_owned(),
                f["code"].as_str().expect("code").to_owned(),
            )
        })
        .collect()
}

/// Menjalankan job seperti `ImportQuestionsJob` di worker, dengan payload dari baris `jobs`.
async fn run_job(env: &Env, job: &str) {
    let (tenant, payload): (Uuid, Value) =
        sqlx::query_as("SELECT tenant_id, payload FROM jobs WHERE id = $1::uuid")
            .bind(job)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("baris jobs");
    let pool = env.app_pool().await;
    RunQuestionImport::new(
        S3Storage::new(&env.s3),
        PgQuestions::new(pool.clone()),
        PgTenantJobs::new(pool),
        DragonflyPublisher::new(env.redis.clone()),
    )
    .run(
        Some(TenantId::from_uuid(tenant)),
        Uuid::parse_str(job).expect("uuid"),
        &payload,
    )
    .await
    .expect("job import soal");
}

async fn job_run(env: &Env, job: &str) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object('status', status, 'kind', kind, 'total', total,
                'created', created, 'failed', failed, 'errors', errors)
           FROM job_runs WHERE id = $1::uuid",
    )
    .bind(job)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("job_runs")
}

/// Konten soal paket menurut nomor soal.
async fn contents(env: &Env, who: &Login, package: &str) -> Vec<String> {
    let path = format!("{PACKAGES}/{package}/questions");
    let reply = call(env, Method::GET, &path, who, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["content"].as_str().expect("content").to_owned())
        .collect()
}

async fn objects(env: &Env) -> Vec<String> {
    crate::media::bucket(env).await.0
}

async fn prepared() -> (Users, (String, String)) {
    let users = prepared_in(setup_with_storage().await).await;
    let master = bing_psat(&users).await;
    (users, master)
}

async fn package(users: &Users, master: &(String, String), name: &str) -> String {
    id(&create(&users.env, &users.guru, &master.0, &master.1, name).await)
}

#[tokio::test]
async fn import_disimpan_menurut_mode_duplikat() {
    let (users, master) = prepared().await;
    let env = &users.env;
    let guru = &users.guru;
    let package = package(&users, &master, "Paket impor").await;

    // Paket kosong: soal kedua sama persis dengan soal pertama di berkas yang sama.
    let reply = bulk(
        env,
        guru,
        &package,
        &document(None, vec![capital(), capital()]),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "duplicates");
    assert_eq!(
        reply.body["details"]["duplicates"],
        json!([{
            "number": 2, "match": "exact", "existing_question_id": null,
            "existing_number": null, "file_number": 1,
        }])
    );
    assert!(objects(env).await.is_empty(), "409 tidak menyimpan berkas");

    let planet = choice(
        "Planet terbesar adalah …",
        &[("Jupiter", true), ("Mars", false)],
    );
    let job = job_id(
        &bulk(
            env,
            guru,
            &package,
            &document(None, vec![capital(), planet]),
        )
        .await,
    );
    assert_eq!(objects(env).await.len(), 1, "berkas disimpan untuk worker");
    run_job(env, &job).await;
    let run = job_run(env, &job).await;
    assert_eq!(run["status"], "succeeded", "{run}");
    assert_eq!(run["kind"], "import_questions");
    assert_eq!(
        (run["total"].clone(), run["created"].clone()),
        (json!(2), json!(2))
    );
    assert_eq!(
        contents(env, guru, &package).await,
        ["Ibu kota Indonesia adalah …", "Planet terbesar adalah …"]
    );
    assert!(objects(env).await.is_empty(), "berkas dihapus setelah job");

    // Soal pertama sama persis dengan soal 1 paket; soal kedua hanya beda tanda baca (mirip).
    let existing: String = sqlx::query_scalar(
        "SELECT id::text FROM questions WHERE package_id = $1::uuid ORDER BY sort_order LIMIT 1",
    )
    .bind(&package)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("soal 1");
    let similar = choice(
        "Ibu kota Indonesia adalah?",
        &[("Jakarta", true), ("Medan", false)],
    );
    let fresh = choice(
        "Benua terluas adalah …",
        &[("Asia", true), ("Eropa", false)],
    );
    let incoming = vec![capital(), similar.clone(), fresh.clone()];
    let reply = bulk(env, guru, &package, &document(Some(""), incoming.clone())).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(
        reply.body["details"]["duplicates"],
        json!([
            {
                "number": 1, "match": "exact", "existing_question_id": existing,
                "existing_number": 1, "file_number": null,
            },
            {
                "number": 2, "match": "similar", "existing_question_id": existing,
                "existing_number": 1, "file_number": null,
            },
        ])
    );

    let job = job_id(
        &bulk(
            env,
            guru,
            &package,
            &document(Some("skip"), incoming.clone()),
        )
        .await,
    );
    run_job(env, &job).await;
    let run = job_run(env, &job).await;
    assert_eq!(run["status"], "succeeded", "{run}");
    assert_eq!(
        (run["created"].clone(), run["failed"].clone()),
        (json!(1), json!(2))
    );
    assert_eq!(
        run["errors"],
        json!([
            { "row": 1, "field": "questions", "code": "duplicates", "constraint": "exact" },
            { "row": 2, "field": "questions", "code": "duplicates", "constraint": "similar" },
        ])
    );
    assert_eq!(contents(env, guru, &package).await.len(), 3);

    let job = job_id(&bulk(env, guru, &package, &document(Some("all"), vec![similar])).await);
    run_job(env, &job).await;
    assert_eq!(job_run(env, &job).await["created"], 1);
    let saved = contents(env, guru, &package).await;
    assert_eq!(saved.len(), 4);
    assert_eq!(
        saved[3], "Ibu kota Indonesia adalah?",
        "disimpan di akhir paket"
    );

    // Guru lain tanpa hak ubah paket: paket tidak terlihat.
    let reply = bulk(env, &users.guru_b, &package, &document(None, vec![fresh])).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
}

#[tokio::test]
async fn validasi_per_soal_paket_terkunci_dan_kunci_idempoten() {
    let (users, master) = prepared().await;
    let env = &users.env;
    let guru = &users.guru;
    let package = package(&users, &master, "Paket validasi").await;

    assert_eq!(
        fields(&bulk(env, guru, &package, &json!({ "duplicate_mode": "lain" })).await),
        [
            ("format".to_owned(), "required".to_owned()),
            ("duplicate_mode".to_owned(), "invalid".to_owned()),
            ("questions".to_owned(), "required".to_owned()),
        ]
    );
    let blank = json!({ "type": "multiple_choice", "options": [
        { "content": "Ya", "is_correct": true }, { "content": "Tidak" },
    ]});
    assert_eq!(
        fields(&bulk(env, guru, &package, &document(None, vec![capital(), blank])).await),
        [("questions[1].content".to_owned(), "required".to_owned())]
    );
    let keyless = choice("Tanpa kunci …", &[("A", false), ("B", false)]);
    let reply = bulk(
        env,
        guru,
        &package,
        &document(None, vec![capital(), keyless]),
    )
    .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], "missing_answer_key");
    assert_eq!(reply.body["details"]["numbers"], json!([2]));

    // Idempotency-Key wajib dan berupa UUID; kunci sama dengan isi sama → job sama.
    let body = document(None, vec![capital()]);
    assert_eq!(
        fields(&env.send(bulk_request(guru, &package, None, &body)).await),
        [("Idempotency-Key".to_owned(), "required".to_owned())]
    );
    assert_eq!(
        fields(
            &env.send(bulk_request(guru, &package, Some("bukan-uuid"), &body))
                .await
        ),
        [("Idempotency-Key".to_owned(), "invalid".to_owned())]
    );
    let key = Uuid::new_v4().to_string();
    let first = job_id(
        &env.send(bulk_request(guru, &package, Some(&key), &body))
            .await,
    );
    let again = job_id(
        &env.send(bulk_request(guru, &package, Some(&key), &body))
            .await,
    );
    assert_eq!(first, again, "kunci dan isi sama → job sama");
    let other = document(Some("all"), vec![capital()]);
    let reply = env
        .send(bulk_request(guru, &package, Some(&key), &other))
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "idempotency_conflict");

    // Setelah ada peserta mulai: body tidak sah tetap 422 lebih dulu, lalu 409 package_locked.
    started_exam(env, &package, &master, &users.siswa_id).await;
    assert_eq!(
        fields(&bulk(env, guru, &package, &json!({ "format": "docx" })).await),
        [("questions".to_owned(), "required".to_owned())]
    );
    let reply = bulk(env, guru, &package, &body).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "package_locked");

    // Job yang dibuat sebelum paket terkunci gagal saat dijalankan, tanpa menyimpan soal.
    run_job(env, &first).await;
    let run = job_run(env, &first).await;
    assert_eq!(run["status"], "failed", "{run}");
    assert_eq!(
        run["errors"],
        json!([{ "row": 0, "field": "package_id", "code": "package_locked" }])
    );
    assert!(contents(env, guru, &package).await.is_empty());
}
