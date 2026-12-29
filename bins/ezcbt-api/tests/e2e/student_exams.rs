//! F1-11.1 dan F1-11.2: ujian siswa `/api/v1/student/exams` (PRD STU-01, 04, EXM-03, 04, 9,
//! SEC-001; Q-131 dan Q-132 opsi a) dengan PostgreSQL dan Dragonfly asli. Paper dan state: paper
//! hanya untuk peserta yang sedang mengerjakan, tanpa kunci jawaban di JSON (tes kontrak SEC-001),
//! sisi kanan menjodohkan hanya isi dan indeks, URL media berlaku sampai tenggat + 60 menit, tenggat
//! mengikuti potong keterlambatan, dan `server_now` di setiap respons. Daftar dan mulai: token
//! hanya di daftar dan hanya bila *Tampil Token* menyala, ujian di luar jendela tidak dapat dimulai, 5 token salah memblokir
//! percobaan peserta itu dengan `Retry-After`, mulai lalu melanjutkan, urutan soal dibuat sekali,
//! bukan peserta 404, dan peserta yang selesai tidak dapat memulai lagi. Siapa peserta diuji rinci
//! di `crates/infrastructure/tests/student_exams.rs`; akses per izin di suite `tests/authz`.
//!
//! F1-14.1 (Q-134 opsi a): pelanggaran ke-5 memblokir peserta, kiriman ulang `client_event_id`
//! tidak menambah strike, laporan hanya dari peserta yang sedang mengerjakan, body divalidasi dan
//! dibatasi 4 KB, dan laporan ke-61 dalam 60 detik ditolak `quota_exceeded`. Hitungan strike,
//! batas 100 indikasi, dan buka blokir diuji rinci di `crates/infrastructure/tests/anticheat.rs`.
//!
//! F1-12.2 (Q-146 opsi a): submit menilai keenam tipe soal, `Idempotency-Key` wajib dan kiriman
//! ulang mengembalikan hasil pertama, serta nilai hanya terlihat bila *Tampil Nilai* aktif.
//!
//! F1-13.2 (Q-149 opsi a): paper memuat nama siswa dan URL fotonya, `null` tanpa foto.
//!
//! F1-13.3 (Q-151 opsi a): perangkat yang sesinya digantikan masih dapat menyimpan jawaban, dan hanya
//! itu.

use application::ports::rbac::RbacStore as _;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, HOST, RETRY_AFTER};
use axum::http::{Method, Request, StatusCode};
use domain::audit::Actor;
use domain::authz::catalog::SYSTEM_ROLES;
use infrastructure::postgres::PgRbacStore;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::authz::{Login, PASSWORD, login};
use crate::exams::{class, slot, window};
use crate::passages::insert_media;
use crate::question_packages::{PACKAGES, Users, bing_psat, call, create, id, prepared, tenant};
use crate::support::{A, Env, HOST_A, Reply, media_url};

pub(crate) const STUDENT_EXAMS: &str = "/api/v1/student/exams";

pub(crate) fn at(offset: time::Duration) -> String {
    (OffsetDateTime::now_utc() + offset)
        .format(&Rfc3339)
        .expect("rfc3339")
}

