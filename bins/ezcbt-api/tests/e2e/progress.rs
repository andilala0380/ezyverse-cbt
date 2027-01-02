//! F2-01.2: progres jawaban sampai ke layar pengawas di node lain (PRD 7.3, 7.4; BE §11.5; Q-162
//! opsi a, ADR-0026). Batas 2 detik dan 1 detik diuji dengan jam tiruan di `crates/api/src/progress.rs`
//! dan `crates/api/src/ws/hub.rs`.

use std::time::Duration;

use axum::http::{Method, StatusCode};
use fred::interfaces::KeysInterface as _;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::device_requests::{Room, room};
use crate::question_packages::call;
use crate::realtime::{open, wait_subscribers};
use crate::student_exams::{STUDENT_EXAMS, put_answer};
use crate::support::A;

impl Room {
    async fn answer(&self, question: &str, version: i64, value: Value, doubtful: bool) -> Value {
        let reply = put_answer(
            self.env(),
            &self.student,
            &self.exam,
            question,
            json!({ "value": value, "doubtful": doubtful, "version": version }),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn questions(&self) -> Vec<String> {
        self.rows("SELECT question_id::text FROM participant_question_orders ORDER BY position")
            .await
    }

    /// `seq` terakhir kanal staf ujian ini.
    async fn seq(&self) -> Option<i64> {
        let key = format!("t:{A}:seq:exam:{}:staff", self.exam);
        self.env().redis.get(key).await.expect("seq")
    }
}

#[tokio::test]
async fn progres_sampai_ke_pengawas_tanpa_menaikkan_seq() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let questions = room.questions().await;
    let topic = format!("exam:{}:staff", room.exam);
    let mut staff = open(env, 1, &room.users.operator.access).await;
    staff
        .send_json(json!({ "type": "subscribe", "topic": topic }))
        .await;
    assert_eq!(staff.recv().await.json()["type"], "subscribed");
    wait_subscribers(env, &format!("t:{A}:{topic}"), 1).await;
    let seq = room.seq().await;

    room.answer(&questions[0], 1, json!("Jawaban uraian."), true)
        .await;
    room.answer(&questions[1], 1, json!("Jawaban lain."), false)
        .await;
    // Bila kedua jawaban jatuh di dua pengiriman, batch pertama baru memuat satu jawaban.
    let row = loop {
        let batch = staff.recv().await.json();
        assert_eq!(batch["type"], "progress_batch", "{batch}");
        assert_eq!(batch["topic"], topic);
        assert_eq!(batch["tenant_id"], A);
        assert_eq!(batch["seq"], Value::Null);
        assert_eq!(batch["data"]["exam_id"], room.exam);
        let rows = batch["data"]["participants"].as_array().expect("peserta");
        assert_eq!(rows.len(), 1);
        if rows[0]["answered"] == 2 {
            break rows[0].clone();
        }
    };

    // Angkanya sama dengan daftar peserta yang dimuat ulang.
    let path = format!("/api/v1/admin/exams/{}/participants", room.exam);
    let list = call(env, Method::GET, &path, &room.users.operator, None).await;
    let listed = &list.body["participants"][0];
    for field in ["participant_id", "student_id", "answered", "doubtful"] {
        assert_eq!(row[field], listed[field], "{field}");
    }

    // Jawaban kedua yang tersimpan saat progres sedang dihitung sudah ikut terhitung, lalu pesertanya
    // dikirim sekali lagi dengan angka yang sama.
    let quiet = Duration::from_millis(3_500);
    if let Some(again) = staff.recv_within(quiet).await {
        assert_eq!(again.json()["data"]["participants"], json!([row]));
    }

    // Versi lama tidak mengubah apa pun, jadi tidak dikirim.
    let stale = room
        .answer(&questions[0], 1, json!("Terlambat."), false)
        .await;
    assert_eq!(stale["applied"], false);
    assert_eq!(staff.recv_within(quiet).await, None);
    // Mengosongkan jawaban mengurangi angkanya.
    room.answer(&questions[1], 2, Value::Null, false).await;
    let batch = staff.recv().await.json();
    let row = &batch["data"]["participants"][0];
    assert_eq!((&row["answered"], &row["doubtful"]), (&json!(1), &json!(1)));

    // `seq` hanya naik oleh event lain, sehingga klien tidak melihat celah.
    assert_eq!(room.seq().await, seq);
    let violation = json!({
        "client_event_id": Uuid::now_v7().to_string(),
        "type": "tab_hidden",
        "occurred_at": "2026-12-01T08:15:02.120Z",
    });
    let path = format!("{STUDENT_EXAMS}/{}/violations", room.exam);
    let reply = call(env, Method::POST, &path, &room.student, Some(violation)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    loop {
        let event = staff.recv().await.json();
        if event["topic"] == topic {
            assert_eq!(event["type"], "violation");
            // Cukup untuk kartu di halaman staf mana pun (ADR-0033).
            let data = &event["data"];
            assert_eq!(data["student_name"], "Siswa Sintetis");
            assert_eq!(data["class_name"], "X-1");
            assert_eq!(data["exam_title"], "PSAT perangkat");
            assert_eq!(data["blocked"], false);
            assert_eq!(event["seq"], seq.unwrap_or_default() + 1);
            break;
        }
    }
}

#[tokio::test]
async fn simpan_jawaban_tetap_berhasil_saat_dragonfly_mati() {
    let room = room().await;
    room.start().await;
    let questions = room.questions().await;
    room.env()
        .dragonfly
        .stop()
        .await
        .expect("hentikan dragonfly");
    let saved = room
        .answer(&questions[0], 1, json!("Jawaban uraian."), false)
        .await;
    assert_eq!(saved["applied"], true);
    // Pengiriman progres yang gagal tidak mengganggu jawaban berikutnya.
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    room.answer(&questions[0], 2, json!("Diperbaiki."), false)
        .await;
    assert_eq!(
        room.rows("SELECT value #>> '{}' FROM answers").await,
        ["Diperbaiki."]
    );
}
