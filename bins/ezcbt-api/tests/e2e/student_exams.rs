//! F1-11.1: daftar dan mulai ujian siswa `/api/v1/student/exams` (PRD STU-01, 04, EXM-03, 04;
//! Q-131 opsi a) dengan PostgreSQL dan Dragonfly asli: token hanya di daftar dan hanya bila
//! *Tampil Token* menyala, ujian di luar jendela tidak dapat dimulai, 5 token salah memblokir
//! percobaan peserta itu dengan `Retry-After`, mulai lalu melanjutkan, urutan soal dibuat sekali,
//! bukan peserta 404, dan peserta yang selesai tidak dapat memulai lagi. Siapa peserta diuji rinci
//! di `crates/infrastructure/tests/student_exams.rs`; akses per izin di suite `tests/authz`.

use application::ports::rbac::RbacStore as _;
use axum::http::header::RETRY_AFTER;
use axum::http::{Method, StatusCode};
use domain::audit::Actor;
use domain::authz::catalog::SYSTEM_ROLES;
use infrastructure::postgres::PgRbacStore;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::authz::{Login, PASSWORD, login};
use crate::exams::{class, slot, window};
use crate::question_packages::{PACKAGES, Users, bing_psat, call, create, id, prepared, tenant};
use crate::support::{A, Env, Reply};

const STUDENT_EXAMS: &str = "/api/v1/student/exams";

fn at(offset: time::Duration) -> String {
    (OffsetDateTime::now_utc() + offset)
        .format(&Rfc3339)
        .expect("rfc3339")
}

/// Siswa aktif di kelas dan sesi itu, ditulis langsung agar dapat masuk dengan kata sandi uji.
async fn student(env: &Env, username: &str, class: &str, slot: &str) -> Login {
    let user = env
        .add_user_as(A, username, PASSWORD, "siswa", "active")
        .await;
    sqlx::query(
        "INSERT INTO students (tenant_id, id, user_id, name, religion, class_id, session_slot_id,
                               card_password_enc)
         VALUES ($1::uuid, gen_random_uuid(), $2::uuid, 'Siswa Sintetis', 'Islam', $3::uuid,
                 $4::uuid, decode(repeat('00', 32), 'hex'))",
    )
    .bind(A)
    .bind(&user)
    .bind(class)
    .bind(slot)
    .execute(&mut env.superuser().await)
    .await
    .expect("siswa");
    // Seed idempoten: menugaskan peran Siswa kepada akun yang baru ditambahkan (Q-057).
    PgRbacStore::new(env.app_pool().await)
        .seed_system_roles(tenant(A), SYSTEM_ROLES, Actor::System)
        .await
        .expect("peran sistem");
    login(env, &user, username).await
}

