//! F2-09.1: cakupan pengawasan (PRD 3.3, ABAC-05; Q-177 opsi a, ADR-0034). Setiap rute pengawasan dan
//! langganan `exam:{id}:staff` dicoba di dalam dan di luar penugasan. Teks kebijakannya diuji rinci di
//! `crates/infrastructure/src/cedar/decision.rs`.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::access_manage;
use crate::authz::{Login, login};
use crate::device_requests::{Room, room};
use crate::exams::slot;
use crate::question_packages::{call, id};
use crate::realtime::open;
use crate::student_exams::at;
use crate::support::A;

/// Aksi atas satu siswa: penugasan sesi atau ruang sudah berlaku.
const PER_STUDENT: [&str; 9] = [
    "end-session",
    "extend",
    "force-submit",
    "force-submit-all",
    "kick",
    "reopen",
    "unblock",
    "unblock-all",
    "warn",
];
/// Rute atas seluruh ujian: hanya penugasan satu ujian penuh (sampai F2-09.3).
const WHOLE_EXAM: [&str; 8] = [
    "answers",
    "decide",
    "device-requests",
    "extend-all",
    "focus-indicators",
    "participants",
    "subscribe",
    "violations",
];

fn all() -> BTreeSet<&'static str> {
    PER_STUDENT.into_iter().chain(WHOLE_EXAM).collect()
}

fn per_student() -> BTreeSet<&'static str> {
    PER_STUDENT.into()
}

impl Room {
    async fn student_row(&self) -> String {
        self.rows(
            "SELECT s.id::text FROM students s JOIN users u ON u.id = s.user_id
              WHERE u.username = 'siswa-perangkat'",
        )
        .await
        .remove(0)
    }

