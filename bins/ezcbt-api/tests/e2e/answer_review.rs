//! F2-02.2: `GET /admin/exams/{id}/participants/{pid}/answers` (PRD PRC-02, 9; Q-164 opsi a,
//! ADR-0027): soal dan opsi dalam urutan peserta itu, hasil per soal yang jumlah skornya sama dengan
//! nilai submit, dan kunci yang hanya sampai ke pemanggil yang melihat paket soalnya di bank soal.
//! Isolasi tenant diuji di `crates/infrastructure/tests/monitoring.rs`; matriks peran di
//! `tests/authz`.

use axum::http::{Method, StatusCode};
use domain::authz::constraints::AssignmentScope;
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::authz::{Login, login};
use crate::exams::{assign, class, pengawas, role, slot};
use crate::passages::insert_media;
use crate::question_packages::{Users, bing_psat, call, id, prepared};
use crate::student_exams::{
    STUDENT_EXAMS, assert_code, at, every_kind, exam, keys, part_id, scored_answer, start, student,
    submit, sync_answers,
};
use crate::support::{Env, Reply};

async fn review(env: &Env, who: &Login, exam: &str, participant: &str) -> Reply {
    let path = format!("/api/v1/admin/exams/{exam}/participants/{participant}/answers");
    call(env, Method::GET, &path, who, None).await
}

async fn reviewed(env: &Env, who: &Login, exam: &str, participant: &str) -> Value {
    let reply = review(env, who, exam, participant).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

fn questions(body: &Value) -> &Vec<Value> {
    body["questions"].as_array().expect("soal")
}

/// Soal bertipe `kind`.
fn of<'a>(body: &'a Value, kind: &str) -> &'a Value {
    let found = questions(body).iter().find(|q| q["type"] == kind);
    found.unwrap_or_else(|| panic!("{kind}"))
}

/// Tanpa isian milik detail jawaban: soal seperti di paper.
fn as_paper(body: &Value) -> Value {
    let strip = |question: &Value| {
        let mut question = question.clone();
        let fields = question.as_object_mut().expect("objek");
        for field in ["answer", "doubtful", "result", "points", "weight", "key"] {
            assert!(fields.remove(field).is_some(), "{field}");
        }
        question
    };
    questions(body).iter().map(strip).collect()
}

struct Fixture {
    users: Users,
    exam: String,
    student: Login,
    participant: String,
}

/// Satu siswa yang sedang mengerjakan soal keenam tipe; soal PG bergambar.
async fn fixture() -> (Fixture, String) {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let window = (at(-time::Duration::hours(1)), at(time::Duration::hours(2)));
    let place = (kelas.as_str(), sesi.as_str());
    let image = insert_media(env, "media", "image").await;
    let mut drafts = every_kind();
    drafts[0]["content"] = json!(format!("Lihat ![peta](media:{image})"));
    let created = exam(
        &users,
        &master,
        "PSAT detail",
        window,
        place,
        false,
        &drafts,
    )
    .await;
    let exam = id(&created);
    let student = student(env, "siswa-detail", &kelas, &sesi).await;
    let token = created["token"].as_str().expect("token");
    let started = start(env, &student, &exam, token).await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    let participant = started.body["participant_id"].as_str().expect("peserta");
    let participant = participant.to_owned();
    let fixture = Fixture {
        users,
        exam,
        student,
        participant,
    };
    (fixture, image)
}

