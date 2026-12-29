//! F1-08.1: ujian `/api/v1/admin/exams` (PRD EXM-01..03; Q-128 opsi a) dengan PostgreSQL asli:
//! token 6 digit dan pembuatan ulangnya, bawaan kartu pengaturan, daftar soal yang tersinkron
//! dengan paket, validasi terhadap paket, aturan lihat dari cakupan grant, ABAC-02, paket yang
//! dipakai ujian tidak terhapus, audit tanpa nilai token, dan isolasi tenant. Akses per izin diuji
//! suite `tests/authz`.
//!
//! F1-08.2 (PRD EXM-05..08; Q-129 opsi a): jadwal per sesi urut alami, kelas peserta, filter agama
//! dengan ejaan lain, potong keterlambatan, lihat dari grant bercakupan kelas, kelas dan sesi yang
//! dipakai ujian tidak terhapus, dan SSD pembuat paket ↔ Pengawas saat paket ujian diganti.
//! Prasyarat cakupan penugasan diuji `crates/infrastructure/tests/rbac.rs` karena API penugasan
//! hanya menerima cakupan tenant (Q-096).

use application::ports::audit::AuditEntry;
use application::ports::exams::ExamStore as _;
use application::ports::rbac::{AssignOutcome, AssignmentValidity, NewAssignment, RbacStore as _};
use axum::http::{Method, StatusCode};
use domain::audit::{Actor, AuditAction};
use domain::authz::constraints::AssignmentScope;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::exam::ExamId;
use domain::identity::UserId;
use infrastructure::postgres::{PgExams, PgRbacStore};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::authz::{Login, PASSWORD, login};
use crate::question_packages::{
    B, PACKAGES, Users, bing_psat, call, create, fields, id, prepared, tenant,
};
use crate::support::{A, Env, Reply};

const EXAMS: &str = "/api/v1/admin/exams";
const SLOTS: &str = "/api/v1/admin/session-slots";
const CLASSES: &str = "/api/v1/admin/classes";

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

/// Sesi ujian atau kelas lewat API Admin Sekolah; mengembalikan ID-nya.
async fn master_row(env: &Env, admin: &Login, path: &str, body: Value) -> String {
    let reply = call(env, Method::POST, path, admin, Some(body)).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    id(&reply.body)
}

pub(crate) async fn slot(env: &Env, admin: &Login, name: &str) -> String {
    master_row(env, admin, SLOTS, json!({ "name": name })).await
}

pub(crate) async fn class(env: &Env, admin: &Login, code: &str) -> String {
    master_row(
        env,
        admin,
        CLASSES,
        json!({ "class_code": code, "grade_level": 10 }),
    )
    .await
}

pub(crate) fn window(slot: &str, starts_at: &str, ends_at: &str) -> Value {
    json!({ "session_slot_id": slot, "starts_at": starts_at, "ends_at": ends_at })
}

pub(crate) async fn role(env: &Env, key: &str) -> RoleId {
    let id: Uuid =
        sqlx::query_scalar("SELECT id FROM roles WHERE tenant_id = $1::uuid AND key = $2")
            .bind(A)
            .bind(key)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("peran");
    RoleId::from_uuid(id)
}

/// Menugaskan `role` kepada `user` dengan cakupan non-tenant lewat store (API hanya cakupan tenant).
pub(crate) async fn assign(
    env: &Env,
    user: &str,
    role: RoleId,
    scope: AssignmentScope,
) -> AssignOutcome {
    let assignment = NewAssignment {
        id: RoleAssignmentId::from_uuid(Uuid::now_v7()),
        user_id: UserId::from_uuid(Uuid::parse_str(user).expect("uuid")),
        role_id: role,
        scope,
        validity: AssignmentValidity::new(OffsetDateTime::now_utc(), None).expect("masa berlaku"),
        granted_by: None,
    };
    PgRbacStore::new(env.app_pool().await)
        .assign_role(
            tenant(A),
            &assignment,
            &AuditEntry::new(Actor::System, AuditAction::AccessManage, None),
        )
        .await
        .expect("assign_role")
}