/// Siswa aktif di kelas dan sesi itu, ditulis langsung agar dapat masuk dengan kata sandi uji.
pub(crate) async fn student(env: &Env, username: &str, class: &str, slot: &str) -> Login {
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

/// Dua soal uraian.
pub(crate) fn essays() -> Vec<Value> {
    vec![json!({ "type": "essay", "content": "Jelaskan." }); 2]
}

/// Ujian milik guru berisi `questions` (body `POST …/questions`), untuk kelas dan sesi itu.
pub(crate) async fn exam(
    users: &Users,
    master: &(String, String),
    title: &str,
    window_at: (String, String),
    (class, slot): (&str, &str),
    hide_token: bool,
    questions: &[Value],
) -> Value {
    let env = &users.env;
    let package = id(&create(env, &users.guru, &master.0, &master.1, title).await);
    for question in questions {
        let reply = call(
            env,
            Method::POST,
            &format!("{PACKAGES}/{package}/questions"),
            &users.guru,
            Some(question.clone()),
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

pub(crate) async fn start(env: &Env, who: &Login, exam: &str, token: &str) -> Reply {
    call(
        env,
        Method::POST,
        &format!("{STUDENT_EXAMS}/{exam}/start"),
        who,
        Some(json!({ "token": token })),
    )
    .await
}

pub(crate) fn assert_code(reply: &Reply, status: StatusCode, code: &str) {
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
        (&kelas, &sesi),
        false,
        &essays(),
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
        (&kelas, &sesi),
        true,
        &essays(),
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

fn parse_time(value: &Value) -> OffsetDateTime {
    OffsetDateTime::parse(value.as_str().expect("waktu"), &Rfc3339).expect("rfc3339")
}

/// Semua kunci objek di `value`, rekursif.
pub(crate) fn keys(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                out.push(key.clone());
                keys(inner, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| keys(item, out)),
        _ => {}
    }
}

/// Satu soal per tipe, beserta kunci jawaban dan pembahasan yang tidak boleh sampai ke siswa.
pub(crate) fn every_kind() -> Vec<Value> {
    let choice = |kind: &str| {
        json!({
            "type": kind,
            "content": format!("Soal {kind}"),
            "explanation": "Pembahasan rahasia",
            "options": [
                { "content": "Satu", "is_correct": true },
                { "content": "Dua", "is_correct": false },
                { "content": "Tiga", "is_correct": kind == "complex_multiple_choice" },
            ],
        })
    };
    vec![
        choice("multiple_choice"),
        choice("complex_multiple_choice"),
        json!({
            "type": "true_false",
            "content": "Soal true_false",
            "options": [
                { "content": "Benar", "is_correct": true },
                { "content": "Salah", "is_correct": false },
            ],
        }),
        json!({
            "type": "multiple_true_false",
            "content": "Soal multiple_true_false",
            "statements": [
                { "content": "Pernyataan satu", "is_true": true },
                { "content": "Pernyataan dua", "is_true": false },
            ],
        }),
        json!({
            "type": "matching",
            "content": "Soal matching",
            "pairs": [
                { "left_content": "Jakarta", "right_content": "DKI" },
                { "left_content": "Bandung", "right_content": "Jawa Barat" },
                { "left_content": "Surabaya", "right_content": "Jawa Timur" },
            ],
        }),
        json!({ "type": "essay", "content": "Soal essay", "explanation": "Rubrik rahasia" }),
    ]
}

#[tokio::test]
async fn paper_dan_state_tanpa_kunci_jawaban() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    // Jendela dibuka 30 menit lalu, durasi 90 menit: dengan potong keterlambatan, tenggat = awal
    // jendela + 90 menit (BE §13.2), bukan mulai + 90 menit.
    let opens = at(-time::Duration::minutes(30));
    let created = exam(
        &users,
        &master,
        "PSAT semua tipe",
        (opens.clone(), at(time::Duration::hours(2))),
        (&kelas, &sesi),
        false,
        &every_kind(),
    )
    .await;
    let exam_id = id(&created);
    let token = created["token"].as_str().expect("token").to_owned();
    sqlx::query("UPDATE exams SET late_cut = true WHERE tenant_id = $1::uuid AND id = $2::uuid")
        .bind(A)
        .bind(&exam_id)
        .execute(&mut env.superuser().await)
        .await
        .expect("potong keterlambatan");
    let siswa = student(env, "siswa-paper", &kelas, &sesi).await;
    let paper_path = format!("{STUDENT_EXAMS}/{exam_id}/paper");
    let state_path = format!("{STUDENT_EXAMS}/{exam_id}/state");

    // Sebelum mulai: state tanpa peserta dan tenggat; paper ditolak.
    let reply = call(env, Method::GET, &state_path, &siswa, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["status"], "terjadwal");
    for key in ["participant_id", "started_at", "deadline"] {
        assert_eq!(reply.body[key], Value::Null, "{key}");
    }
    assert!(reply.body["server_now"].is_string());
    let reply = call(env, Method::GET, &paper_path, &siswa, None).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "terjadwal");

    let started = start(env, &siswa, &exam_id, &token).await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    let started_at = parse_time(&started.body["started_at"]);
    let reply = call(env, Method::GET, &state_path, &siswa, None).await;
    assert_eq!(reply.body["status"], "berlangsung");
    assert_eq!(reply.body["participant_id"], started.body["participant_id"]);
    let deadline = parse_time(&reply.body["deadline"]);
    let expected = parse_time(&json!(opens)) + time::Duration::minutes(90);
    assert!(
        (deadline - expected).abs() < time::Duration::seconds(1),
        "{deadline} vs {expected}"
    );
    assert!(
        deadline < started_at + time::Duration::minutes(90),
        "terpotong"
    );

    // Media di isi soal: URL berlaku sampai tenggat + 60 menit (BE §14).
    let media = Uuid::now_v7();
    sqlx::query(
        "UPDATE questions SET content = content || ' ![gambar](media:' || $2 || ')'
          WHERE tenant_id = $1::uuid AND type = 'multiple_choice'
            AND package_id = (SELECT package_id FROM exams WHERE id = $3::uuid)",
    )
    .bind(A)
    .bind(media.to_string())
    .bind(&exam_id)
    .execute(&mut env.superuser().await)
    .await
    .expect("media");

    let reply = call(env, Method::GET, &paper_path, &siswa, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let paper = &reply.body;
    assert_eq!(paper["participant_id"], started.body["participant_id"]);
    assert_eq!(paper["exam_id"], json!(exam_id));
    assert_eq!(parse_time(&paper["deadline"]), deadline);
    assert!(paper["server_now"].is_string());
    let questions = paper["questions"].as_array().expect("soal");
    assert_eq!(
        questions
            .iter()
            .map(|q| q["number"].clone())
            .collect::<Vec<_>>(),
        (1..=6).map(|n| json!(n)).collect::<Vec<_>>()
    );

    // Tes kontrak SEC-001: tidak ada kunci jawaban, pembahasan, bobot, atau pasangan di JSON.
    let mut found = Vec::new();
    keys(paper, &mut found);
    for forbidden in [
        "is_correct",
        "is_true",
        "explanation",
        "weight",
        "pairs",
        "left_content",
        "right_content",
        "package_id",
    ] {
        assert!(!found.iter().any(|k| k == forbidden), "{forbidden} bocor");
    }
    let text = paper.to_string();
    assert!(!text.contains("rahasia"), "pembahasan bocor");

    for question in questions {
        match question["type"].as_str().expect("tipe") {
            "matching" => {
                let matching = &question["matching"];
                let left = matching["left"].as_array().expect("kiri");
                assert_eq!(
                    left.iter()
                        .map(|l| l["content"].clone())
                        .collect::<Vec<_>>(),
                    vec![json!("Jakarta"), json!("Bandung"), json!("Surabaya")]
                );
                let right = matching["right"].as_array().expect("kanan");
                assert_eq!(
                    right.iter().map(|r| r["index"].clone()).collect::<Vec<_>>(),
                    vec![json!(0), json!(1), json!(2)]
                );
                for item in right {
                    let mut item_keys: Vec<&String> =
                        item.as_object().expect("objek").keys().collect();
                    item_keys.sort();
                    assert_eq!(item_keys, vec!["content", "index"], "kanan tanpa ID");
                }
                let mut contents: Vec<_> = right
                    .iter()
                    .map(|r| r["content"].as_str().expect("isi").to_owned())
                    .collect();
                contents.sort();
                assert_eq!(contents, vec!["DKI", "Jawa Barat", "Jawa Timur"]);
            }
            "multiple_true_false" => {
                assert_eq!(
                    question["statements"].as_array().expect("pernyataan").len(),
                    2
                );
                assert_eq!(question["matching"], Value::Null);
            }
            "essay" => {
                assert!(question["options"].as_array().expect("opsi").is_empty());
            }
            _ => {
                assert!(!question["options"].as_array().expect("opsi").is_empty());
                assert_eq!(question["matching"], Value::Null);
            }
        }
    }
    let url = paper["media"][media.to_string()]
        .as_str()
        .expect("URL media");
    let exp: i64 = url
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("exp="))
        .and_then(|exp| exp.parse().ok())
        .expect("exp");
    assert_eq!(
        exp,
        (deadline + time::Duration::minutes(60)).unix_timestamp()
    );

    // Nama dan foto siswa (Q-149): tanpa foto `null`, dengan foto URL berlaku seperti media paper.
    assert_eq!(
        paper["student"],
        json!({"name": "Siswa Sintetis", "photo_url": null})
    );
    let photo = insert_media(env, "photos", "image").await;
    sqlx::query(
        "UPDATE students SET photo_asset_id = $2::uuid
          WHERE tenant_id = $1::uuid
            AND user_id = (SELECT id FROM users
                            WHERE tenant_id = $1::uuid AND username = 'siswa-paper')",
    )
    .bind(A)
    .bind(&photo)
    .execute(&mut env.superuser().await)
    .await
    .expect("foto siswa");
    let reply = call(env, Method::GET, &paper_path, &siswa, None).await;
    assert_eq!(
        reply.body["student"]["photo_url"],
        json!(media_url(A, &photo, deadline + time::Duration::minutes(60)))
    );

    // Selesai: paper ditolak, state tetap terbaca.
    sqlx::query(
        "UPDATE exam_participants SET status = 'selesai', finished_at = now()
          WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(A)
    .bind(started.body["participant_id"].as_str().expect("peserta"))
    .execute(&mut env.superuser().await)
    .await
    .expect("selesai");
    let reply = call(env, Method::GET, &paper_path, &siswa, None).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "selesai");
    let reply = call(env, Method::GET, &state_path, &siswa, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["status"], "selesai");

    // Bukan peserta.
    let other_class = class(env, &users.admin, "X-2").await;
    let luar = student(env, "siswa-luar-paper", &other_class, &sesi).await;
    for path in [&paper_path, &state_path] {
        let reply = call(env, Method::GET, path, &luar, None).await;
        assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
    }
}

/// Laporan anti-cheat `kind` (`violations` atau `indicators`).
async fn report(env: &Env, who: &Login, exam: &str, kind: &str, body: Value) -> Reply {
    call(
        env,
        Method::POST,
        &format!("{STUDENT_EXAMS}/{exam}/{kind}"),
        who,
        Some(body),
    )
    .await
}

fn event(id: Uuid, kind: &str) -> Value {
    json!({
        "client_event_id": id.to_string(),
        "type": kind,
        "occurred_at": at(time::Duration::ZERO),
    })
}

#[tokio::test]
async fn pelanggaran_memblokir_indikasi_dan_rate_limit_laporan() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let other_class = class(env, &users.admin, "X-2").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let open = exam(
        &users,
        &master,
        "PSAT anti-cheat",
        (at(-time::Duration::hours(1)), at(time::Duration::hours(1))),
        (&kelas, &sesi),
        false,
        &essays(),
    )
    .await;
    let exam_id = id(&open);
    let token = open["token"].as_str().expect("token").to_owned();
    let siswa = student(env, "siswa-strike", &kelas, &sesi).await;

    // Bukan peserta: 404; belum mulai: 409 dengan status.
    let outsider = student(env, "siswa-luar", &other_class, &sesi).await;
    let reply = report(
        env,
        &outsider,
        &exam_id,
        "violations",
        event(Uuid::now_v7(), "tab_hidden"),
    )
    .await;
    assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
    let reply = report(
        env,
        &siswa,
        &exam_id,
        "violations",
        event(Uuid::now_v7(), "tab_hidden"),
    )
    .await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "terjadwal");
    let reply = start(env, &siswa, &exam_id, &token).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    // Body divalidasi per field, dan dibatasi 4 KB.
    let reply = report(
        env,
        &siswa,
        &exam_id,
        "violations",
        json!({ "client_event_id": "bukan-uuid", "type": "focus_api_spoofed" }),
    )
    .await;
    assert_code(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        reply.body["details"]["fields"],
        json!([
            { "field": "client_event_id", "code": "invalid" },
            { "field": "type", "code": "invalid" },
            { "field": "occurred_at", "code": "required" },
        ])
    );
    let mut large = event(Uuid::now_v7(), "tab_hidden");
    large["padding"] = json!("x".repeat(5 * 1024));
    let reply = report(env, &siswa, &exam_id, "violations", large).await;
    assert_code(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );

    // Strike 1–4, kiriman ulang tidak dihitung, strike ke-5 memblokir (batas bawaan 5).
    let first = Uuid::now_v7();
    for n in 1..=4 {
        let id = if n == 1 { first } else { Uuid::now_v7() };
        let reply = report(
            env,
            &siswa,
            &exam_id,
            "violations",
            event(id, "window_blur"),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(
            reply.body,
            json!({ "recorded": true, "strikes": n, "strike_limit": 5, "status": "berlangsung" })
        );
    }
    let reply = report(
        env,
        &siswa,
        &exam_id,
        "violations",
        event(first, "window_blur"),
    )
    .await;
    assert_eq!(
        reply.body,
        json!({ "recorded": false, "strikes": 4, "strike_limit": 5, "status": "berlangsung" })
    );
    let reply = report(
        env,
        &siswa,
        &exam_id,
        "violations",
        event(Uuid::now_v7(), "fullscreen_exit"),
    )
    .await;
    assert_eq!(
        reply.body,
        json!({ "recorded": true, "strikes": 5, "strike_limit": 5, "status": "diblokir" })
    );
    let reply = call(
        env,
        Method::GET,
        &format!("{STUDENT_EXAMS}/{exam_id}/state"),
        &siswa,
        None,
    )
    .await;
    assert_eq!(reply.body["status"], "diblokir", "{}", reply.body);
    for kind in ["violations", "indicators"] {
        let body = event(
            Uuid::now_v7(),
            if kind == "violations" {
                "tab_hidden"
            } else {
                "render_stalled"
            },
        );
        let reply = report(env, &siswa, &exam_id, kind, body).await;
        assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
        assert_eq!(reply.body["details"]["status"], "diblokir");
    }

    // Indikasi fokus bukan strike; satu rate limit untuk kedua jenis laporan.
    let kedua = student(env, "siswa-indikasi", &kelas, &sesi).await;
    let reply = start(env, &kedua, &exam_id, &token).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let indicator = Uuid::now_v7();
    let reply = report(
        env,
        &kedua,
        &exam_id,
        "indicators",
        event(indicator, "focus_lost_without_blur"),
    )
    .await;
    assert_eq!(reply.body, json!({ "recorded": true, "count": 1 }));
    let reply = report(
        env,
        &kedua,
        &exam_id,
        "indicators",
        event(indicator, "focus_lost_without_blur"),
    )
    .await;
    assert_eq!(reply.body, json!({ "recorded": false, "count": 1 }));
    let reply = report(
        env,
        &kedua,
        &exam_id,
        "violations",
        event(Uuid::now_v7(), "tab_hidden"),
    )
    .await;
    assert_eq!(reply.body["strikes"], 1, "{}", reply.body);
    for _ in 4..=60 {
        let reply = report(
            env,
            &kedua,
            &exam_id,
            "indicators",
            event(Uuid::now_v7(), "render_stalled"),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
    let reply = report(
        env,
        &kedua,
        &exam_id,
        "violations",
        event(Uuid::now_v7(), "tab_hidden"),
    )
    .await;
    assert_code(&reply, StatusCode::TOO_MANY_REQUESTS, "quota_exceeded");
    assert_eq!(reply.body["details"], json!({ "scope": "violation" }));
    let retry: u32 = reply
        .headers
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .expect("Retry-After");
    assert!((1..=60).contains(&retry), "{retry}");
}

pub(crate) async fn put_answer(
    env: &Env,
    who: &Login,
    exam: &str,
    question: &str,
    body: Value,
) -> Reply {
    call(
        env,
        Method::PUT,
        &format!("{STUDENT_EXAMS}/{exam}/answers/{question}"),
        who,
        Some(body),
    )
    .await
}

pub(crate) async fn sync_answers(env: &Env, who: &Login, exam: &str, answers: Value) -> Reply {
    call(
        env,
        Method::POST,
        &format!("{STUDENT_EXAMS}/{exam}/answers/sync"),
        who,
        Some(json!({ "answers": answers })),
    )
    .await
}

/// Isi jawaban yang sah untuk soal paper itu.
fn answer_for(question: &Value) -> Value {
    let option = |n: usize| question["options"][n]["id"].clone();
    let key = |part: &Value| part["id"].as_str().expect("id").to_owned();
    match question["type"].as_str().expect("tipe") {
        "complex_multiple_choice" => json!([option(0), option(2)]),
        "multiple_true_false" => json!({ (key(&question["statements"][0])): true }),
        "matching" => json!({ (key(&question["matching"]["left"][1])): 0 }),
        "essay" => json!("Jawaban uraian."),
        _ => option(1),
    }
}

#[tokio::test]
async fn jawaban_semua_tipe_tersimpan_berversi_dan_dilanjutkan() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let created = exam(
        &users,
        &master,
        "PSAT jawaban",
        (at(-time::Duration::hours(1)), at(time::Duration::hours(2))),
        (&kelas, &sesi),
        false,
        &every_kind(),
    )
    .await;
    let exam_id = id(&created);
    let token = created["token"].as_str().expect("token").to_owned();
    let siswa = student(env, "siswa-jawab", &kelas, &sesi).await;
    let paper_path = format!("{STUDENT_EXAMS}/{exam_id}/paper");
    let state_path = format!("{STUDENT_EXAMS}/{exam_id}/state");
    let nil = Uuid::nil().to_string();

    // Belum mulai: 409 dengan status.
    let body = json!({ "version": 1, "value": null });
    let reply = put_answer(env, &siswa, &exam_id, &nil, body.clone()).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "terjadwal");
    let reply = start(env, &siswa, &exam_id, &token).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let paper = call(env, Method::GET, &paper_path, &siswa, None).await.body;
    let questions = paper["questions"].as_array().expect("soal").clone();
    assert!(questions.iter().all(|q| q["version"] == 0), "{paper}");

    // Satu soal per tipe lewat PUT; `/state` mengembalikannya persis, urut nomor soal.
    let mut expected = Vec::new();
    for question in &questions {
        let question_id = id(question);
        let value = answer_for(question);
        let body = json!({ "version": 2, "value": value, "doubtful": true });
        let reply = put_answer(env, &siswa, &exam_id, &question_id, body).await;
        assert_eq!(reply.status, StatusCode::OK, "{question}: {}", reply.body);
        assert_eq!(reply.body, json!({ "applied": true, "version": 2 }));
        expected.push(json!({
            "question_id": question_id, "version": 2, "value": value, "doubtful": true,
        }));
    }
    let reply = call(env, Method::GET, &state_path, &siswa, None).await;
    assert_eq!(reply.body["answers"], json!(expected));
    let paper = call(env, Method::GET, &paper_path, &siswa, None).await.body;
    let versions = paper["questions"].as_array().expect("soal");
    assert!(versions.iter().all(|q| q["version"] == 2), "{paper}");

    // Versi lama, isi tidak sah, field yang hilang, dan soal di luar paper.
    let first = id(&questions[0]);
    let stale = json!({ "version": 1, "value": null });
    let reply = put_answer(env, &siswa, &exam_id, &first, stale).await;
    assert_eq!(reply.body, json!({ "applied": false, "version": 2 }));
    for (body, fields) in [
        (
            json!({ "version": 3, "value": 7 }),
            json!([{ "field": "value", "code": "invalid" }]),
        ),
        (
            json!({ "version": 0 }),
            json!([
                { "field": "version", "code": "invalid" },
                { "field": "value", "code": "required" },
            ]),
        ),
    ] {
        let reply = put_answer(env, &siswa, &exam_id, &first, body).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(reply.body["details"]["fields"], fields);
    }
    for question in [nil.as_str(), "bukan-uuid"] {
        let reply = put_answer(env, &siswa, &exam_id, question, body.clone()).await;
        assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
        assert_eq!(reply.body["details"]["entity"], "question");
    }

    // Sync: item tidak sah dilewati, yang lain tersimpan.
    let essay = questions
        .iter()
        .find(|q| q["type"] == "essay")
        .map(id)
        .expect("uraian");
    let reply = sync_answers(
        env,
        &siswa,
        &exam_id,
        json!([
            { "question_id": essay, "version": 3, "value": null },
            { "question_id": first, "version": 1, "value": null },
            { "question_id": first, "version": "tiga", "value": null },
            { "question_id": "bukan-uuid", "version": 1, "value": null },
        ]),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let failed = |id: &str, code: &str| json!({ "question_id": id, "applied": false, "version": null, "error": code });
    assert_eq!(
        reply.body["results"],
        json!([
            { "question_id": essay, "applied": true, "version": 3, "error": null },
            { "question_id": first, "applied": false, "version": 2, "error": null },
            failed(&first, "validation_failed"),
            failed("bukan-uuid", "not_found"),
        ])
    );
    let reply = sync_answers(env, &siswa, &exam_id, json!([])).await;
    assert_code(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );

    // Uraian terpanjang diterima, body lebih dari 2 MB ditolak.
    let long = json!({ "version": 4, "value": "é".repeat(50_000) });
    let reply = put_answer(env, &siswa, &exam_id, &essay, long).await;
    assert_eq!(reply.body, json!({ "applied": true, "version": 4 }));
    let huge = json!({ "version": 5, "value": "x".repeat(2 * 1024 * 1024) });
    let reply = put_answer(env, &siswa, &exam_id, &essay, huge).await;
    assert_code(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );

    // Siswa yang bukan peserta.
    let other_class = class(env, &users.admin, "X-2").await;
    let luar = student(env, "siswa-luar-jawab", &other_class, &sesi).await;
    let reply = put_answer(env, &luar, &exam_id, &first, body.clone()).await;
    assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
    assert_eq!(reply.body["details"]["entity"], "exam");

    // Tenggat peserta lewat tanpa toleransi, sedangkan jendela sesi masih terbuka.
    sqlx::query("UPDATE exams SET duration_minutes = 1, late_cut = true WHERE id = $1::uuid")
        .bind(&exam_id)
        .execute(&mut env.superuser().await)
        .await
        .expect("durasi");
    sqlx::query(
        "INSERT INTO tenant_settings (tenant_id, answer_grace_minutes) VALUES ($1::uuid, 0)
         ON CONFLICT (tenant_id) DO UPDATE SET answer_grace_minutes = 0",
    )
    .bind(A)
    .execute(&mut env.superuser().await)
    .await
    .expect("toleransi");
    let last = json!({ "version": 9, "value": null });
    let reply = put_answer(env, &siswa, &exam_id, &first, last.clone()).await;
    assert_code(&reply, StatusCode::CONFLICT, "time_over");
    let reply = sync_answers(
        env,
        &siswa,
        &exam_id,
        json!([{ "question_id": first, "version": 9, "value": null }]),
    )
    .await;
    assert_code(&reply, StatusCode::CONFLICT, "time_over");

    // Selesai: ditolak, dan `/state` tidak lagi membawa jawaban.
    sqlx::query(
        "UPDATE exam_participants SET status = 'selesai', finished_at = now()
          WHERE tenant_id = $1::uuid AND exam_id = $2::uuid",
    )
    .bind(A)
    .bind(&exam_id)
    .execute(&mut env.superuser().await)
    .await
    .expect("selesai");
    let reply = put_answer(env, &siswa, &exam_id, &first, last).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    let reply = call(env, Method::GET, &state_path, &siswa, None).await;
    assert_eq!(reply.body["answers"], json!([]), "{}", reply.body);
}

pub(crate) async fn submit(env: &Env, who: &Login, exam: &str, key: Option<&str>) -> Reply {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(format!("{STUDENT_EXAMS}/{exam}/submit"))
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access));
    if let Some(key) = key {
        request = request.header("Idempotency-Key", key);
    }
    env.send(request.body(Body::empty()).expect("request"))
        .await
}

