//! F2-02.1: `GET /admin/exams/{id}/participants` (PRD PRC-01, 9; Q-161 opsi a, ADR-0025) dari siswa
//! masuk sampai mengumpulkan, dilihat pengawas di node lain. Isi daftar, saringan, dan hitungannya
//! diuji rinci di `crates/infrastructure/tests/monitoring.rs`; matriks peran di `tests/authz`.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::device_requests::{FIRST, Room, room};
use crate::question_packages::call;
use crate::student_exams::{STUDENT_EXAMS, put_answer, submit};
use crate::support::Reply;

impl Room {
    pub(crate) async fn monitor(&self, query: &str) -> Reply {
        let path = format!("/exams/{}/participants{query}", self.exam);
        self.staff(2, &self.users.operator, (Method::GET, &path), None, None)
            .await
    }

    /// Satu-satunya peserta, setelah memastikan kartu statusnya sesuai.
    async fn only(&self, status: &str) -> Value {
        let reply = self.monitor("").await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        let mut summary = json!({
            "total": 1, "terjadwal": 0, "sudah_login": 0, "berlangsung": 0, "diblokir": 0,
            "selesai": 0,
        });
        summary[status] = json!(1);
        assert_eq!(reply.body["summary"], summary);
        assert_eq!(reply.body["strike_limit"], 5);
        assert_eq!(reply.body["presence_available"], true);
        assert!(reply.body["server_now"].is_string());
        let rows = reply.body["participants"].as_array().expect("daftar");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["status"], status, "{}", rows[0]);
        rows[0].clone()
    }

    pub(crate) async fn state(&self) -> Value {
        let path = format!("{STUDENT_EXAMS}/{}/state", self.exam);
        let reply = call(self.env(), Method::GET, &path, &self.student, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }
}

#[tokio::test]
async fn peserta_terpantau_dari_masuk_sampai_mengumpulkan() {
    let room = room().await;
    room.disconnected().await;
    let row = room.only("terjadwal").await;
    assert_eq!(row["participant_id"], Value::Null);
    assert_eq!(row["online"], false);
    assert_eq!(row["name"], "Siswa Sintetis");
    assert_eq!(row["username"], "siswa-perangkat");
    assert_eq!(row["class_name"], "X-1");
    assert_eq!(row["session_slot_name"], "Sesi 1");
    assert_eq!(
        (&row["room_name"], &row["nisn"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&row["answered"], &row["question_count"]),
        (&json!(0), &json!(2))
    );
    assert_eq!(
        (&row["started_at"], &row["deadline"]),
        (&Value::Null, &Value::Null)
    );

    room.connected(FIRST).await;
    assert_eq!(room.only("sudah_login").await["online"], true);

    // Tenggat pengawas sama dengan layar siswa, juga bila keterlambatannya memotong waktu.
    room.start().await;
    let row = room.only("berlangsung").await;
    assert!(row["participant_id"].is_string() && row["started_at"].is_string());
    let normal = room.state().await["deadline"].clone();
    assert!(normal.is_string());
    assert_eq!(row["deadline"], normal);
    room.exec("UPDATE exams SET late_cut = true").await;
    let cut = room.state().await["deadline"].clone();
    assert_ne!(cut, normal);
    assert_eq!(room.only("berlangsung").await["deadline"], cut);

    let question = room
        .rows("SELECT question_id::text FROM participant_question_orders ORDER BY position")
        .await[0]
        .clone();
    let reply = put_answer(
        room.env(),
        &room.student,
        &room.exam,
        &question,
        json!({ "value": "Jawaban uraian.", "doubtful": true, "version": 1 }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let row = room.only("berlangsung").await;
    assert_eq!((&row["answered"], &row["doubtful"]), (&json!(1), &json!(1)));

    let key = Uuid::now_v7().to_string();
    let reply = submit(room.env(), &room.student, &room.exam, Some(&key)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let row = room.only("selesai").await;
    assert!(row["finished_at"].is_string());
    assert_eq!(
        (&row["deadline"], &row["answered"]),
        (&Value::Null, &json!(1))
    );
}

#[tokio::test]
async fn saringan_divalidasi_dan_ujian_lain_tidak_terlihat() {
    let room = room().await;
    let reply = room.monitor("?status=diblokir&q=sintetis").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["participants"], json!([]));
    assert_eq!(reply.body["summary"]["total"], 1);
    // Saringan kosong sama dengan tanpa saringan.
    let reply = room.monitor("?status=&class_id=&q=").await;
    assert_eq!(reply.body["participants"].as_array().map(Vec::len), Some(1));

    let long = "x".repeat(101);
    let reply = room
        .monitor(&format!("?status=hadir&class_id=X-1&q={long}"))
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.body["details"]["fields"],
        json!([
            { "field": "q", "code": "invalid" },
            { "field": "class_id", "code": "invalid" },
            { "field": "status", "code": "invalid" },
        ])
    );

    // Guru pembuat ujian tanpa penugasan pengawas ditolak; ujian yang tidak ada 404.
    let path = format!("/exams/{}/participants", room.exam);
    let reply = room
        .staff(0, &room.users.guru, (Method::GET, &path), None, None)
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.body["details"]["permission"], "exams:monitor");
    for unknown in [Uuid::now_v7().to_string(), "bukan-uuid".to_owned()] {
        let path = format!("/exams/{unknown}/participants");
        let reply = room
            .staff(0, &room.users.operator, (Method::GET, &path), None, None)
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.body["details"]["entity"], "exam");
    }
}
