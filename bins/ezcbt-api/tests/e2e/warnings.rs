//! F2-03.1: teguran pengawas (PRD PRC-03, PRC-12, STU-11, 7.3; Q-165 opsi a, ADR-0028) dari
//! *Peringatkan* sampai *Saya Mengerti*, dengan soket siswa di node lain. Aturan status dan
//! penyimpanannya diuji di `crates/infrastructure/tests/student_exams.rs`; matriks peran di
//! `tests/authz`.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::device_requests::{Room, room};
use crate::question_packages::call;
use crate::realtime::{open, wait_subscribers};
use crate::student_exams::{STUDENT_EXAMS, assert_code, submit};
use crate::support::{A, Reply};

impl Room {
    pub(crate) async fn participant(&self) -> String {
        let list = self.monitor("").await.body;
        list["participants"][0]["participant_id"]
            .as_str()
            .expect("sudah mulai")
            .to_owned()
    }

    async fn warn(&self, participant: &str, body: Value) -> Reply {
        let path = format!("/exams/{}/participants/{participant}/warn", self.exam);
        let to = (Method::POST, path.as_str());
        self.staff(0, &self.users.operator, to, None, Some(body))
            .await
    }

    async fn warned(&self, participant: &str, message: &str) -> Value {
        let reply = self.warn(participant, json!({ "message": message })).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    async fn ack(&self, warning: &str) -> Reply {
        let path = format!("{STUDENT_EXAMS}/{}/warnings/{warning}/ack", self.exam);
        call(self.env(), Method::POST, &path, &self.student, None).await
    }
}

#[tokio::test]
async fn teguran_sampai_ke_siswa_dan_muncul_lagi_sampai_dikonfirmasi() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;

    let sent = room.warned(&participant, " Fokus pada layar. ").await;
    let event = ws.recv().await.json();
    assert_eq!(event["type"], "proctor_warning", "{event}");
    assert_eq!(event["topic"], format!("user:{}", room.student.user));
    assert_eq!(
        event["data"],
        json!({
            "id": sent["id"],
            "exam_id": room.exam,
            "message": "Fokus pada layar.",
            "sent_at": sent["sent_at"],
        })
    );

    // Teguran saat siswa terputus menyusul lewat state, bersama yang belum dikonfirmasi.
    drop(ws);
    let missed = room.warned(&participant, "Simpan ponsel Anda.").await;
    let pending = |sent: &Value, message: &str| json!({ "id": sent["id"], "message": message, "sent_at": sent["sent_at"] });
    assert_eq!(
        room.state().await["warnings"],
        json!([
            pending(&sent, "Fokus pada layar."),
            pending(&missed, "Simpan ponsel Anda."),
        ])
    );

    let id = sent["id"].as_str().expect("id");
    let first = room.ack(id).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert!(first.body["acknowledged_at"].is_string());
    assert_eq!(room.ack(id).await.body, first.body, "waktu pertama");
    assert_eq!(
        room.state().await["warnings"],
        json!([pending(&missed, "Simpan ponsel Anda.")])
    );
    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', w.message, u.role, w.acknowledged_at IS NOT NULL)
               FROM exam_warnings w JOIN users u ON u.id = w.created_by
              ORDER BY w.created_at",
        )
        .await,
        [
            "Fokus pada layar.|operator|t",
            "Simpan ponsel Anda.|operator|f"
        ]
    );

    // Setelah dikumpulkan: tidak dapat ditegur, tetapi konfirmasi yang tertunda tetap diterima.
    let key = Uuid::now_v7().to_string();
    let reply = submit(env, &room.student, &room.exam, Some(&key)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = room.warn(&participant, json!({ "message": "Lagi." })).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], "selesai");
    assert_eq!(room.state().await["warnings"], json!([]));
    let late = room.ack(missed["id"].as_str().expect("id")).await;
    assert_eq!(late.status, StatusCode::OK, "{}", late.body);
}

#[tokio::test]
async fn preset_bawaan_dan_penolakan() {
    let room = room().await;
    assert_eq!(
        room.monitor("").await.body["warning_presets"],
        json!([
            "Tolong jangan keluar dari tab ujian!",
            "Fokus pada layar ujian Anda.",
            "Dilarang berbicara atau bekerja sama dengan peserta lain.",
            "Simpan ponsel Anda dan jangan gunakan selama ujian.",
            "Waktu ujian hampir habis, periksa kembali jawaban Anda.",
        ])
    );
    room.start().await;
    let participant = room.participant().await;

    for (body, code) in [
        (json!({}), "required"),
        (json!({ "message": "  " }), "required"),
        (json!({ "message": "x".repeat(301) }), "invalid"),
    ] {
        let reply = room.warn(&participant, body).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(
            reply.body["details"]["fields"],
            json!([{ "field": "message", "code": code }])
        );
    }
    for unknown in [Uuid::now_v7().to_string(), "bukan-uuid".to_owned()] {
        let reply = room.warn(&unknown, json!({ "message": "Fokus." })).await;
        assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
        assert_eq!(reply.body["details"]["entity"], "participant");
        let reply = room.ack(&unknown).await;
        assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
        assert_eq!(reply.body["details"]["entity"], "warning");
    }
    assert!(
        room.rows("SELECT id::text FROM exam_warnings")
            .await
            .is_empty()
    );
}