/// Ujian milik guru berisi dua soal uraian, untuk kelas dan sesi itu.
async fn exam(
    users: &Users,
    master: &(String, String),
    title: &str,
    window_at: (String, String),
    class: &str,
    slot: &str,
    hide_token: bool,
) -> Value {
    let env = &users.env;
    let package = id(&create(env, &users.guru, &master.0, &master.1, title).await);
    for _ in 0..2 {
        let reply = call(
            env,
            Method::POST,
            &format!("{PACKAGES}/{package}/questions"),
            &users.guru,
            Some(json!({ "type": "essay", "content": "Jelaskan." })),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    }
    let reply = call(
        env,
        Method::POST,
        "/api/v1/admin/exams",
        &users.guru,
        Some(json!({
            "title": title,
            "subject_id": master.0,
            "exam_type_id": master.1,
            "package_id": package,
            "duration_minutes": 90,
            "kkm": 75,
            "hide_token": hide_token,
            "session_windows": [window(slot, &window_at.0, &window_at.1)],
            "class_ids": [class],
        })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body
}

async fn start(env: &Env, who: &Login, exam: &str, token: &str) -> Reply {
    call(
        env,
        Method::POST,
        &format!("{STUDENT_EXAMS}/{exam}/start"),
        who,
        Some(json!({ "token": token })),
    )
    .await
}

fn assert_code(reply: &Reply, status: StatusCode, code: &str) {
    assert_eq!(reply.status, status, "{}", reply.body);
    assert_eq!(reply.body["code"], code, "{}", reply.body);
}

#[tokio::test]
async fn daftar_token_jendela_batas_token_mulai_dan_melanjutkan() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let other_class = class(env, &users.admin, "X-2").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let open = exam(
        &users,
        &master,
        "PSAT dibuka",
        (at(-time::Duration::hours(1)), at(time::Duration::hours(1))),
        &kelas,
        &sesi,
        false,
    )
    .await;
    let later = exam(
        &users,
        &master,
        "PSAT besok",
        (
            at(time::Duration::days(1)),
            at(time::Duration::days(1) + time::Duration::hours(2)),
        ),
        &kelas,
        &sesi,
        true,
    )
    .await;
    let (open_id, later_id) = (id(&open), id(&later));
    let token = open["token"].as_str().expect("token").to_owned();

    // Daftar: urut awal jendela, token hanya bila Tampil Token menyala (EXM-03).
    let siswa = student(env, "siswa-mulai", &kelas, &sesi).await;
    let reply = call(env, Method::GET, STUDENT_EXAMS, &siswa, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let items = reply.body["items"].as_array().expect("items");
    assert_eq!(
        items.iter().map(|i| i["id"].clone()).collect::<Vec<_>>(),
        vec![json!(open_id), json!(later_id)]
    );
    assert_eq!(items[0]["token"], json!(token));
    assert_eq!(items[1]["token"], Value::Null);
    assert_eq!(items[0]["status"], "terjadwal");
    assert_eq!(items[0]["question_count"], 2);
    assert_eq!(items[0]["session_slot_name"], "Sesi 1");
    assert_eq!(items[0]["subject_name"], "BING");
    assert!(reply.body["server_now"].is_string());

    // Di luar jendela: tidak dapat dimulai, dan percobaan tidak dihitung.
    let reply = start(
        env,
        &siswa,
        &later_id,
        later["token"].as_str().expect("token"),
    )
    .await;
    assert_code(&reply, StatusCode::CONFLICT, "exam_not_open");

    // Mulai dengan token berspasi tepi, lalu melanjutkan setelah memuat ulang.
    let reply = start(env, &siswa, &open_id, &format!(" {token} ")).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["status"], "berlangsung");
    let participant = reply.body["participant_id"]
        .as_str()
        .expect("peserta")
        .to_owned();
    let started_at = reply.body["started_at"].clone();
    assert!(reply.body["server_now"].is_string());
    let again = start(env, &siswa, &open_id, &token).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body["participant_id"], json!(participant));
    assert_eq!(again.body["started_at"], started_at);
    let reply = call(env, Method::GET, STUDENT_EXAMS, &siswa, None).await;
    assert_eq!(reply.body["items"][0]["status"], "berlangsung");
    let orders: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM participant_question_orders
          WHERE tenant_id = $1::uuid AND participant_id = $2::uuid",
    )
    .bind(A)
    .bind(&participant)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("urutan");
    assert_eq!(orders, 2, "urutan soal dibuat sekali");

    // Peserta yang sudah selesai tidak dapat memulai lagi.
    sqlx::query(
        "UPDATE exam_participants SET status = 'selesai', finished_at = now()
          WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(A)
    .bind(&participant)
    .execute(&mut env.superuser().await)
    .await
    .expect("selesai");
    let reply = start(env, &siswa, &open_id, &token).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");

    // 5 token salah memblokir percobaan peserta itu, termasuk dengan token benar (EXM-04).
    let salah = student(env, "siswa-salah", &kelas, &sesi).await;
    for _ in 0..5 {
        let reply = start(env, &salah, &open_id, "bukan-token").await;
        assert_code(&reply, StatusCode::UNPROCESSABLE_ENTITY, "token_invalid");
    }
    let reply = start(env, &salah, &open_id, &token).await;
    assert_code(&reply, StatusCode::TOO_MANY_REQUESTS, "token_rate_limited");
    let retry: u32 = reply
        .headers
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .expect("Retry-After");
    assert!((890..=900).contains(&retry), "{retry}");
    // Peserta lain tidak ikut terblokir.
    let lain = student(env, "siswa-lain", &kelas, &sesi).await;
    let reply = start(env, &lain, &open_id, &token).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    // Bukan peserta: kelas lain, atau ujian tidak ada.
    let luar = student(env, "siswa-luar", &other_class, &sesi).await;
    let reply = call(env, Method::GET, STUDENT_EXAMS, &luar, None).await;
    assert_eq!(reply.body["items"], json!([]));
    assert_code(
        &start(env, &luar, &open_id, &token).await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    assert_code(
        &start(env, &siswa, &Uuid::now_v7().to_string(), &token).await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
}