pub(crate) async fn pengawas(env: &Env) -> Login {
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

#[tokio::test]
async fn jadwal_kelas_agama_dan_potong_keterlambatan_disimpan() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 1).await;
    let sesi_10 = slot(env, &users.admin, "Sesi 10").await;
    let sesi_2 = slot(env, &users.admin, "Sesi 2").await;
    let kelas = class(env, &users.admin, "X-1").await;

    let mut body = exam_body(&package, &master);
    body["session_windows"] = json!([
        window(
            &sesi_10,
            "2027-01-12T07:30:00+07:00",
            "2027-01-12T09:00:00+07:00"
        ),
        window(
            &sesi_2,
            "2027-01-11T07:30:00+07:00",
            "2027-01-11T09:00:00+07:00"
        ),
    ]);
    body["class_ids"] = json!([kelas]);
    body["religion_filter"] = json!("  budha ");
    body["late_cut"] = json!(true);
    let created = post_exam(env, &users.guru, body.clone()).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let expected_windows = json!([
        {
            "session_slot_id": sesi_2,
            "session_slot_name": "Sesi 2",
            "starts_at": "2027-01-11T00:30:00Z",
            "ends_at": "2027-01-11T02:00:00Z",
        },
        {
            "session_slot_id": sesi_10,
            "session_slot_name": "Sesi 10",
            "starts_at": "2027-01-12T00:30:00Z",
            "ends_at": "2027-01-12T02:00:00Z",
        },
    ]);
    let exam_id = id(&created.body);
    for shown in [created.body, get(env, &users.guru, &exam_id).await.body] {
        assert_eq!(shown["session_windows"], expected_windows);
        assert_eq!(shown["class_ids"], json!([kelas]));
        assert_eq!(shown["religion_filter"], "Buddha");
        assert_eq!(shown["late_cut"], true);
    }

    // Bawaan: tanpa jadwal, tanpa kelas, semua agama, tanpa potong keterlambatan.
    let path = format!("{EXAMS}/{exam_id}");
    let reply = call(
        env,
        Method::PUT,
        &path,
        &users.guru,
        Some(exam_body(&package, &master)),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["session_windows"], json!([]));
    assert_eq!(reply.body["class_ids"], json!([]));
    assert_eq!(reply.body["religion_filter"], Value::Null);
    assert_eq!(reply.body["late_cut"], false);
}

#[tokio::test]
async fn jadwal_kelas_dan_agama_divalidasi_per_item() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 0).await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let kelas = class(env, &users.admin, "X-1").await;
    let unknown = Uuid::now_v7().to_string();

    let mut body = exam_body(&package, &master);
    body["session_windows"] = json!([
        window(&sesi, "2027-01-11T07:30:00+07:00", "2027-01-11T09:00:00+07:00"),
        window(&sesi, "2027-01-12T07:30:00+07:00", "2027-01-12T09:00:00+07:00"),
        window(&unknown, "2027-01-11T09:00:00+07:00", "2027-01-11T09:00:00+07:00"),
        { "session_slot_id": "bukan", "starts_at": "11-01-2027" },
    ]);
    body["class_ids"] = json!([kelas, kelas, "bukan"]);
    body["religion_filter"] = json!("Kepercayaan");
    let reply = post_exam(env, &users.guru, body).await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "session_windows[1].session_slot_id", "code": "duplicate" },
            { "field": "session_windows[2].ends_at", "code": "invalid" },
            { "field": "session_windows[3].session_slot_id", "code": "invalid" },
            { "field": "session_windows[3].starts_at", "code": "invalid" },
            { "field": "session_windows[3].ends_at", "code": "required" },
            { "field": "class_ids[1]", "code": "duplicate" },
            { "field": "class_ids[2]", "code": "invalid" },
            { "field": "religion_filter", "code": "invalid" },
        ])
    );

    // Sesi dan kelas yang tidak ada (atau terhapus) baru diketahui dari database.
    let mut body = exam_body(&package, &master);
    body["session_windows"] = json!([
        window(
            &sesi,
            "2027-01-11T07:30:00+07:00",
            "2027-01-11T09:00:00+07:00"
        ),
        window(
            &unknown,
            "2027-01-12T07:30:00+07:00",
            "2027-01-12T09:00:00+07:00"
        ),
    ]);
    body["class_ids"] = json!([unknown, kelas]);
    let reply = post_exam(env, &users.guru, body).await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "session_windows[1].session_slot_id", "code": "invalid" },
            { "field": "class_ids[0]", "code": "invalid" },
        ])
    );
}