    /// Rute pengawasan yang mengizinkan `who`; jawaban bisnis (misalnya 409) juga berarti diizinkan.
    async fn permitted(&self, who: &Login, participant: &str) -> BTreeSet<&'static str> {
        let exam = format!("/exams/{}", self.exam);
        let one = format!("{exam}/participants/{participant}");
        let post = |name, path: String, body| (name, Method::POST, path, body);
        let get = |name, path: String| (name, Method::GET, path, None);
        let chosen = || Some(json!({ "participant_ids": [participant] }));
        let routes = [
            post(
                "end-session",
                format!("/students/{}/end-session", self.student_row().await),
                None,
            ),
            get("participants", format!("{exam}/participants")),
            get("answers", format!("{one}/answers")),
            get("violations", format!("{exam}/violations")),
            get("focus-indicators", format!("{exam}/focus-indicators")),
            get("device-requests", format!("{exam}/device-requests")),
            post(
                "decide",
                format!("{exam}/device-requests/decide"),
                Some(json!({ "request_ids": [Uuid::now_v7().to_string()], "approve": true })),
            ),
            post(
                "warn",
                format!("{one}/warn"),
                Some(json!({ "message": "Kerjakan sendiri." })),
            ),
            post(
                "extend",
                format!("{exam}/extend-time"),
                Some(json!({ "participant_id": participant, "minutes": 1 })),
            ),
            post(
                "extend-all",
                format!("{exam}/extend-time"),
                Some(json!({ "all": true, "minutes": 1 })),
            ),
            post("unblock", format!("{one}/unblock"), None),
            // Peserta kembali `terjadwal`, sehingga aksi berikutnya tidak mengumpulkan ujiannya.
            post("kick", format!("{one}/kick"), None),
            post(
                "reopen",
                format!("{one}/reopen"),
                Some(json!({ "minutes": 0 })),
            ),
            post("force-submit", format!("{one}/force-submit"), None),
            post(
                "unblock-all",
                format!("{exam}/participants/unblock-all"),
                chosen(),
            ),
            post(
                "force-submit-all",
                format!("{exam}/participants/force-submit-all"),
                chosen(),
            ),
        ];
        let mut permitted = BTreeSet::new();
        for (name, method, path, body) in routes {
            let key = Uuid::now_v7().to_string();
            let reply = self.staff(0, who, (method, &path), Some(&key), body).await;
            assert!(
                !reply.status.is_server_error()
                    && ![
                        StatusCode::UNAUTHORIZED,
                        StatusCode::METHOD_NOT_ALLOWED,
                        StatusCode::UNPROCESSABLE_ENTITY,
                    ]
                    .contains(&reply.status),
                "{name}: {} {}",
                reply.status,
                reply.body
            );
            let skipped = reply.body["skipped"][0]["reason"] == "forbidden";
            if reply.status != StatusCode::FORBIDDEN && !skipped {
                permitted.insert(name);
            }
        }
        let mut ws = open(self.env(), 1, &who.access).await;
        ws.send_json(json!({ "type": "subscribe", "topic": format!("exam:{}:staff", self.exam) }))
            .await;
        if ws.recv().await.json()["type"] == "subscribed" {
            permitted.insert("subscribe");
        }
        permitted
    }

    async fn proctor_scope(&self, value: &str) {
        sqlx::query(
            "INSERT INTO tenant_settings (tenant_id, proctor_scope) VALUES ($1::uuid, $2)
             ON CONFLICT (tenant_id) DO UPDATE SET proctor_scope = excluded.proctor_scope",
        )
        .bind(A)
        .bind(value)
        .execute(&mut self.env().superuser().await)
        .await
        .expect("proctor_scope");
    }

    async fn enforce(&self) {
        let reply = access_manage::call(
            self.env(),
            Method::PATCH,
            "policies/ABAC-05",
            &self.users.admin,
            Some(json!({ "mode": "enforce" })),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    async fn staff_as(&self, username: &str) -> Login {
        let user: String = sqlx::query_scalar("SELECT id::text FROM users WHERE username = $1")
            .bind(username)
            .fetch_one(&mut self.env().superuser().await)
            .await
            .expect("staf");
        login(self.env(), &user, username).await
    }

    /// `authz-proktor` dengan tepat satu penugasan: `scope` di ujian `exam`.
    async fn proctor(&self, scope: &str, exam: &str, part: Option<&str>) -> Login {
        let mut db = self.env().superuser().await;
        sqlx::query(
            "DELETE FROM user_role_assignments
              WHERE user_id = (SELECT id FROM users WHERE username = 'authz-proktor')",
        )
        .execute(&mut db)
        .await
        .expect("cabut");
        sqlx::query(
            "INSERT INTO user_role_assignments
                 (tenant_id, id, user_id, role_id, scope_type, exam_id, session_slot_id, room_id)
             SELECT u.tenant_id, gen_random_uuid(), u.id, r.id, $1, $2::uuid,
                    CASE WHEN $1 = 'exam_session' THEN $3::uuid END,
                    CASE WHEN $1 = 'exam_room' THEN $3::uuid END
               FROM users u JOIN roles r ON r.tenant_id = u.tenant_id AND r.key = 'proktor'
              WHERE u.username = 'authz-proktor'",
        )
        .bind(scope)
        .bind(exam)
        .bind(part)
        .execute(&mut db)
        .await
        .expect("tugaskan");
        self.staff_as("authz-proktor").await
    }

    /// Ujian kedua dari paket yang sama, besok.
    async fn other_exam(&self) -> String {
        let env = self.env();
        let guru = &self.users.guru;
        let path = format!("/api/v1/admin/exams/{}", self.exam);
        let first = call(env, Method::GET, &path, guru, None).await.body;
        let slot = first["session_windows"][0]["session_slot_id"].clone();
        let body = json!({
            "title": "PSAT lain",
            "subject_id": first["subject_id"],
            "exam_type_id": first["exam_type_id"],
            "package_id": first["package_id"],
            "duration_minutes": 90,
            "kkm": 75,
            "session_windows": [{
                "session_slot_id": slot,
                "starts_at": at(time::Duration::hours(24)),
                "ends_at": at(time::Duration::hours(26)),
            }],
            "class_ids": first["class_ids"],
        });
        let reply = call(env, Method::POST, "/api/v1/admin/exams", guru, Some(body)).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        id(&reply.body)
    }

    async fn new_room(&self, name: &str) -> String {
        let body = Some(json!({ "name": name }));
        let admin = &self.users.admin;
        let reply = call(self.env(), Method::POST, "/api/v1/admin/rooms", admin, body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        id(&reply.body)
    }

    /// `action|enforce|shadow|kebijakan` tanpa ganda.
    async fn divergences(&self) -> Vec<String> {
        self.rows(
            "SELECT DISTINCT concat_ws('|', action, enforce_decision, shadow_decision,
                                       array_to_string(policy_ids, ','))
               FROM authz_divergences ORDER BY 1",
        )
        .await
    }
}

#[tokio::test]
async fn penugasan_menentukan_rute_pengawasan_saat_ditegakkan() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    room.enforce().await;
    room.proctor_scope("assigned_only").await;
    let sesi = room
        .rows("SELECT session_slot_id::text FROM exam_session_windows")
        .await
        .remove(0);
    let ruang = room.new_room("Ruang 3").await;
    room.exec("UPDATE students SET room_id = (SELECT id FROM rooms WHERE name = 'Ruang 3')")
        .await;
    let other_exam = room.other_exam().await;
    let other_slot = slot(env, &room.users.admin, "Sesi 9").await;
    let other_room = room.new_room("Ruang 4").await;

    // Penugasan sekolah saja tidak cukup.
    let tenant_wide = room.staff_as("authz-proktor").await;
    let denied = room.permitted(&tenant_wide, &participant).await;
    assert_eq!(denied, BTreeSet::new());
    let path = format!("/exams/{}/participants", room.exam);
    let reply = room
        .staff(0, &tenant_wide, (Method::GET, &path), None, None)
        .await;
    assert_eq!(reply.body["code"], "forbidden", "{}", reply.body);
    assert_eq!(reply.body["details"]["policy_id"], "ABAC-05");

    for (scope, exam, part, expected) in [
        ("exam", &room.exam, None, all()),
        ("exam", &other_exam, None, BTreeSet::new()),
        ("exam_session", &room.exam, Some(&sesi), per_student()),
        (
            "exam_session",
            &room.exam,
            Some(&other_slot),
            BTreeSet::new(),
        ),
        ("exam_room", &room.exam, Some(&ruang), per_student()),
        ("exam_room", &room.exam, Some(&other_room), BTreeSet::new()),
    ] {
        let who = room.proctor(scope, exam, part.map(String::as_str)).await;
        let permitted = room.permitted(&who, &participant).await;
        assert_eq!(permitted, expected, "{scope} {exam} {part:?}");
    }

    // Operator tidak dibatasi. Laporan Pelanggaran tetap terbuka bagi Koordinator Kurikulum dan
    // pembuat ujiannya, tetapi tidak bagi Guru lain.
    let operator = room.permitted(&room.users.operator, &participant).await;
    assert_eq!(operator, all());
    let report = BTreeSet::from(["focus-indicators", "violations"]);
    let coordinator = room.staff_as("authz-koordinator_kurikulum").await;
    for (who, expected) in [
        (&coordinator, report.clone()),
        (&room.users.guru, report),
        (&room.users.guru_b, BTreeSet::new()),
    ] {
        let permitted = room.permitted(who, &participant).await;
        assert_eq!(permitted, expected, "{}", who.user);
    }
}