#[tokio::test]
async fn urutan_dan_hasil_sama_dengan_paper_dan_submit() {
    let (room, image) = fixture().await;
    let (env, exam, participant) = (&room.users.env, &room.exam, &room.participant);
    let operator = &room.users.operator;
    // Bobot berbeda-beda, agar jumlah skor tidak kebetulan sama.
    sqlx::query("UPDATE questions SET weight = 1 + sort_order * 0.35")
        .execute(&mut env.superuser().await)
        .await
        .expect("bobot");
    let paper_path = format!("{STUDENT_EXAMS}/{exam}/paper");
    let paper = call(env, Method::GET, &paper_path, &room.student, None).await;
    assert_eq!(paper.status, StatusCode::OK, "{}", paper.body);

    // Sebelum menjawab: soal lengkap tanpa hasil.
    let before = reviewed(env, operator, exam, participant).await;
    assert_eq!(as_paper(&before), paper.body["questions"]);
    assert_eq!(before["passages"], paper.body["passages"]);
    for question in questions(&before) {
        for field in ["answer", "result", "points"] {
            assert_eq!(question[field], Value::Null, "{field}");
        }
        assert_eq!(question["doubtful"], false);
    }

    // URL gambar bagi staf berlaku 60 menit.
    let url = before["media"][&image].as_str().expect("url gambar");
    let exp = url
        .split("exp=")
        .nth(1)
        .and_then(|rest| rest.split('&').next());
    let exp: i64 = exp.expect("exp").parse().expect("detik");
    let left = exp - OffsetDateTime::now_utc().unix_timestamp();
    assert!((3_500..=3_600).contains(&left), "{left}");

    let answers: Vec<Value> = questions(&paper.body)
        .iter()
        .map(|q| {
            json!({
                "question_id": id(q),
                "version": 1,
                "value": scored_answer(q),
                "doubtful": q["type"] == "matching",
            })
        })
        .collect();
    let reply = sync_answers(env, &room.student, exam, json!(answers)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let during = reviewed(env, operator, exam, participant).await;
    let (mut points, mut weights) = (0.0, 0.0);
    for (question, sent) in questions(&during).iter().zip(&answers) {
        let kind = question["type"].as_str().expect("tipe");
        let result = match kind {
            "complex_multiple_choice" | "multiple_true_false" => "partial",
            "essay" => "ungraded",
            _ => "correct",
        };
        assert_eq!(question["id"], sent["question_id"]);
        assert_eq!(question["answer"], sent["value"], "{kind}");
        assert_eq!(question["result"], result, "{kind}");
        assert_eq!(question["doubtful"], kind == "matching", "{kind}");
        assert_eq!(question["points"].is_null(), kind == "essay", "{kind}");
        points += question["points"].as_f64().unwrap_or_default();
        weights += question["weight"].as_f64().expect("bobot");
    }

    // Kunci dalam bentuk jawabannya, menurut urutan kanan peserta itu.
    assert_eq!(during["keys_visible"], true);
    let option = |kind: &str, content: &str| part_id(&of(&during, kind)["options"], content);
    let statements = of(&during, "multiple_true_false");
    let statement = |content: &str| part_id(&statements["statements"], content);
    for (kind, key) in [
        (
            "multiple_choice",
            json!([option("multiple_choice", "Satu")]),
        ),
        ("true_false", json!([option("true_false", "Benar")])),
        (
            "multiple_true_false",
            json!({
                (statement("Pernyataan satu")): true,
                (statement("Pernyataan dua")): false,
            }),
        ),
        ("matching", of(&during, "matching")["answer"].clone()),
        ("essay", Value::Null),
    ] {
        assert_eq!(of(&during, kind)["key"], key, "{kind}");
    }
    let complex = of(&during, "complex_multiple_choice");
    let mut chosen: Vec<_> = complex["key"].as_array().expect("kunci").clone();
    let mut correct = ["Satu", "Tiga"].map(|c| json!(option("complex_multiple_choice", c)));
    chosen.sort_by_key(Value::to_string);
    correct.sort_by_key(Value::to_string);
    assert_eq!(chosen, correct);

    // Jumlah skor per soal = nilai submit, dan hasilnya tidak berubah sesudahnya.
    let key = Uuid::now_v7().to_string();
    let reply = submit(env, &room.student, exam, Some(&key)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let score: f64 = sqlx::query_scalar("SELECT final_score FROM exam_participants")
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("nilai");
    assert!((points / weights * 100.0 - score).abs() < 1e-9, "{score}");
    let after = reviewed(env, operator, exam, participant).await;
    assert_eq!(after["questions"], during["questions"]);

    // Soal yang dihapus dilewati, seperti di paper.
    let dropped = id(of(&after, "essay"));
    sqlx::query("UPDATE questions SET deleted_at = now() WHERE id = $1::uuid")
        .bind(&dropped)
        .execute(&mut env.superuser().await)
        .await
        .expect("hapus soal");
    let kept = reviewed(env, operator, exam, participant).await;
    let expected = questions(&after).iter().filter(|q| id(q) != dropped);
    assert_eq!(kept["questions"], expected.cloned().collect::<Value>());
}

#[tokio::test]
async fn kunci_hanya_bagi_yang_melihat_paketnya() {
    let (room, _) = fixture().await;
    let (env, exam, participant) = (&room.users.env, &room.exam, &room.participant);
    let full = reviewed(env, &room.users.operator, exam, participant).await;

    // Isi lain tetap sama, tetapi tidak ada kunci di bagian mana pun.
    let without_keys = |body: &Value| {
        assert_eq!(body["keys_visible"], false);
        let mut expected = full["questions"].clone();
        for question in expected.as_array_mut().expect("soal") {
            question["key"] = Value::Null;
        }
        assert_eq!(body["questions"], expected);
        let mut names = Vec::new();
        keys(body, &mut names);
        for secret in ["is_correct", "is_true", "explanation", "pairs"] {
            assert!(!names.iter().any(|name| name == secret), "{secret}");
        }
        assert!(!body.to_string().contains("rahasia"));
    };
    let pengawas = pengawas(env).await;
    without_keys(&reviewed(env, &pengawas, exam, participant).await);

    // Guru ditolak sampai ditugaskan mengawasi; pemilik paket melihat kunci, guru lain tidak.
    let denied = review(env, &room.users.guru, exam, participant).await;
    assert_code(&denied, StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(denied.body["details"]["permission"], "exams:monitor");
    let proctor = role(env, "pengawas").await;
    let scope = || AssignmentScope::Exam {
        exam_id: Uuid::parse_str(exam).expect("uuid"),
    };
    for user in [&room.users.guru.user, &room.users.guru_b.user] {
        assign(env, user, proctor, scope()).await;
    }
    let owner = login(env, &room.users.guru.user, "authz-guru").await;
    let body = reviewed(env, &owner, exam, participant).await;
    assert_eq!(body["questions"], full["questions"]);
    assert_eq!(body["keys_visible"], true);
    let other = login(env, &room.users.guru_b.user, "guru-b").await;
    without_keys(&reviewed(env, &other, exam, participant).await);

    // Paket yang tidak terlihat bukan akses yang ditolak: hanya penolakan guru tadi yang tercatat.
    let refused: i64 =
        sqlx::query_scalar("SELECT count(*) FROM authz_decision_logs WHERE decision = 'deny'")
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("log otorisasi");
    assert_eq!(refused, 1);
}

#[tokio::test]
async fn belum_mulai_kosong_dan_peserta_ujian_lain_tidak_ditemukan() {
    let (room, _) = fixture().await;
    let (env, exam, participant) = (&room.users.env, &room.exam, &room.participant);
    let operator = &room.users.operator;
    let other = Uuid::now_v7().to_string();
    // Ujian lain dengan peserta yang belum mulai.
    let waiting: String = sqlx::query_scalar(
        "WITH other AS (
             INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by)
             SELECT tenant_id, $1::uuid, 'Ujian lain', subject_id, exam_type_id, package_id, 60, 75,
                    '654321', created_by
               FROM exams WHERE id = $2::uuid
             RETURNING tenant_id, id)
         INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status)
         SELECT other.tenant_id, gen_random_uuid(), other.id, p.student_id, 'terjadwal'
           FROM other, exam_participants p WHERE p.id = $3::uuid
         RETURNING id::text",
    )
    .bind(&other)
    .bind(exam)
    .bind(participant)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("ujian lain");
    let empty = reviewed(env, operator, &other, &waiting).await;
    assert_eq!(
        empty,
        json!({ "keys_visible": true, "questions": [], "passages": [], "media": {} })
    );

    let missing = Uuid::now_v7().to_string();
    for (exam, participant, entity) in [
        (exam, &waiting, "participant"),
        (&other, participant, "participant"),
        (exam, &"bukan-uuid".to_owned(), "participant"),
        (&missing, participant, "exam"),
    ] {
        let reply = review(env, operator, exam, participant).await;
        assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
        assert_eq!(reply.body["details"]["entity"], entity);
    }
}
