//! F2-03.2: *Tambah Waktu* (PRD PRC-04, PRC-12, STU-10, 7.3; BE §13.2; Q-166 opsi a, ADR-0029) dari
//! pengawas sampai semua batas waktu siswa, dengan soket siswa di node lain. Pemilihan sesi dan
//! kunci idempoten yang bersamaan diuji di `crates/infrastructure/tests/student_exams.rs`; matriks
//! peran di `tests/authz`.

use std::time::Duration;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::authz::{Login, login};
use crate::device_requests::{Room, manual, room};
use crate::question_packages::call;
use crate::realtime::{open, wait_subscribers};
use crate::student_exams::{STUDENT_EXAMS, assert_code, put_answer, submit};
use crate::support::{A, Reply};

fn time_of(value: &Value) -> OffsetDateTime {
    OffsetDateTime::parse(value.as_str().expect("waktu"), &Rfc3339).expect("rfc3339")
}

fn minutes(count: i64) -> time::Duration {
    time::Duration::minutes(count)
}

impl Room {
    async fn extend_as(&self, who: &Login, key: Option<&str>, body: Value) -> Reply {
        let path = format!("/exams/{}/extend-time", self.exam);
        self.staff(0, who, (Method::POST, &path), key, Some(body))
            .await
    }

    async fn extend(&self, body: Value) -> Reply {
        let key = Uuid::now_v7().to_string();
        self.extend_as(&self.users.operator, Some(&key), body).await
    }

    async fn extended(&self, body: Value) -> Value {
        let reply = self.extend(body).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    /// Tenggat di layar siswa, setelah memastikan Live Monitoring menampilkan yang sama.
    async fn deadline(&self) -> OffsetDateTime {
        let deadline = time_of(&self.state().await["deadline"]);
        let row = self.monitor("").await.body["participants"][0].clone();
        assert_eq!(time_of(&row["deadline"]), deadline);
        deadline
    }

    /// Ujian ini di daftar siswa.
    async fn listed(&self) -> Value {
        let list = call(self.env(), Method::GET, STUDENT_EXAMS, &self.student, None).await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.body);
        list.body["items"][0].clone()
    }

    async fn first_question(&self) -> String {
        let path = format!("{STUDENT_EXAMS}/{}/paper", self.exam);
        let paper = call(self.env(), Method::GET, &path, &self.student, None).await;
        paper.body["questions"][0]["id"]
            .as_str()
            .expect("soal")
            .to_owned()
    }

    async fn late_answer(&self, question: &str, version: i64) -> Reply {
        let body = json!({ "version": version, "value": "Jawaban.", "doubtful": false });
        put_answer(self.env(), &self.student, &self.exam, question, body).await
    }
}

#[tokio::test]
async fn tambahan_sampai_ke_siswa_dan_kiriman_ulang_tidak_menambah_lagi() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let mut ws = open(env, 1, &room.student.access).await;
    let students = format!("exam:{}:students", room.exam);
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;
    wait_subscribers(env, &format!("t:{A}:{students}"), 1).await;
    let before = room.deadline().await;
    let ends_at = time_of(&room.listed().await["ends_at"]);

    let key = Uuid::now_v7().to_string();
    let operator = &room.users.operator;
    let one = json!({ "participant_id": participant, "minutes": 10, "reason": " Listrik padam. " });
    let first = room.extend_as(operator, Some(&key), one.clone()).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(
        first.body,
        json!({ "processed": [participant], "skipped": [] })
    );
    let event = ws.recv().await.json();
    assert_eq!(event["type"], "time_extension", "{event}");
    assert_eq!(event["topic"], format!("user:{}", room.student.user));
    assert_eq!(
        event["data"],
        json!({ "exam_id": room.exam, "minutes": 10, "reason": "Listrik padam." })
    );
    assert_eq!(room.deadline().await, before + minutes(10));

    // Klik ganda atau kiriman ulang: hasil pertama, tanpa menit dan event tambahan.
    let again = room.extend_as(operator, Some(&key), one).await;
    assert_eq!((again.status, again.body), (StatusCode::OK, first.body));
    let other = json!({ "participant_id": participant, "minutes": 5 });
    let reply = room.extend_as(operator, Some(&key), other).await;
    assert_code(&reply, StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(room.deadline().await, before + minutes(10));

    assert_eq!(
        room.extended(json!({ "all": true, "minutes": 15 })).await,
        json!({ "processed": [participant], "skipped": [] })
    );
    let event = ws.recv().await.json();
    assert_eq!(
        (&event["type"], &event["topic"], &event["data"]),
        (
            &json!("time_extension"),
            &json!(students),
            &json!({ "exam_id": room.exam, "minutes": 15, "reason": null })
        ),
        "event berikutnya langsung milik tindakan kedua"
    );
    assert_eq!(ws.recv_within(Duration::from_millis(300)).await, None);
    assert_eq!(room.deadline().await, before + minutes(25));
    assert_eq!(
        time_of(&room.listed().await["ends_at"]),
        ends_at + minutes(25),
        "jendela sesinya ikut mundur"
    );
    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', x.minutes, x.reason, u.role, x.participant_id IS NOT NULL,
                              x.session_slot_id IS NOT NULL)
               FROM exam_time_extensions x JOIN users u ON u.id = x.created_by
              ORDER BY x.created_at",
        )
        .await,
        ["10|Listrik padam.|operator|t|f", "15|operator|f|t"]
    );
}

