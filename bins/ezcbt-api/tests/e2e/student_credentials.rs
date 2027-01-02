//! F3-11.2: password Kartu Login baru `POST /api/v1/admin/students/credentials/reset` (PRD AUTH-10;
//! Q-182) dengan PostgreSQL dan Dragonfly asli: password lama ditolak dan yang baru diterima, sesi
//! dicabut kecuali siswa yang sedang ujian, login yang berpapasan, kiriman ulang, pembatalan, kunci
//! login, cakupan kelas, dan isolasi tenant. Akses per peran diuji suite `tests/authz`. Semua data
//! sintetis.

use std::time::Duration;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Connection as _;
use uuid::Uuid;

use crate::authz::{Login, PASSWORD, login};
use crate::device_requests::{FIRST, Room, room};
use crate::realtime::{open, wait_subscribers};
use crate::student_exams::{assert_code, submit, sync_answers};
use crate::students::{aad, ciphertext, dek};
use crate::support::{A, Reply};
use crate::ws_client::Frame;

const B: &str = "0193a000-0000-7000-8000-00000000b001";
const RESET: &str = "/students/credentials/reset";

fn key() -> String {
    Uuid::now_v7().to_string()
}

/// `[processed, skipped, sessions_kept]`.
fn done(reply: &Reply) -> Value {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let body = &reply.body;
    assert_eq!(body.as_object().expect("objek").len(), 3, "{body}");
    json!([body["processed"], body["skipped"], body["sessions_kept"]])
}

impl Room {
    async fn reset_as(&self, node: usize, who: &Login, key: &str, ids: &[&str]) -> Reply {
        let body = json!({ "student_ids": ids });
        self.staff(node, who, (Method::POST, RESET), Some(key), Some(body))
            .await
    }

    pub(crate) async fn reset_password(&self, ids: &[&str]) -> Reply {
        self.reset_as(0, &self.users.operator, &key(), ids).await
    }

    /// Password di ciphertext, yang terikat pada siswanya.
    pub(crate) async fn card_password(&self, student: &str) -> String {
        let plain = dek(self.env(), A)
            .await
            .decrypt_field(&aad(A, student), &ciphertext(self.env(), student).await)
            .expect("ciphertext terikat pada siswa");
        String::from_utf8(plain.to_vec()).expect("teks")
    }

    /// `hash|ciphertext` siswa uji.
    async fn credentials(&self) -> Vec<String> {
        self.rows(
            "SELECT u.password_hash || '|' || encode(s.card_password_enc, 'hex')
               FROM users u JOIN students s ON s.user_id = u.id
              WHERE u.username = 'siswa-perangkat'",
        )
        .await
    }

