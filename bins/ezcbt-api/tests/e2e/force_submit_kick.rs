//! F2-03.4: *Paksa Kumpul* dan *Keluarkan* (PRD PRC-07, PRC-08, PRC-12, STU-06, 7.3; Q-168 opsi a,
//! ADR-0031) dari pengawas sampai soket siswa di node lain. Nilai, balapan dengan submit, dan batas
//! kelonggaran 5 detik diuji di `crates/infrastructure/tests/student_exams.rs`; matriks peran di
//! `tests/authz`.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::login;
use crate::device_requests::{Room, room};
use crate::question_packages::call;
use crate::realtime::{open, wait_subscribers};
use crate::student_exams::{STUDENT_EXAMS, assert_code, start, submit, sync_answers};
use crate::support::{A, Reply};
use crate::ws_client::Frame;

impl Room {
    async fn close(&self, participant: &str, action: &str) -> Reply {
        let path = format!("/exams/{}/participants/{participant}/{action}", self.exam);
        let to = (Method::POST, path.as_str());
        self.staff(0, &self.users.operator, to, None, None).await
    }

    pub(crate) async fn paper(&self) -> Reply {
        let path = format!("{STUDENT_EXAMS}/{}/paper", self.exam);
        call(self.env(), Method::GET, &path, &self.student, None).await
    }

    async fn sync(&self, question: &str, version: i64) -> Reply {
        let answers = json!([{ "question_id": question, "version": version, "value": "Jawaban." }]);
        sync_answers(self.env(), &self.student, &self.exam, answers).await
    }

    async fn status(&self) -> Value {
        self.monitor("").await.body["participants"][0]["status"].clone()
    }
}

fn first_question(paper: &Reply) -> String {
    assert_eq!(paper.status, StatusCode::OK, "{}", paper.body);
    paper.body["questions"][0]["id"]
        .as_str()
        .expect("soal")
        .to_owned()
}

fn not_running(reply: &Reply, status: &str) {
    assert_code(reply, StatusCode::CONFLICT, "invalid_transition");
    assert_eq!(reply.body["details"]["status"], status);
}

#[tokio::test]
async fn paksa_kumpul_menutup_ujian_siswa_sekali() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let question = first_question(&room.paper().await);
    let saved = room.sync(&question, 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;

    let reply = room.close(&participant, "force-submit").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body,
        json!({ "participant_id": participant, "status": "selesai" })
    );
    let event = ws.recv().await.json();
    assert_eq!(event["type"], "force_submitted", "{event}");
    assert_eq!(event["topic"], format!("user:{}", room.student.user));
    assert_eq!(
        event["data"],
        json!({ "exam_id": room.exam, "reason": null })
    );
    assert_eq!(room.status().await, "selesai");

    not_running(&room.sync(&question, 2).await, "selesai");
    let key = Uuid::now_v7().to_string();
    let late = submit(env, &room.student, &room.exam, Some(&key)).await;
    not_running(&late, "selesai");
    for action in ["force-submit", "kick"] {
        not_running(&room.close(&participant, action).await, "selesai");
    }
    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', f.actor_type, u.role, f.previous_status)
               FROM exam_force_submits f JOIN users u ON u.id = f.actor_id",
        )
        .await,
        ["staff|operator|berlangsung"]
    );
    // Izin sensitif: setiap pemakaian yang diizinkan tercatat (PRD 3.3).
    assert_eq!(
        room.rows(
            "SELECT DISTINCT concat_ws('|', decision, resource_type) FROM authz_decision_logs
              WHERE action LIKE '%force_submit%'",
        )
        .await
        .len(),
        1
    );
}

#[tokio::test]
async fn siswa_dikeluarkan_mengirim_jawaban_terakhir_lalu_melanjutkan() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let question = first_question(&room.paper().await);
    let deadline = room.state().await["deadline"].clone();
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;

    let reply = room.close(&participant, "kick").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body,
        json!({ "participant_id": participant, "status": "terjadwal" })
    );
    // Perangkat lama: jawaban yang tertunda diterima, selain itu ditolak.
    let last = room.sync(&question, 1).await;
    assert_eq!(last.status, StatusCode::OK, "{}", last.body);
    let paper = room.paper().await;
    assert_code(&paper, StatusCode::UNAUTHORIZED, "session_revoked");
    let event = ws.recv().await.json();
    assert_eq!(event["type"], "kick", "{event}");
    assert_eq!(event["data"], json!({ "exam_id": room.exam }));
    assert_eq!(ws.recv().await.json()["type"], "force_logout");
    assert_eq!(ws.recv().await, Frame::Close(Some(1000)));
    assert_eq!(room.status().await, "terjadwal");
    for action in ["force-submit", "kick"] {
        not_running(&room.close(&participant, action).await, "terjadwal");
    }

    // Perangkat lain boleh masuk tanpa izin; ujian dilanjutkan dengan waktu yang terus berjalan.
    room.enters("hp", json!({})).await;
    let again = login(env, &room.student.user, "siswa-perangkat").await;
    let token = room.rows("SELECT token FROM exams").await.remove(0);
    let reply = start(env, &again, &room.exam, &token).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let path = format!("{STUDENT_EXAMS}/{}/state", room.exam);
    let state = call(env, Method::GET, &path, &again, None).await.body;
    assert_eq!(state["deadline"], deadline);
    assert_eq!(state["answers"][0]["value"], "Jawaban.", "{state}");
}

#[tokio::test]
async fn paksa_kumpul_dan_keluarkan_menolak_peserta_yang_tidak_ada() {
    let room = room().await;
    for unknown in [Uuid::now_v7().to_string(), "bukan-uuid".to_owned()] {
        for action in ["force-submit", "kick"] {
            let reply = room.close(&unknown, action).await;
            assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
            assert_eq!(reply.body["details"]["entity"], "participant");
        }
    }
}