/// ID opsi, pernyataan, atau sisi kiri berisi `content`.
pub(crate) fn part_id(parts: &Value, content: &str) -> String {
    let part = parts
        .as_array()
        .expect("bagian")
        .iter()
        .find(|part| part["content"] == content);
    id(part.unwrap_or_else(|| panic!("{content} di {parts}")))
}

/// Jawaban [`every_kind`]: PG, Benar/Salah, dan menjodohkan benar; PG Kompleks dan Benar/Salah
/// Majemuk benar separuh; uraian diisi.
pub(crate) fn scored_answer(question: &Value) -> Value {
    let option = |content| part_id(&question["options"], content);
    match question["type"].as_str().expect("tipe") {
        "multiple_choice" => json!(option("Satu")),
        "complex_multiple_choice" => json!([option("Satu")]),
        "true_false" => json!(option("Benar")),
        "multiple_true_false" => json!({
            (part_id(&question["statements"], "Pernyataan satu")): true,
            (part_id(&question["statements"], "Pernyataan dua")): true,
        }),
        "matching" => {
            let matching = &question["matching"];
            let index = |content: &str| {
                let right = matching["right"].as_array().expect("kanan").iter();
                let item = right.into_iter().find(|item| item["content"] == content);
                item.expect("sisi kanan")["index"].clone()
            };
            json!({
                (part_id(&matching["left"], "Jakarta")): index("DKI"),
                (part_id(&matching["left"], "Bandung")): index("Jawa Barat"),
                (part_id(&matching["left"], "Surabaya")): index("Jawa Timur"),
            })
        }
        _ => json!("Jawaban uraian."),
    }
}

