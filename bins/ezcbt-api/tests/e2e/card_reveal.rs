//! F3-06.3: membuka password Kartu Login `POST /api/v1/admin/students/credentials/reveal` (PRD
//! ADM-01; BE §8.6; Q-183) dengan PostgreSQL dan Dragonfly asli. Penolakan saat impersonasi diuji di
//! `platform.rs` dan akses per peran di suite `tests/authz`. Semua data sintetis.

use axum::http::header::CACHE_CONTROL;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::Login;
use crate::device_requests::{Room, room};
use crate::support::Reply;

const REVEAL: &str = "/students/credentials/reveal";

impl Room {
    async fn reveal_as(&self, who: &Login, ids: &[&str]) -> Reply {
        let body = json!({ "student_ids": ids });
        self.staff(0, who, (Method::POST, REVEAL), None, Some(body))
            .await
    }

    async fn reveal(&self, ids: &[&str]) -> Reply {
        self.reveal_as(&self.users.operator, ids).await
    }

    /// Kelas siswa `name`.
    async fn class_of(&self, name: &str) -> String {
        sqlx::query_scalar("SELECT class_id::text FROM students WHERE name = $1")
            .bind(name)
            .fetch_one(&mut self.env().superuser().await)
            .await
            .expect("kelas")
    }

    /// `pelaku|sumber daya|ID|detail` setiap pembukaan, urut waktu.
    async fn reveal_audits(&self) -> Vec<String> {
        self.rows(
            "SELECT concat_ws('|', actor_id, resource_type, resource_id, details) FROM audit_logs
              WHERE action = 'credentials:decrypt' AND ip IS NOT NULL ORDER BY created_at, id",
        )
        .await
    }
}

/// `[credentials, skipped]` dari jawaban yang tidak boleh disimpan cache.
fn opened(reply: &Reply) -> Value {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.headers[CACHE_CONTROL], "no-store");
    let body = &reply.body;
    assert_eq!(body.as_object().expect("objek").len(), 2, "{body}");
    json!([body["credentials"], body["skipped"]])
}

#[tokio::test]
async fn password_yang_dibuka_dipakai_login_dan_mengikuti_penggantian() {
    let room = room().await;
    let student = room.student_id().await;
    let class = room.class_of("Siswa Sintetis").await;
    let missing = Uuid::now_v7().to_string();
    let mut seen = Vec::new();
    for device in ["hp", "tablet"] {
        room.reset_password(&[&student]).await;
        let reply = room.reveal(&[&missing, &student, &student]).await;
        let password = room.card_password(&student).await;
        assert_eq!(
            opened(&reply),
            json!([
                [{ "student_id": student, "password": password }],
                [{ "id": missing, "reason": "not_found" }]
            ])
        );
        room.enters(device, json!({ "password": password })).await;
        seen.push(password);
    }
    assert_ne!(seen[0], seen[1]);

    // Satu catatan per permintaan dan kelas; passwordnya tidak ada di log mana pun di database.
    let entry = format!(
        "{}|class|{class}|{{\"students\": 1}}",
        room.users.operator.user
    );
    assert_eq!(room.reveal_audits().await, [entry.clone(), entry]);
    let logs = room
        .rows(
            "SELECT to_jsonb(a)::text FROM audit_logs a
              UNION ALL SELECT to_jsonb(d)::text FROM authz_decision_logs d",
        )
        .await;
    for password in &seen {
        assert!(logs.iter().all(|line| !line.contains(password)));
    }
    // Izin terkunci: keputusannya tercatat per siswa (PRD 3.6).
    assert!(
        room.rows(
            "SELECT DISTINCT resource_id FROM authz_decision_logs
              WHERE action = 'credentials:decrypt' AND decision = 'allow'
                AND resource_type = 'User'"
        )
        .await
        .contains(&room.student.user)
    );
}

#[tokio::test]
async fn data_rusak_tidak_menggagalkan_siswa_lain() {
    let room = room().await;
    let student = room.student_id().await;
    let (_, broken) = room.other_class_operator().await;
    room.reset_password(&[&student]).await;
    let password = room.card_password(&student).await;
    let reply = room.reveal(&[&broken, &student]).await;
    assert_eq!(
        opened(&reply),
        json!([
            [{ "student_id": student, "password": password }],
            [{ "id": broken, "reason": "unreadable" }]
        ])
    );
    // Kelas yang passwordnya tidak terbuka tidak dicatat.
    let class = room.class_of("Siswa Sintetis").await;
    let audits = room.reveal_audits().await;
    assert_eq!(audits.len(), 1);
    assert!(audits[0].contains(&class), "{audits:?}");

    // Ciphertext siswa lain yang dipindahkan juga tidak terbuka (AAD, BE §8.6).
    room.exec(
        "UPDATE students SET card_password_enc =
                (SELECT card_password_enc FROM students WHERE name = 'Siswa Sintetis')
          WHERE name = 'Siswa X-2'",
    )
    .await;
    assert_eq!(
        opened(&room.reveal(&[&broken]).await),
        json!([[], [{ "id": broken, "reason": "unreadable" }]])
    );
    assert_eq!(room.reveal_audits().await.len(), 1);
}

#[tokio::test]
async fn audit_yang_gagal_ditulis_menahan_password() {
    let room = room().await;
    let student = room.student_id().await;
    room.reset_password(&[&student]).await;
    let password = room.card_password(&student).await;
    room.exec("REVOKE INSERT ON audit_logs FROM ezcbt_app")
        .await;
    let reply = room.reveal(&[&student]).await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!reply.body.to_string().contains(&password));
    assert!(room.reveal_audits().await.is_empty());

    room.exec("GRANT INSERT ON audit_logs TO ezcbt_app").await;
    opened(&room.reveal(&[&student]).await);
    assert_eq!(room.reveal_audits().await.len(), 1);
}

#[tokio::test]
async fn cakupan_kelas_dan_tenant_lain_saat_membuka() {
    let room = room().await;
    let student = room.student_id().await;
    let (guru, inside) = room.other_class_operator().await;
    room.reset_password(&[&student, &inside]).await;
    let password = room.card_password(&inside).await;
    assert_eq!(
        opened(&room.reveal_as(&guru, &[&student, &inside]).await),
        json!([
            [{ "student_id": inside, "password": password }],
            [{ "id": student, "reason": "forbidden" }]
        ])
    );
    let foreign = room.foreign_student().await;
    assert_eq!(
        opened(&room.reveal(&[&foreign]).await),
        json!([[], [{ "id": foreign, "reason": "not_found" }]])
    );

    let empty = room.reveal(&[]).await;
    assert_eq!(empty.body["code"], "validation_failed", "{}", empty.body);
    assert_eq!(
        empty.body["details"]["fields"],
        json!([{ "field": "student_ids", "code": "required" }])
    );
}