#[tokio::test]
async fn bawaan_tidak_berubah_dan_shadow_hanya_mencatat() {
    let room = room().await;
    room.start().await;
    let participant = room.participant().await;
    let proctor = room.staff_as("authz-proktor").await;
    assert_eq!(room.permitted(&proctor, &participant).await, all());
    assert_eq!(room.divergences().await, Vec::<String>::new());

    room.proctor_scope("assigned_only").await;
    assert_eq!(room.permitted(&proctor, &participant).await, all());
    let expected = [
        "devices:decide",
        "exams:monitor",
        "participants:extend_time",
        "participants:force_submit",
        "participants:kick",
        "participants:reopen",
        "participants:unblock",
        "participants:warn",
        "students:end_session",
        "violations:view",
    ]
    .map(|action| format!("{action}|allow|deny|ABAC-05"));
    assert_eq!(room.divergences().await, expected);
}

/// *Keluarkan sesi lama* mengikuti ujian siswa saat itu (ADR-0034), bukan ujian yang pernah ia ikuti.
#[tokio::test]
async fn keluarkan_sesi_lama_butuh_ujian_siswa_saat_itu() {
    let room = room().await;
    room.start().await;
    let who = room.proctor("exam", &room.exam, None).await;
    let path = format!("/students/{}/end-session", room.student_row().await);
    let end = || room.staff(0, &who, (Method::POST, &path), None, None::<Value>);
    // Bawaan (semua ujian): penugasan per ujian kini juga berlaku.
    assert_eq!(end().await.status, StatusCode::NO_CONTENT);
    room.exec("UPDATE exam_participants SET status = 'selesai', finished_at = now()")
        .await;
    assert_eq!(end().await.status, StatusCode::FORBIDDEN);
}