#[tokio::test]
async fn submit_menilai_semua_tipe_dan_nilai_mengikuti_tampil_nilai() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let window_at = || (at(-time::Duration::hours(1)), at(time::Duration::hours(2)));
    let mut exams = Vec::new();
    for title in ["PSAT submit", "PSAT submit lain"] {
        let place = (kelas.as_str(), sesi.as_str());
        let created = exam(
            &users,
            &master,
            title,
            window_at(),
            place,
            false,
            &every_kind(),
        )
        .await;
        exams.push((
            id(&created),
            created["token"].as_str().expect("token").to_owned(),
        ));
    }
    let [(exam_id, token), (other_id, other_token)] = &exams[..] else {
        panic!("dua ujian");
    };
    let show_score = async |show: bool| {
        sqlx::query("UPDATE exams SET show_score = $2 WHERE id = $1::uuid")
            .bind(exam_id)
            .bind(show)
            .execute(&mut env.superuser().await)
            .await
            .expect("tampil nilai");
    };
    show_score(true).await;
    let siswa = student(env, "siswa-submit", &kelas, &sesi).await;
    let listed = async |exam: &str| {
        let list = call(env, Method::GET, STUDENT_EXAMS, &siswa, None).await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.body);
        let items = list.body["items"].as_array().expect("daftar").clone();
        let found = items.into_iter().find(|item| item["id"] == exam);
        found.expect("ujian di daftar")
    };
    let key = Uuid::now_v7().to_string();

    // Kunci wajib berupa UUID; ujian yang belum dimulai tidak dapat dikumpulkan.
    for (sent, code) in [(None, "required"), (Some("bukan-uuid"), "invalid")] {
        let reply = submit(env, &siswa, exam_id, sent).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(
            reply.body["details"]["fields"],
            json!([{ "field": "Idempotency-Key", "code": code }])
        );
    }
    let reply = submit(env, &siswa, exam_id, Some(&key)).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "terjadwal");

    for (exam, token) in [(exam_id, token), (other_id, other_token)] {
        let reply = start(env, &siswa, exam, token).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
    let paper_path = format!("{STUDENT_EXAMS}/{exam_id}/paper");
    let paper = call(env, Method::GET, &paper_path, &siswa, None).await.body;
    let answers: Vec<Value> = paper["questions"]
        .as_array()
        .expect("soal")
        .iter()
        .map(|q| json!({ "question_id": id(q), "version": 1, "value": scored_answer(q) }))
        .collect();
    assert_eq!(answers.len(), 6);
    let reply = sync_answers(env, &siswa, exam_id, json!(answers)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(listed(exam_id).await["final_score"], Value::Null);

    // 1 + 0,5 + 1 + 0,5 + 1 + 0 dari 6.
    let first = submit(env, &siswa, exam_id, Some(&key)).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(first.body["status"], "selesai");
    parse_time(&first.body["finished_at"]);
    let score = first.body["final_score"].as_f64().expect("nilai");
    assert!((score - 400.0 / 6.0).abs() < 1e-9, "{score}");
    let item = listed(exam_id).await;
    assert_eq!(item["status"], "selesai");
    assert_eq!(item["final_score"], first.body["final_score"]);

    // Kiriman ulang: hasil pertama. Kunci lain: sudah selesai. Kunci sama untuk ujian lain: bentrok.
    let again = submit(env, &siswa, exam_id, Some(&key)).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    for field in ["participant_id", "status", "finished_at", "final_score"] {
        assert_eq!(again.body[field], first.body[field], "{field}");
    }
    let reply = submit(env, &siswa, exam_id, Some(&Uuid::now_v7().to_string())).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "selesai");
    let reply = submit(env, &siswa, other_id, Some(&key)).await;
    assert_code(&reply, StatusCode::CONFLICT, "idempotency_conflict");

    // Tampil Nilai mati: nilai tetap tersimpan, tetapi tidak dikirim ke siswa.
    show_score(false).await;
    assert_eq!(listed(exam_id).await["final_score"], Value::Null);
    let hidden = submit(env, &siswa, exam_id, Some(&key)).await;
    assert_eq!(hidden.status, StatusCode::OK, "{}", hidden.body);
    assert_eq!(hidden.body["final_score"], Value::Null);

    // Ujian lain dikumpulkan tanpa jawaban, dan siswa yang bukan peserta.
    let reply = submit(env, &siswa, other_id, Some(&Uuid::now_v7().to_string())).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let stored: Option<f64> =
        sqlx::query_scalar("SELECT final_score FROM exam_participants WHERE exam_id = $1::uuid")
            .bind(other_id)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("nilai");
    assert_eq!(stored, Some(0.0));
    let other_class = class(env, &users.admin, "X-2").await;
    let luar = student(env, "siswa-luar-submit", &other_class, &sesi).await;
    let reply = submit(env, &luar, exam_id, Some(&Uuid::now_v7().to_string())).await;
    assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
    assert_eq!(reply.body["details"]["entity"], "exam");
}