    /// Guru yang menjadi operator untuk satu kelas lain saja, beserta satu siswa kelas itu.
    pub(crate) async fn other_class_operator(&self) -> (Login, String) {
        self.exec(
            "WITH kelas AS (
                 INSERT INTO classes (tenant_id, id, class_code, grade_level)
                 SELECT tenant_id, uuidv7(), 'X-2', 10 FROM users WHERE username = 'authz-guru'
                 RETURNING tenant_id, id
             ), akun AS (
                 INSERT INTO users (tenant_id, id, username, password_hash, role)
                 SELECT tenant_id, uuidv7(), 'siswa-x2', 'sintetis', 'siswa' FROM kelas
                 RETURNING id
             ), siswa AS (
                 INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
                 SELECT k.tenant_id, uuidv7(), a.id, 'Siswa X-2', k.id,
                        decode(repeat('01', 40), 'hex')
                   FROM kelas k, akun a
             )
             INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type,
                                                class_id)
             SELECT u.tenant_id, uuidv7(), u.id, r.id, 'class', k.id
               FROM kelas k
               JOIN users u ON u.tenant_id = k.tenant_id AND u.username = 'authz-guru'
               JOIN roles r ON r.tenant_id = k.tenant_id AND r.key = 'operator'",
        )
        .await;
        let inside = self
            .rows("SELECT id::text FROM students WHERE name = 'Siswa X-2'")
            .await
            .remove(0);
        let guru = login(self.env(), &self.users.guru.user, "authz-guru").await;
        (guru, inside)
    }

    /// Siswa tenant B.
    pub(crate) async fn foreign_student(&self) -> String {
        let env = self.env();
        let account = env.add_user(B, "siswa-b", PASSWORD, "active").await;
        sqlx::query_scalar(
            "WITH kelas AS (
                 INSERT INTO classes (tenant_id, id, class_code, grade_level)
                 VALUES ($1::uuid, uuidv7(), 'X-1', 10) RETURNING id
             )
             INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
             SELECT $1::uuid, uuidv7(), $2::uuid, 'Siswa B', id, decode(repeat('01', 40), 'hex')
               FROM kelas
             RETURNING id::text",
        )
        .bind(B)
        .bind(account)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("siswa B")
    }

    async fn reset_audits(&self) -> Vec<String> {
        self.rows(
            "SELECT concat_ws('|', actor_id, resource_type, resource_id) FROM audit_logs
              WHERE action = 'credentials:reset' AND ip IS NOT NULL ORDER BY resource_id",
        )
        .await
    }

    async fn rejects(&self, password: &str) {
        let reply = self.login(0, FIRST, json!({ "password": password })).await;
        assert_code(&reply, StatusCode::UNAUTHORIZED, "invalid_credentials");
    }

    /// Menunggu sampai `count` transaksi tertahan kunci baris.
    async fn blocked(&self, count: usize) {
        tokio::time::timeout(Duration::from_secs(20), async {
            while self
                .rows(
                    "SELECT pid::text FROM pg_stat_activity
                      WHERE usename = 'ezcbt_app' AND wait_event_type = 'Lock'",
                )
                .await
                .len()
                < count
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("transaksi menunggu kunci");
    }
}

#[tokio::test]
async fn password_baru_berlaku_dan_siswa_dikeluarkan_dari_perangkatnya() {
    let room = room().await;
    let env = room.env();
    let student = room.student_id().await;
    let missing = Uuid::now_v7().to_string();
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;
    room.connected(FIRST).await;

    let reply = room.reset_password(&[&missing, &student, &student]).await;
    assert_eq!(
        done(&reply),
        json!([[student], [{ "id": missing, "reason": "not_found" }], []])
    );
    assert_eq!(ws.recv().await.json()["type"], "force_logout");
    assert_eq!(ws.recv().await, Frame::Close(Some(1000)));
    assert_code(
        &room.paper().await,
        StatusCode::UNAUTHORIZED,
        "session_revoked",
    );
    assert!(room.active_devices().await.is_empty());

    // Hash login dan ciphertext memuat password yang sama; perangkat lain langsung boleh masuk.
    let password = room.card_password(&student).await;
    assert_ne!(password, PASSWORD);
    assert!(!reply.body.to_string().contains(&password));
    room.rejects(PASSWORD).await;
    room.enters("hp", json!({ "password": password })).await;
    assert_eq!(room.active_devices().await, ["hp"]);

    assert_eq!(
        room.reset_audits().await,
        [format!("{}|student|{student}", room.users.operator.user)]
    );
    let logged = room
        .rows("SELECT to_jsonb(a)::text FROM audit_logs a WHERE action = 'credentials:reset'")
        .await;
    assert!(!logged[0].contains(&password));
}

#[tokio::test]
async fn siswa_yang_sedang_ujian_tetap_mengerjakan() {
    let room = room().await;
    let student = room.student_id().await;
    room.start().await;
    let paper = room.paper().await;
    let question = paper.body["questions"][0]["id"].as_str().expect("soal");
    let save = async |version: i64| {
        let answers = json!([{ "question_id": question, "version": version, "value": "Jawaban." }]);
        sync_answers(room.env(), &room.student, &room.exam, answers).await
    };

    for (version, status) in [(1, "berlangsung"), (2, "diblokir")] {
        if status == "diblokir" {
            room.exec("UPDATE exam_participants SET status = 'diblokir'")
                .await;
        }
        let reply = room.reset_password(&[&student]).await;
        assert_eq!(done(&reply), json!([[student], [], [student]]), "{status}");
        assert_eq!(room.active_devices().await, [FIRST], "{status}");
        if status == "berlangsung" {
            let saved = save(version).await;
            assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
        }
        room.rejects(PASSWORD).await;
    }
    room.exec("UPDATE exam_participants SET status = 'berlangsung'")
        .await;

    // Waktu pengumpulan sudah lewat: bukan lagi sedang ujian.
    room.exec(
        "UPDATE exam_session_windows
            SET starts_at = now() - interval '2 hours', ends_at = now() - interval '16 minutes'",
    )
    .await;
    let reply = room.reset_password(&[&student]).await;
    assert_eq!(done(&reply), json!([[student], [], []]));
    assert!(room.active_devices().await.is_empty());
}

#[tokio::test]
async fn siswa_yang_sudah_mengumpulkan_dikeluarkan() {
    let room = room().await;
    let student = room.student_id().await;
    room.start().await;
    let sent = submit(room.env(), &room.student, &room.exam, Some(&key())).await;
    assert_eq!(sent.status, StatusCode::OK, "{}", sent.body);
    let reply = room.reset_password(&[&student]).await;
    assert_eq!(done(&reply), json!([[student], [], []]));
    assert!(room.active_devices().await.is_empty());
}

/// Password lama sudah dicocokkan tepat sebelum diganti; loginnya baru membuat sesi sesudahnya.
#[tokio::test]
async fn login_yang_berpapasan_dengan_penggantian_tidak_mendapat_sesi() {
    let room = room().await;
    let student = room.student_id().await;
    let mut blocker = room.env().superuser().await;
    let mut tx = blocker.begin().await.expect("transaksi");
    sqlx::query("SELECT 1 FROM users WHERE id = $1::uuid FOR UPDATE")
        .bind(&room.student.user)
        .execute(&mut *tx)
        .await
        .expect("kunci");

    let ids = [student.as_str()];
    let (reset, late, ()) = tokio::join!(
        room.reset_password(&ids),
        async {
            room.blocked(1).await;
            room.login(1, FIRST, json!({})).await
        },
        async {
            room.blocked(2).await;
            tx.commit().await.expect("lepas kunci");
        }
    );
    assert_eq!(done(&reset), json!([[student], [], []]));
    assert_code(&late, StatusCode::UNAUTHORIZED, "invalid_credentials");
    assert!(room.active_devices().await.is_empty());
}

#[tokio::test]
async fn kiriman_kembar_mengganti_sekali() {
    let room = room().await;
    let student = room.student_id().await;
    let key = key();
    let operator = &room.users.operator;
    let ids = [student.as_str()];
    let (one, two) = tokio::join!(
        room.reset_as(0, operator, &key, &ids),
        room.reset_as(1, operator, &key, &ids)
    );
    assert_eq!(done(&one), json!([[student], [], []]));
    assert_eq!(one.body, two.body);
    let stored = room.credentials().await;
    let again = room.reset_as(2, operator, &key, &ids).await;
    assert_eq!(again.body, one.body);
    assert_eq!(room.credentials().await, stored);
    assert_eq!(room.reset_audits().await.len(), 1);

    let other = Uuid::now_v7().to_string();
    let conflict = room.reset_as(0, operator, &key, &[&other]).await;
    assert_code(&conflict, StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(room.credentials().await, stored);
}

#[tokio::test]
async fn kunci_login_tidak_ikut_terbuka() {
    let room = room().await;
    let student = room.student_id().await;
    for _ in 0..5 {
        room.rejects("salah").await;
    }
    done(&room.reset_password(&[&student]).await);
    let password = room.card_password(&student).await;
    room.refused(FIRST, json!({ "password": password }), "account_locked")
        .await;
}

/// Sesi yang harus dicabut tidak dapat dilepas: tidak ada yang berubah, dan kuncinya belum terpakai.
#[tokio::test]
async fn dragonfly_mati_membatalkan_semuanya() {
    let room = room().await;
    let student = room.student_id().await;
    let stored = room.credentials().await;
    room.env()
        .dragonfly
        .stop()
        .await
        .expect("hentikan dragonfly");
    let reply = tokio::time::timeout(Duration::from_secs(60), room.reset_password(&[&student]))
        .await
        .expect("request tidak menggantung");
    assert!(reply.status.is_server_error(), "{}", reply.body);
    assert_eq!(room.credentials().await, stored);
    assert_eq!(room.active_devices().await, [FIRST]);
    assert!(room.reset_audits().await.is_empty());
    assert!(
        room.rows("SELECT key::text FROM idempotency_keys WHERE route LIKE '%credentials/reset'")
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn cakupan_kelas_dan_tenant_lain() {
    let room = room().await;
    let student = room.student_id().await;
    let (guru, inside) = room.other_class_operator().await;
    let reply = room.reset_as(0, &guru, &key(), &[&student, &inside]).await;
    assert_eq!(
        done(&reply),
        json!([[inside], [{ "id": student, "reason": "forbidden" }], []])
    );

    // Siswa tenant B tidak terlihat dari A dan tidak berubah.
    let foreign = room.foreign_student().await;
    let reply = room.reset_password(&[&foreign]).await;
    assert_eq!(
        done(&reply),
        json!([[], [{ "id": foreign, "reason": "not_found" }], []])
    );
    assert_eq!(
        room.rows("SELECT encode(card_password_enc, 'hex') FROM students WHERE name = 'Siswa B'")
            .await,
        ["01".repeat(40)]
    );
}

#[tokio::test]
async fn kunci_idempoten_dan_pilihan_siswa_wajib() {
    let room = room().await;
    let student = room.student_id().await;
    let operator = &room.users.operator;
    let to = || (Method::POST, RESET);
    let body = json!({ "student_ids": [student] });
    let missing = room.staff(0, operator, to(), None, Some(body)).await;
    let empty = room.reset_password(&[]).await;
    for (reply, field) in [(&missing, "Idempotency-Key"), (&empty, "student_ids")] {
        assert_eq!(reply.body["code"], "validation_failed", "{}", reply.body);
        assert_eq!(
            reply.body["details"]["fields"],
            json!([{ "field": field, "code": "required" }])
        );
    }
}
