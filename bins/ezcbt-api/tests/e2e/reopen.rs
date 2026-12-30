//! F2-03.3: *Buka Blokir* dan *Buka Kembali* (PRD PRC-05, PRC-06, PRC-12, AC-03, 7.3; Q-167 opsi a,
//! ADR-0030) dari pengawas sampai siswa bisa menjawab lagi, dengan soket siswa di node lain. Sisa
//! waktu, penanda pelanggaran, dan klik ganda diuji di `crates/infrastructure/tests/student_exams.rs`;
//! matriks peran di `tests/authz`.

use std::time::Duration;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::device_requests::{Room, room};
use crate::question_packages::call;
use crate::realtime::{open, wait_subscribers};
use crate::student_exams::{STUDENT_EXAMS, assert_code, put_answer, submit};
use crate::support::{A, Reply};
use crate::ws_client::WsClient;

impl Room {
    async fn act(&self, participant: &str, action: &str, body: Option<Value>) -> Reply {
        let path = format!("/exams/{}/participants/{participant}/{action}", self.exam);
        let to = (Method::POST, path.as_str());
        self.staff(0, &self.users.operator, to, None, body).await
    }

    async fn violates(&self) -> Reply {
        let path = format!("{STUDENT_EXAMS}/{}/violations", self.exam);
        let body = json!({
            "client_event_id": Uuid::now_v7().to_string(),
            "type": "tab_hidden",
            "occurred_at": "2026-12-01T08:15:02.120Z",
        });
        call(self.env(), Method::POST, &path, &self.student, Some(body)).await
    }

    async fn essay(&self) -> String {
        let path = format!("{STUDENT_EXAMS}/{}/paper", self.exam);
        let paper = call(self.env(), Method::GET, &path, &self.student, None).await;
        paper.body["questions"][0]["id"]
            .as_str()
            .expect("soal")
            .to_owned()
    }

    async fn writes(&self, question: &str, version: i64) -> Reply {
        let body = json!({ "version": version, "value": "Jawaban.", "doubtful": false });
        put_answer(self.env(), &self.student, &self.exam, question, body).await
    }