#[tokio::test]
async fn grant_cakupan_kelas_melihat_ujian_kelas_itu() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 0).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let kelas_lain = class(env, &users.admin, "X-2").await;
    let mut body = exam_body(&package, &master);
    body["class_ids"] = json!([kelas]);
    let mine = id(&post_exam(env, &users.guru, body).await.body);
    let other = exam(env, &users.guru, &package, &master).await;

    let wali = env
        .add_user_as(A, "wali-kelas", PASSWORD, "pengawas", "active")
        .await;
    let scope = AssignmentScope::Class {
        class_id: Uuid::parse_str(&kelas_lain).expect("uuid"),
    };
    let pengawas = role(env, "pengawas").await;
    assert_eq!(
        assign(env, &wali, pengawas, scope).await,
        AssignOutcome::Assigned
    );
    let scope = AssignmentScope::Class {
        class_id: Uuid::parse_str(&kelas).expect("uuid"),
    };
    assert_eq!(
        assign(env, &wali, pengawas, scope).await,
        AssignOutcome::Assigned
    );
    let wali = login(env, &wali, "wali-kelas").await;

    let listed = call(env, Method::GET, EXAMS, &wali, None).await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.body);
    let ids: Vec<&str> = listed.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert_eq!(ids, [mine.as_str()]);
    assert_eq!(get(env, &wali, &mine).await.status, StatusCode::OK);
    assert_eq!(
        get(env, &wali, &id(&other)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn kelas_dan_sesi_yang_dipakai_ujian_tidak_dapat_dihapus() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 0).await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let kelas = class(env, &users.admin, "X-1").await;
    let mut body = exam_body(&package, &master);
    body["session_windows"] = json!([window(
        &sesi,
        "2027-01-11T07:30:00+07:00",
        "2027-01-11T09:00:00+07:00"
    )]);
    body["class_ids"] = json!([kelas]);
    let created = id(&post_exam(env, &users.guru, body).await.body);
    let paths = [format!("{SLOTS}/{sesi}"), format!("{CLASSES}/{kelas}")];

    for path in &paths {
        let reply = call(env, Method::DELETE, path, &users.admin, None).await;
        assert_eq!(
            fields(&reply),
            json!([{ "field": "id", "code": "in_use" }]),
            "{path}"
        );
    }
    let reply = call(
        env,
        Method::DELETE,
        &format!("{EXAMS}/{created}"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    for path in &paths {
        let reply = call(env, Method::DELETE, path, &users.admin, None).await;
        assert_eq!(
            reply.status,
            StatusCode::NO_CONTENT,
            "{path}: {}",
            reply.body
        );
    }
}

#[tokio::test]
async fn ganti_paket_milik_pengawas_ujian_ditolak_saat_ssd_konflik_menyala() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_with(&users, &users.guru, &master, 0).await;
    let package_b = package_with(&users, &users.guru_b, &master, 0).await;
    let created = id(&exam(env, &users.guru, &package, &master).await);
    let pengawas = role(env, "pengawas").await;
    let scope = AssignmentScope::Exam {
        exam_id: Uuid::parse_str(&created).expect("uuid"),
    };
    assert_eq!(
        assign(env, users.guru_b.user.as_str(), pengawas, scope).await,
        AssignOutcome::Assigned
    );
    let path = format!("{EXAMS}/{created}");
    let update = exam_body(&package_b, &master);

    // Bawaan mati: Guru B boleh menjadi Pengawas ujian berpaket miliknya.
    let constraint: String = sqlx::query_scalar(
        "UPDATE sod_constraints SET enabled = true
          WHERE tenant_id = $1::uuid AND is_system AND kind = 'ssd'
            AND NOT EXISTS (SELECT 1 FROM roles r
                             WHERE r.id = ANY (sod_constraints.role_ids) AND r.key = 'siswa')
          RETURNING id::text",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("nyalakan SSD konflik kepentingan");
    let reply = call(env, Method::PUT, &path, &users.admin, Some(update.clone())).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "constraint_violation");
    assert_eq!(
        reply.body["details"]["constraint"],
        "ssd_package_author_proctor"
    );
    assert_eq!(reply.body["details"]["constraint_id"], constraint.as_str());

    // Paket milik guru yang bukan Pengawas ujian ini tetap boleh.
    let reply = call(
        env,
        Method::PUT,
        &path,
        &users.admin,
        Some(exam_body(&package, &master)),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}