#[tokio::test]
async fn simpan_submit_dan_kunci_perangkat_mengikuti_tambahan() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let question = room.first_question().await;
    // Durasi 90 menit habis 10 menit lalu dan jendela tutup 20 menit lalu: semuanya sudah ditolak.
    room.exec(
        "UPDATE exam_session_windows
            SET starts_at = now() - interval '3 hours', ends_at = now() - interval '20 minutes';
         UPDATE exam_participants SET started_at = now() - interval '100 minutes'",
    )
    .await;
    let late = room.late_answer(&question, 1).await;
    assert_code(&late, StatusCode::CONFLICT, "time_over");
    let key = Uuid::now_v7().to_string();
    let late = submit(env, &room.student, &room.exam, Some(&key)).await;
    assert_code(&late, StatusCode::CONFLICT, "time_over");
    // Pengumpulannya sudah ditutup, sehingga tindakan untuk semua tidak punya sasaran.
    let reply = room.extend(json!({ "all": true, "minutes": 30 })).await;
    assert_code(&reply, StatusCode::CONFLICT, "exam_not_open");

    room.extended(json!({ "participant_id": participant, "minutes": 30 }))
        .await;
    let saved = room.late_answer(&question, 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    // Ujiannya berjalan lagi, sehingga pindah perangkat kembali butuh izin (ADR-0021).
    room.refused("hp", manual(), "device_approval_pending")
        .await;
    let key = Uuid::now_v7().to_string();
    let reply = submit(env, &room.student, &room.exam, Some(&key)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let reply = room
        .extend(json!({ "participant_id": participant, "minutes": 5 }))
        .await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "selesai");
    room.exec("UPDATE exam_session_windows SET ends_at = now() - interval '10 minutes'")
        .await;
    assert_eq!(
        room.extended(json!({ "all": true, "minutes": 5 })).await,
        json!({
            "processed": [],
            "skipped": [{ "id": participant, "reason": "finished" }],
        })
    );
}

#[tokio::test]
async fn siswa_yang_belum_mulai_ikut_mendapat_tambahan_sesinya() {
    let room = room().await;
    room.exec("UPDATE exam_session_windows SET ends_at = now() - interval '10 minutes'")
        .await;
    let nobody = json!({ "processed": [], "skipped": [] });
    assert_eq!(
        room.extended(json!({ "all": true, "minutes": 30 })).await,
        nobody,
        "belum punya ID peserta"
    );
    room.start().await;
    assert_eq!(room.state().await["status"], "berlangsung");
}

#[tokio::test]
async fn penugasan_satu_sesi_hanya_untuk_pesertanya_dan_isi_diperiksa() {
    let room = room().await;
    room.start().await;
    let participant = room.participant().await;
    let one = json!({ "participant_id": participant, "minutes": 5 });
    let all = json!({ "all": true, "minutes": 5 });
    let key = || Uuid::now_v7().to_string();

    room.exec(
        "INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, exam_id, session_slot_id)
         SELECT u.tenant_id, gen_random_uuid(), u.id, r.id, 'exam_session', w.exam_id,
                w.session_slot_id
           FROM users u
           JOIN roles r ON r.tenant_id = u.tenant_id AND r.key = 'pengawas'
           JOIN exam_session_windows w ON w.tenant_id = u.tenant_id
          WHERE u.username = 'authz-guru'",
    )
    .await;
    let guru = login(room.env(), &room.users.guru.user, "authz-guru").await;
    let denied = room.extend_as(&guru, Some(&key()), all.clone()).await;
    assert_code(&denied, StatusCode::FORBIDDEN, "forbidden");
    let allowed = room.extend_as(&guru, Some(&key()), one.clone()).await;
    assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.body);

    let fields = |reply: &Reply| reply.body["details"]["fields"].clone();
    let operator = &room.users.operator;
    let missing = room.extend_as(operator, None, one).await;
    assert_eq!(
        fields(&missing),
        json!([{ "field": "Idempotency-Key", "code": "required" }])
    );
    for (body, expected) in [
        (
            json!({}),
            json!([
                { "field": "participant_id", "code": "required" },
                { "field": "minutes", "code": "required" },
            ]),
        ),
        (
            json!({ "participant_id": participant, "all": true, "minutes": 0 }),
            json!([
                { "field": "all", "code": "invalid" },
                { "field": "minutes", "code": "invalid" },
            ]),
        ),
        (
            json!({ "all": true, "minutes": 121, "reason": "x".repeat(201) }),
            json!([
                { "field": "minutes", "code": "invalid" },
                { "field": "reason", "code": "invalid" },
            ]),
        ),
        (
            json!({ "participant_id": "bukan-uuid", "minutes": 5 }),
            json!([{ "field": "participant_id", "code": "invalid" }]),
        ),
    ] {
        let reply = room.extend(body).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(fields(&reply), expected);
    }
    let unknown = json!({ "participant_id": Uuid::now_v7().to_string(), "minutes": 5 });
    let reply = room.extend(unknown).await;
    assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
    assert_eq!(reply.body["details"]["entity"], "participant");

    room.exec(
        "UPDATE exam_session_windows
            SET starts_at = now() + interval '1 hour', ends_at = now() + interval '2 hours'",
    )
    .await;
    let reply = room.extend(all).await;
    assert_code(&reply, StatusCode::CONFLICT, "exam_not_open");
    assert_eq!(
        room.rows("SELECT count(*)::text FROM exam_time_extensions")
            .await,
        ["1"]
    );
}