/// Q-151: perangkat yang digantikan masih dapat menyimpan jawaban terakhirnya, dan hanya itu.
#[tokio::test]
async fn perangkat_yang_digantikan_hanya_dapat_menyimpan_jawaban_terakhir() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let created = exam(
        &users,
        &master,
        "PSAT pindah perangkat",
        (at(-time::Duration::hours(1)), at(time::Duration::hours(2))),
        (&kelas, &sesi),
        false,
        &essays(),
    )
    .await;
    let exam_id = id(&created);
    let token = created["token"].as_str().expect("token").to_owned();
    let lama = student(env, "siswa-pindah", &kelas, &sesi).await;
    let reply = start(env, &lama, &exam_id, &token).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let paper_path = format!("{STUDENT_EXAMS}/{exam_id}/paper");
    let paper = call(env, Method::GET, &paper_path, &lama, None).await.body;
    let (satu, dua) = (id(&paper["questions"][0]), id(&paper["questions"][1]));

    // Login baru mencabut sesi lama; perangkat baru sudah menjawab soal 1 dengan versi 3.
    let baru = login(env, &lama.user, "siswa-pindah").await;
    let body = json!({ "version": 3, "value": "dari perangkat baru" });
    let reply = put_answer(env, &baru, &exam_id, &satu, body).await;
    assert_eq!(reply.body, json!({ "applied": true, "version": 3 }));

    // Kiriman terakhir perangkat lama: soal 2 tersimpan, soal 1 tidak menimpa yang lebih baru.
    let terakhir = json!([
        { "question_id": satu, "version": 2, "value": "dari perangkat lama" },
        { "question_id": dua, "version": 1, "value": "dari perangkat lama" },
    ]);
    let reply = sync_answers(env, &lama, &exam_id, terakhir.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let state_path = format!("{STUDENT_EXAMS}/{exam_id}/state");
    let reply = call(env, Method::GET, &state_path, &baru, None).await;
    let values: Vec<_> = reply.body["answers"]
        .as_array()
        .expect("jawaban")
        .iter()
        .map(|answer| answer["value"].clone())
        .collect();
    assert_eq!(
        values,
        [json!("dari perangkat baru"), json!("dari perangkat lama")]
    );

    // Selain menyimpan jawaban langsung ditolak, dan setelah 5 detik simpan jawaban juga.
    let reply = call(env, Method::GET, &paper_path, &lama, None).await;
    assert_code(&reply, StatusCode::UNAUTHORIZED, "session_revoked");
    let reply = submit(env, &lama, &exam_id, Some(&Uuid::now_v7().to_string())).await;
    assert_code(&reply, StatusCode::UNAUTHORIZED, "session_revoked");
    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
    let reply = sync_answers(env, &lama, &exam_id, terakhir).await;
    assert_code(&reply, StatusCode::UNAUTHORIZED, "session_revoked");
}
