//! F1-08.1: ujian `/api/v1/admin/exams` (PRD EXM-01..03; Q-128 opsi a) dengan PostgreSQL asli:
//! token 6 digit dan pembuatan ulangnya, bawaan kartu pengaturan, daftar soal yang tersinkron
//! dengan paket, validasi terhadap paket, aturan lihat dari cakupan grant, ABAC-02, paket yang
//! dipakai ujian tidak terhapus, audit tanpa nilai token, dan isolasi tenant. Akses per izin diuji
//! suite `tests/authz`.

use application::ports::exams::ExamStore as _;
use axum::http::{Method, StatusCode};
use domain::exam::ExamId;
use infrastructure::postgres::PgExams;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, login};
use crate::question_packages::{
    B, PACKAGES, Users, bing_psat, call, create, fields, id, prepared, tenant,
};
use crate::support::{A, Env, Reply};

const EXAMS: &str = "/api/v1/admin/exams";

fn exam_body(package: &str, master: &(String, String)) -> Value {
    json!({
        "title": " PSAT Bahasa Inggris ",
        "subject_id": master.0,
        "exam_type_id": master.1,
        "package_id": package,
        "duration_minutes": 90,
        "kkm": 75,
    })
}

async fn post_exam(env: &Env, who: &Login, body: Value) -> Reply {
    call(env, Method::POST, EXAMS, who, Some(body)).await
}

async fn exam(env: &Env, who: &Login, package: &str, master: &(String, String)) -> Value {
    let reply = post_exam(env, who, exam_body(package, master)).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body
}

/// Paket milik `who` berisi `essays` soal uraian.
async fn package_with(
    users: &Users,
    who: &Login,
    master: &(String, String),
    essays: usize,
) -> String {
    let package = id(&create(&users.env, who, &master.0, &master.1, "Paket ujian").await);
    for _ in 0..essays {
        add_essay(&users.env, who, &package).await;
    }
    package
}

async fn add_essay(env: &Env, who: &Login, package: &str) -> String {
    let reply = call(
        env,
        Method::POST,
        &format!("{PACKAGES}/{package}/questions"),
        who,
        Some(json!({ "type": "essay", "content": "Jelaskan." })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    id(&reply.body)
}

async fn get(env: &Env, who: &Login, exam: &str) -> Reply {
    call(env, Method::GET, &format!("{EXAMS}/{exam}"), who, None).await
}

fn is_token(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|t| t.len() == 6 && t.bytes().all(|b| b.is_ascii_digit()))
}

async fn pengawas(env: &Env) -> Login {
    let id: String = sqlx::query_scalar(
        "SELECT id::text FROM users WHERE tenant_id = $1::uuid AND username = 'authz-pengawas'",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("pengawas");
    login(env, &id, "authz-pengawas").await
}

#[tokio::test]
async fn ujian_dibuat_dengan_token_dan_daftar_soal_paket() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 2).await;

    let created = exam(env, &users.guru, &package, &master).await;
    assert_eq!(created["title"], "PSAT Bahasa Inggris");
    assert_eq!(created["duration_minutes"], 90);
    assert_eq!(created["kkm"], 75);
    for setting in [
        "shuffle_questions",
        "shuffle_options",
        "show_score",
        "hide_token",
    ] {
        assert_eq!(created[setting], false, "{setting}");
    }
    assert!(is_token(&created["token"]), "{}", created["token"]);
    assert_eq!(created["question_count"], 2);
    assert_eq!(created["created_by"], users.guru.user.as_str());
    let exam_id = id(&created);

    // Daftar soal ujian mengikuti soal yang ditambah atau dihapus dari paket.
    let added = add_essay(env, &users.guru, &package).await;
    assert_eq!(
        get(env, &users.guru, &exam_id).await.body["question_count"],
        3
    );
    let reply = call(
        env,
        Method::DELETE,
        &format!("{PACKAGES}/{package}/questions/{added}"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(
        get(env, &users.guru, &exam_id).await.body["question_count"],
        2
    );

    // Menyunting tanpa `regenerate_token` mempertahankan token; dengan itu token diganti.
    let path = format!("{EXAMS}/{exam_id}");
    let mut body = exam_body(&package, &master);
    body["hide_token"] = json!(true);
    body["shuffle_questions"] = json!(true);
    let reply = call(env, Method::PUT, &path, &users.guru, Some(body.clone())).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["token"], created["token"]);
    assert_eq!(reply.body["hide_token"], true);
    assert_eq!(reply.body["shuffle_questions"], true);
    body["regenerate_token"] = json!(true);
    let reply = call(env, Method::PUT, &path, &users.guru, Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert!(is_token(&reply.body["token"]));
    assert_ne!(reply.body["token"], created["token"]);
    let token = reply.body["token"].as_str().expect("token").to_owned();

    // Mengganti paket mengisi ulang daftar soal dari paket baru.
    let other = package_with(&users, &users.guru, &master, 1).await;
    let reply = call(
        env,
        Method::PUT,
        &path,
        &users.guru,
        Some(exam_body(&other, &master)),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["question_count"], 1);
    assert_eq!(reply.body["token"], token.as_str());

    let reply = call(
        env,
        Method::GET,
        &format!("{EXAMS}?limit=1"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["items"][0]["id"], exam_id.as_str());
    assert_eq!(reply.body["next_cursor"], Value::Null);

    // Audit tanpa nilai token.
    let rows: Vec<(String, Value)> = sqlx::query_as(
        "SELECT action, details FROM audit_logs
          WHERE tenant_id = $1::uuid AND resource_type = 'exam'
          ORDER BY created_at, id",
    )
    .bind(A)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("audit");
    let actions: Vec<&str> = rows.iter().map(|(action, _)| action.as_str()).collect();
    assert_eq!(
        actions,
        ["exam:create", "exam:update", "exam:update", "exam:update"]
    );
    assert_eq!(rows[2].1["token_regenerated"], true);
    for (_, details) in &rows {
        let text = details.to_string();
        assert!(!text.contains(&token), "{text}");
        assert!(
            !text.contains(created["token"].as_str().expect("token")),
            "{text}"
        );
    }
}

#[tokio::test]
async fn isian_ujian_divalidasi_terhadap_paket() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 0).await;

    let reply = post_exam(env, &users.guru, json!({})).await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "title", "code": "required" },
            { "field": "duration_minutes", "code": "required" },
            { "field": "kkm", "code": "required" },
            { "field": "subject_id", "code": "required" },
            { "field": "exam_type_id", "code": "required" },
            { "field": "package_id", "code": "required" },
        ])
    );
    let mut body = exam_body(&package, &master);
    body["duration_minutes"] = json!(1441);
    body["kkm"] = json!(-1);
    let reply = post_exam(env, &users.guru, body).await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "duration_minutes", "code": "invalid" },
            { "field": "kkm", "code": "invalid" },
        ])
    );

    // Mapel dan jenis ujian harus sama dengan paket.
    let reply = call(
        env,
        Method::POST,
        "/api/v1/admin/subjects",
        &users.admin,
        Some(json!({ "code": "MTK", "name": "Matematika" })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let mut body = exam_body(&package, &master);
    body["subject_id"] = reply.body["id"].clone();
    body["exam_type_id"] = json!(master.0);
    let reply = post_exam(env, &users.guru, body).await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "subject_id", "code": "invalid" },
            { "field": "exam_type_id", "code": "invalid" },
        ])
    );

    // Paket guru lain yang tidak dibagikan, dan paket yang sudah dihapus, tidak sah.
    let theirs = package_with(&users, &users.guru_b, &master, 0).await;
    let reply = post_exam(env, &users.guru, exam_body(&theirs, &master)).await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "package_id", "code": "invalid" }])
    );
    let reply = call(
        env,
        Method::DELETE,
        &format!("{PACKAGES}/{package}"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let reply = post_exam(env, &users.guru, exam_body(&package, &master)).await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "package_id", "code": "invalid" }])
    );
}

