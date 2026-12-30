//! F2-04.1: *Buka Semua Blokir* dan *Paksa Kumpul* massal (PRD PRC-05, PRC-07, 9; Q-170 opsi a) dari
//! pengawas sampai soket siswa di node lain. Satu peserta yang gagal dan tindakan bersamaan diuji di
//! `crates/infrastructure/tests/student_exams.rs`; matriks peran di `tests/authz`.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, login};
use crate::device_requests::{Room, room};
use crate::exams::slot;
use crate::realtime::{open, wait_subscribers};
use crate::student_exams::{assert_code, student};
use crate::support::{A, Reply};

impl Room {
    async fn bulk(&self, who: &Login, action: &str, key: Option<&str>, body: Value) -> Reply {
        let path = format!("/exams/{}/participants/{action}", self.exam);
        self.staff(0, who, (Method::POST, &path), key, Some(body))
            .await
    }

    /// Peserta kedua di sesi lain, langsung berstatus `status`.
    async fn second(&self, status: &str) -> String {
        let env = self.env();
        let class = self.rows("SELECT id::text FROM classes").await.remove(0);
        let sesi = slot(env, &self.users.admin, "Sesi 2").await;
        student(env, "siswa-kedua", &class, &sesi).await;
        sqlx::query_scalar(
            "INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status, started_at)
             SELECT s.tenant_id, gen_random_uuid(), $1::uuid, s.id, $2,
                    CASE WHEN $2 <> 'terjadwal' THEN now() END
               FROM students s JOIN users u ON u.id = s.user_id
              WHERE u.username = 'siswa-kedua'
             RETURNING id::text",
        )
        .bind(&self.exam)
        .bind(status)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("peserta kedua")
    }

    async fn statuses(&self) -> Vec<String> {
        self.rows(
            "SELECT concat_ws('|', u.username, p.status)
               FROM exam_participants p
               JOIN students s ON s.id = p.student_id JOIN users u ON u.id = s.user_id
              ORDER BY u.username",
        )
        .await
    }
}

#[tokio::test]
async fn paksa_kumpul_massal_sampai_ke_siswa_dan_kiriman_ulang_memberi_hasil_yang_sama() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let waiting = room.second("terjadwal").await;
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;

    let operator = &room.users.operator;
    let key = Uuid::now_v7().to_string();
    let chosen = json!({ "participant_ids": [waiting, participant] });
    let first = room
        .bulk(operator, "force-submit-all", Some(&key), chosen.clone())
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(
        first.body,
        json!({
            "processed": [participant],
            "skipped": [{ "id": waiting, "reason": "not_running" }],
        })
    );
    let event = ws.recv().await.json();
    assert_eq!(event["type"], "force_submitted", "{event}");
    assert_eq!(
        event["data"],
        json!({ "exam_id": room.exam, "reason": null })
    );
    let after = ["siswa-kedua|terjadwal", "siswa-perangkat|selesai"];
    assert_eq!(room.statuses().await, after);

    let again = room
        .bulk(operator, "force-submit-all", Some(&key), chosen)
        .await;
    assert_eq!((again.status, again.body), (StatusCode::OK, first.body));
    // Kunci yang sama untuk pilihan atau aksi lain.
    let fewer = json!({ "participant_ids": [participant] });
    for action in ["force-submit-all", "unblock-all"] {
        let reply = room.bulk(operator, action, Some(&key), fewer.clone()).await;
        assert_code(&reply, StatusCode::CONFLICT, "idempotency_conflict");
    }
    let key = Uuid::now_v7().to_string();
    let late = room
        .bulk(operator, "force-submit-all", Some(&key), fewer)
        .await;
    assert_eq!(
        late.body,
        json!({
            "processed": [],
            "skipped": [{ "id": participant, "reason": "finished" }],
        })
    );
    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', f.actor_type, u.role, f.previous_status)
               FROM exam_force_submits f JOIN users u ON u.id = f.actor_id",
        )
        .await,
        ["staff|operator|berlangsung"]
    );
}

#[tokio::test]
async fn buka_semua_blokir_melewati_peserta_di_luar_penugasan_dan_isi_diperiksa() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    let elsewhere = room.second("diblokir").await;
    room.exec("UPDATE exam_participants SET status = 'diblokir'")
        .await;
    // Proktor yang hanya ditugaskan di sesi peserta pertama.
    room.exec(
        "INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, exam_id, session_slot_id)
         SELECT u.tenant_id, gen_random_uuid(), u.id, r.id, 'exam_session', w.exam_id,
                w.session_slot_id
           FROM users u
           JOIN roles r ON r.tenant_id = u.tenant_id AND r.key = 'proktor'
           JOIN exam_session_windows w ON w.tenant_id = u.tenant_id
          WHERE u.username = 'authz-guru'",
    )
    .await;
    let guru = login(env, &room.users.guru.user, "authz-guru").await;
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;

    let key = || Uuid::now_v7().to_string();
    let both = json!({ "participant_ids": [participant, elsewhere] });
    let reply = room
        .bulk(&guru, "unblock-all", Some(&key()), both.clone())
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body,
        json!({
            "processed": [participant],
            "skipped": [{ "id": elsewhere, "reason": "forbidden" }],
        })
    );
    let event = ws.recv().await.json();
    assert_eq!(event["type"], "unblocked", "{event}");
    let after = ["siswa-kedua|diblokir", "siswa-perangkat|berlangsung"];
    assert_eq!(room.statuses().await, after);

    let operator = &room.users.operator;
    let reply = room
        .bulk(operator, "unblock-all", Some(&key()), both.clone())
        .await;
    assert_eq!(
        reply.body,
        json!({
            "processed": [elsewhere],
            "skipped": [{ "id": participant, "reason": "not_blocked" }],
        })
    );

    let fields = |reply: &Reply| reply.body["details"]["fields"].clone();
    let missing = room.bulk(operator, "unblock-all", None, both).await;
    assert_eq!(
        fields(&missing),
        json!([{ "field": "Idempotency-Key", "code": "required" }])
    );
    for (body, code) in [
        (json!({}), "required"),
        (json!({ "participant_ids": ["bukan-uuid"] }), "invalid"),
    ] {
        let reply = room
            .bulk(operator, "force-submit-all", Some(&key()), body)
            .await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(
            fields(&reply),
            json!([{ "field": "participant_ids", "code": code }])
        );
    }
}