    async fn submits(&self) {
        let key = Uuid::now_v7().to_string();
        let reply = submit(self.env(), &self.student, &self.exam, Some(&key)).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    /// (status, strike) di Live Monitoring.
    async fn monitored(&self) -> (Value, Value) {
        let row = self.monitor("").await.body["participants"][0].clone();
        (row["status"].clone(), row["strikes"].clone())
    }
}

/// Event berikutnya untuk siswa.
async fn told(ws: &mut WsClient, room: &Room, kind: &str, data: Value) {
    let event = ws.recv().await.json();
    assert_eq!(event["type"], kind, "{event}");
    assert_eq!(event["topic"], format!("user:{}", room.student.user));
    assert_eq!(event["data"], data);
}

#[tokio::test]
async fn blokir_dibuka_lalu_siswa_menjawab_lagi_dengan_strike_nol() {
    let room = room().await;
    let env = room.env();
    room.exec("UPDATE tenant_settings SET strike_limit = 2")
        .await;
    room.exec(
        "INSERT INTO tenant_settings (tenant_id, strike_limit) SELECT id, 2 FROM tenants
         ON CONFLICT (tenant_id) DO NOTHING",
    )
    .await;
    room.start().await;
    let participant = room.participant().await;
    let question = room.essay().await;
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;

    let early = room.act(&participant, "unblock", None).await;
    assert_code(&early, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(early.body["details"]["status"], "berlangsung");
    for _ in 0..2 {
        let reply = room.violates().await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
    assert_eq!(room.monitored().await, (json!("diblokir"), json!(2)));
    let refused = room.writes(&question, 1).await;
    assert_code(&refused, StatusCode::CONFLICT, "invalid_transition");
    // Yang diblokir bukan yang sudah selesai.
    let reply = room.act(&participant, "reopen", Some(json!({}))).await;
    assert_code(&reply, StatusCode::CONFLICT, "invalid_transition");

    let reply = room.act(&participant, "unblock", None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let resumed = json!({ "participant_id": participant, "status": "berlangsung" });
    assert_eq!(reply.body, resumed);
    told(&mut ws, &room, "unblocked", json!({ "exam_id": room.exam })).await;
    assert_eq!(room.monitored().await, (json!("berlangsung"), json!(0)));
    let saved = room.writes(&question, 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let again = room.act(&participant, "unblock", None).await;
    assert_code(&again, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(ws.recv_within(Duration::from_millis(300)).await, None);

    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', v.unblocked_at IS NOT NULL, coalesce(u.role, '-'))
               FROM exam_violations v LEFT JOIN users u ON u.id = v.unblocked_by
              ORDER BY v.created_at",
        )
        .await,
        ["f|-", "t|operator"]
    );
}

#[tokio::test]
async fn ujian_dibuka_kembali_setelah_waktunya_ditambah_cukup() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let question = room.essay().await;
    let saved = room.writes(&question, 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    room.violates().await;
    room.submits().await;
    // Durasi 90 menit masih tersisa, tetapi jendela dan pengumpulannya sudah ditutup.
    room.exec(
        "UPDATE exam_session_windows
            SET starts_at = now() - interval '3 hours', ends_at = now() - interval '20 minutes'",
    )
    .await;
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;

    for minutes in [-1, 121] {
        let body = json!({ "minutes": minutes });
        let reply = room.act(&participant, "reopen", Some(body)).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(
            reply.body["details"]["fields"],
            json!([{ "field": "minutes", "code": "invalid" }])
        );
    }
    for body in [json!({}), json!({ "minutes": 20 })] {
        let reply = room.act(&participant, "reopen", Some(body)).await;
        assert_code(&reply, StatusCode::CONFLICT, "no_time_left");
        assert_eq!(reply.body["details"], json!({ "needed_minutes": 21 }));
    }
    assert_eq!(room.monitored().await, (json!("selesai"), json!(1)));

    let body = json!({ "minutes": 30 });
    let reply = room.act(&participant, "reopen", Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let resumed = json!({ "participant_id": participant, "status": "berlangsung" });
    assert_eq!(reply.body, resumed);
    let exam = &room.exam;
    told(&mut ws, &room, "reopened", json!({ "exam_id": exam })).await;
    let extension = json!({ "exam_id": exam, "minutes": 30, "reason": null });
    told(&mut ws, &room, "time_extension", extension).await;
    // Saat soketnya tersambung, ujian ini sudah tidak menerima pengumpulan (ADR-0023).
    wait_subscribers(env, &format!("t:{A}:exam:{exam}:students"), 1).await;

    assert_eq!(room.monitored().await, (json!("berlangsung"), json!(0)));
    let state = room.state().await;
    assert_eq!(state["status"], "berlangsung");
    assert_eq!(
        state["answers"].as_array().map(Vec::len),
        Some(1),
        "jawaban lama dimuat dari server: {state}"
    );
    let saved = room.writes(&question, 2).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    room.submits().await;
    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', h.event, u.role)
               FROM participant_status_history h JOIN users u ON u.id = h.actor_id
              ORDER BY h.created_at",
        )
        .await,
        [
            "start|siswa",
            "submit|siswa",
            "reopen|operator",
            "submit|siswa"
        ]
    );
    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', v.resolved_at IS NOT NULL, u.role)
               FROM exam_violations v JOIN users u ON u.id = v.resolved_by",
        )
        .await,
        ["t|operator"]
    );
}

#[tokio::test]
async fn peserta_yang_tidak_ada_ditolak() {
    let room = room().await;
    for unknown in [Uuid::now_v7().to_string(), "bukan-uuid".to_owned()] {
        for (action, body) in [("unblock", None), ("reopen", Some(json!({})))] {
            let reply = room.act(&unknown, action, body).await;
            assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
            assert_eq!(reply.body["details"]["entity"], "participant");
        }
    }
}