#[tokio::test]
async fn hak_ubah_ujian_milik_guru_dan_lihat_menurut_cakupan() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru_b, &master, 1).await;
    let theirs = exam(env, &users.guru_b, &package, &master).await;
    let path = format!("{EXAMS}/{}", id(&theirs));
    let update = exam_body(&package, &master);

    // Guru lain melihat ujian (grant bercakupan tenant), tetapi tidak dapat mengubahnya (ABAC-02).
    let reply = get(env, &users.guru, &id(&theirs)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["token"], theirs["token"]);
    for reply in [
        call(env, Method::PUT, &path, &users.guru, Some(update.clone())).await,
        call(env, Method::DELETE, &path, &users.guru, None).await,
    ] {
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
        assert_eq!(reply.body["code"], "forbidden");
    }

    // Pengawas melihat ujian tetapi tidak dapat membuat ujian.
    let pengawas = pengawas(env).await;
    let reply = call(env, Method::GET, EXAMS, &pengawas, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["items"][0]["id"], theirs["id"]);
    let reply = post_exam(env, &pengawas, exam_body(&package, &master)).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);

    // Admin Sekolah (cabang kurikulum) boleh mengubah ujian siapa pun (ADR-0009).
    let reply = call(env, Method::PUT, &path, &users.admin, Some(update)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = call(env, Method::DELETE, &path, &users.guru_b, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let reply = get(env, &users.guru_b, &id(&theirs)).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.body["details"]["entity"], "exam");
}

#[tokio::test]
async fn paket_yang_dipakai_ujian_tidak_dapat_dihapus() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 1).await;
    let created = exam(env, &users.guru, &package, &master).await;
    let package_path = format!("{PACKAGES}/{package}");

    let reply = call(env, Method::DELETE, &package_path, &users.guru, None).await;
    assert_eq!(fields(&reply), json!([{ "field": "id", "code": "in_use" }]));
    let reply = call(
        env,
        Method::DELETE,
        &format!("{EXAMS}/{}", id(&created)),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let reply = call(env, Method::DELETE, &package_path, &users.guru, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

#[tokio::test]
async fn ujian_terisolasi_per_tenant() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 0).await;
    let created = exam(env, &users.guru, &package, &master).await;
    let exam_id = ExamId::from_uuid(Uuid::parse_str(&id(&created)).expect("uuid"));
    let store = PgExams::new(env.app_pool().await);
    assert!(
        store
            .find(tenant(A), exam_id)
            .await
            .expect("find")
            .is_some()
    );
    assert_eq!(store.find(tenant(B), exam_id).await.expect("find"), None);
}
