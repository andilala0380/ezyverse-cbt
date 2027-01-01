//! F2-09.1..F2-09.4: cakupan pengawasan (PRD 3.3, ABAC-05; Q-177 opsi a, ADR-0034), batas waktu
//! penugasan (ABAC-06), konflik kepentingan (ABAC-07; Q-178 opsi a, ADR-0035), isi halaman, event,
//! dan lonceng menurut ruang atau sesinya (Q-179 opsi a, ADR-0036), serta langkah sekolah
//! menegakkannya (Q-180 opsi a, ADR-0037). Setiap rute pengawasan dan langganan `exam:{id}:staff`
//! dicoba di dalam dan di luar penugasan. Teks kebijakannya diuji rinci di
//! `crates/infrastructure/src/cedar/decision.rs`.

use std::collections::BTreeSet;
use std::time::Duration;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::access_manage;
use crate::authz::{Login, login};
use crate::device_requests::{FIRST, Room, manual, reset, room};
use crate::exams::slot;
use crate::question_packages::{call, id};
use crate::realtime::{error_frame, open};
use crate::student_exams::{self, STUDENT_EXAMS, at};
use crate::support::A;
use crate::ws_client::{Frame, WsClient};

/// Aksi atas satu siswa, dan halaman yang isinya mengikuti penugasan sesi atau ruang (ADR-0036).
const PER_STUDENT: [&str; 16] = [
    "answers",
    "decide",
    "device-requests",
    "end-session",
    "extend",
    "focus-indicators",
    "force-submit",
    "force-submit-all",
    "kick",
    "participants",
    "reopen",
    "subscribe",
    "unblock",
    "unblock-all",
    "violations",
    "warn",
];
/// Hanya penugasan satu ujian penuh.
const WHOLE_EXAM: [&str; 1] = ["extend-all"];

fn all() -> BTreeSet<&'static str> {
    PER_STUDENT.into_iter().chain(WHOLE_EXAM).collect()
}

fn per_student() -> BTreeSet<&'static str> {
    PER_STUDENT.into()
}

/// Penugasan di ruang atau sesi lain ujian itu: halamannya terbuka, tanpa siswa ini (lihat
/// [`pengawas_ruang_hanya_melihat_siswanya`]).
fn pages() -> BTreeSet<&'static str> {
    BTreeSet::from([
        "answers",
        "decide",
        "device-requests",
        "focus-indicators",
        "participants",
        "subscribe",
        "violations",
    ])
}

/// Tanpa `end-session`: ujian siswa saat itu berakhir bersama jendelanya (Q-157), jadi penugasan ujian
/// tidak lagi mencakupnya.
fn in_exam(mut routes: BTreeSet<&'static str>) -> BTreeSet<&'static str> {
    routes.remove("end-session");
    routes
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

    async fn permitted_in_exam(&self, who: &Login, participant: &str) -> BTreeSet<&'static str> {
        in_exam(self.permitted(who, participant).await)
    }

    async fn proctor_scope(&self, value: &str) {
        let path = "/api/v1/admin/settings";
        let body = Some(json!({ "proctor_scope": value }));
        let reply = call(self.env(), Method::PUT, path, &self.users.admin, body).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    async fn enforce(&self, policy: &str) {
        self.set_mode(policy, "enforce").await;
    }

    async fn set_mode(&self, policy: &str, mode: &str) {
        let reply = access_manage::call(
            self.env(),
            Method::PATCH,
            &format!("policies/{policy}"),
            &self.users.admin,
            Some(json!({ "mode": mode })),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    /// Sesi ujian mulai dan selesai sekian menit dari sekarang, tanpa Tambah Waktu, dengan peserta
    /// yang sedang mengerjakan.
    async fn window(&self, starts_in: i32, ends_in: i32) {
        self.exec(
            "DELETE FROM exam_time_extensions;
             UPDATE exam_participants
                SET status = 'berlangsung', started_at = coalesce(started_at, now()),
                    finished_at = NULL",
        )
        .await;
        sqlx::query(
            "UPDATE exam_session_windows SET starts_at = now() + make_interval(mins => $1),
                                             ends_at = now() + make_interval(mins => $2)",
        )
        .bind(starts_in)
        .bind(ends_in)
        .execute(&mut self.env().superuser().await)
        .await
        .expect("jendela");
    }

    async fn assignment_limits(&self, before: i16, after: i16) {
        sqlx::query(
            "INSERT INTO tenant_settings (tenant_id, proctor_assignment_before_minutes,
                                          proctor_assignment_after_minutes)
             VALUES ($1::uuid, $2, $3)
             ON CONFLICT (tenant_id) DO UPDATE
                SET proctor_assignment_before_minutes = excluded.proctor_assignment_before_minutes,
                    proctor_assignment_after_minutes = excluded.proctor_assignment_after_minutes",
        )
        .bind(A)
        .bind(before)
        .bind(after)
        .execute(&mut self.env().superuser().await)
        .await
        .expect("batas penugasan");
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

    /// Pelanggaran yang dilaporkan browser `student`.
    async fn leaves_tab(&self, student: &Login) {
        let path = format!("{STUDENT_EXAMS}/{}/violations", self.exam);
        let body = json!({
            "client_event_id": Uuid::now_v7().to_string(),
            "type": "tab_hidden",
            "occurred_at": "2026-12-01T08:15:02.120Z",
        });
        let reply = call(self.env(), Method::POST, &path, student, Some(body)).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    async fn page(&self, who: &Login, path: &str) -> Value {
        let path = format!("/exams/{}/{path}", self.exam);
        let reply = self.staff(0, who, (Method::GET, &path), None, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{path} {}", reply.body);
        reply.body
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

/// `kanal|jenis|siswa` semua event yang tiba, tanpa `participant_status` dan `progress_batch`.
async fn arrived(ws: &mut WsClient) -> Vec<String> {
    let mut found = Vec::new();
    while let Some(frame) = ws.recv_within(Duration::from_millis(500)).await {
        let frame = frame.json();
        let kind = frame["type"].as_str().expect("type").to_owned();
        if ["participant_status", "progress_batch"].contains(&kind.as_str()) {
            continue;
        }
        let topic = frame["topic"].as_str().expect("topic");
        let student = frame["data"]["student_id"].as_str().unwrap_or("-");
        found.push(format!(
            "{}|{kind}|{student}",
            if topic == "staff" { "staff" } else { "exam" }
        ));
    }
    found.sort();
    found
}

/// ADR-0036: pengawas Ruang 3 tidak melihat siswa Ruang 4 di halaman, event, maupun lonceng.
#[tokio::test]
async fn pengawas_ruang_hanya_melihat_siswanya() {
    let room = room().await;
    let env = room.env();
    let ruang = room.new_room("Ruang 3").await;
    let lain = room.new_room("Ruang 4").await;
    let class = room.rows("SELECT class_id::text FROM students").await;
    let slot = room
        .rows("SELECT session_slot_id::text FROM students")
        .await;
    let mine = student_exams::student(env, "siswa-ruang-3", &class[0], &slot[0]).await;
    for (username, place) in [("siswa-ruang-3", &ruang), ("siswa-perangkat", &lain)] {
        sqlx::query(
            "UPDATE students SET room_id = $2::uuid
              WHERE user_id = (SELECT id FROM users WHERE username = $1)",
        )
        .bind(username)
        .bind(place)
        .execute(&mut env.superuser().await)
        .await
        .expect("ruang");
    }
    let of = |username| {
        let sql = "SELECT s.id::text FROM students s JOIN users u ON u.id = s.user_id
                    WHERE u.username = $1";
        let query = sqlx::query_scalar::<_, String>(sql).bind(username);
        async {
            query
                .fetch_one(&mut env.superuser().await)
                .await
                .expect("siswa")
        }
    };
    let (my_id, other_id) = (of("siswa-ruang-3").await, of("siswa-perangkat").await);
    room.enforce("ABAC-06").await;
    let who = room.proctor("exam_room", &room.exam, Some(&ruang)).await;
    let operator = &room.users.operator;

    // Siswa Ruang 4 meminta reset login, lalu keduanya mulai dan meninggalkan tab.
    room.connected(FIRST).await;
    room.refused("hp", reset(), "login_reset_pending").await;
    room.start().await;
    let started = student_exams::start(env, &mine, &room.exam, &room.token).await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    let topic = format!("exam:{}:staff", room.exam);
    let (mut ws, mut all) = (
        open(env, 1, &who.access).await,
        open(env, 2, &operator.access).await,
    );
    for ws in [&mut ws, &mut all] {
        ws.send_json(json!({ "type": "subscribe", "topic": topic }))
            .await;
        assert_eq!(ws.recv().await.json()["type"], "subscribed");
    }
    room.leaves_tab(&mine).await;
    room.leaves_tab(&room.student).await;
    let line = |topic: &str, kind: &str, student: &str| format!("{topic}|{kind}|{student}");
    assert_eq!(
        arrived(&mut ws).await,
        [
            line("exam", "violation", &my_id),
            line("exam", "withheld", "-"),
            line("staff", "violation", &my_id),
            line("staff", "withheld", "-"),
        ]
    );
    assert!(
        arrived(&mut all)
            .await
            .iter()
            .all(|row| row.contains("|violation|"))
    );

    let list = room.page(&who, "participants").await;
    assert_eq!(list["whole_exam"], false);
    assert_eq!(list["summary"]["total"], 1);
    assert_eq!(list["participants"][0]["student_id"], my_id.as_str());
    let list = room.page(operator, "participants").await;
    assert_eq!(list["whole_exam"], true);
    assert_eq!(list["summary"]["total"], 2);
    let participants = list["participants"].as_array().expect("peserta");
    for row in participants {
        let id = row["participant_id"].as_str().expect("sudah mulai");
        let path = format!("/exams/{}/participants/{id}/answers", room.exam);
        let reply = room.staff(0, &who, (Method::GET, &path), None, None).await;
        if row["student_id"] == my_id.as_str() {
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        } else {
            student_exams::assert_code(&reply, StatusCode::NOT_FOUND, "not_found");
        }
    }

    for (path, whole) in [("violations", 3), ("device-requests", 1)] {
        let items = |body: &Value| body["items"].as_array().expect("items").len();
        let own = room.page(&who, path).await;
        assert_eq!(items(&own), usize::from(path == "violations"), "{own}");
        assert_eq!(items(&room.page(operator, path).await), whole, "{path}");
    }
    let request = room
        .rows("SELECT id::text FROM device_change_requests")
        .await
        .remove(0);
    let decide = format!("/exams/{}/device-requests/decide", room.exam);
    let key = Uuid::now_v7().to_string();
    let body = Some(json!({ "request_ids": [request], "approve": true }));
    let reply = room
        .staff(0, &who, (Method::POST, &decide), Some(&key), body)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["processed"], json!([]));
    assert_eq!(reply.body["skipped"][0]["reason"], "not_found");

    let bell = room.opened(&who, "").await;
    assert_eq!(bell["unread"], 1);
    assert_eq!(bell["items"][0]["student_id"], my_id.as_str());
    let bell = room.opened(operator, "").await;
    let students: BTreeSet<_> = bell["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["student_id"].as_str().expect("siswa"))
        .collect();
    assert_eq!(
        students,
        BTreeSet::from([my_id.as_str(), other_id.as_str()])
    );
    // Guru pembuat ujian tidak mengawasinya: loncengnya kosong, bukan ditolak.
    let bell = room.opened(&room.users.guru, "").await;
    assert_eq!((&bell["items"], &bell["unread"]), (&json!([]), &json!(0)));

    // Detail ujian terbuka; ujian lain tidak.
    let exam = format!("/exams/{}", room.exam);
    let reply = room.staff(0, &who, (Method::GET, &exam), None, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    // Siswa Ruang 4 pindah ke Ruang 3: `ping` berikutnya meminta layar memuat ulang.
    room.exec("UPDATE students SET room_id = (SELECT id FROM rooms WHERE name = 'Ruang 3')")
        .await;
    ws.send_json(json!({ "type": "ping" })).await;
    let frame = ws.recv().await.json();
    assert_eq!(
        (&frame["type"], &frame["topic"]),
        (&json!("subscribed"), &json!(topic))
    );
    room.leaves_tab(&room.student).await;
    assert_eq!(
        arrived(&mut ws).await,
        [
            line("exam", "violation", &other_id),
            line("staff", "violation", &other_id),
        ]
    );

    // Jam penugasannya habis: `ping` berikutnya melepas kanal ujiannya.
    room.window(-180, -70).await;
    ws.send_json(json!({ "type": "ping" })).await;
    error_frame(&ws.recv().await, json!(topic), "forbidden");
    assert_eq!(room.opened(&who, "").await["items"], json!([]));
}

#[tokio::test]
async fn penugasan_menentukan_rute_pengawasan_saat_ditegakkan() {
    let room = room().await;
    let env = room.env();
    room.start().await;
    let participant = room.participant().await;
    room.enforce("ABAC-05").await;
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
        ("exam_session", &room.exam, Some(&other_slot), pages()),
        ("exam_room", &room.exam, Some(&ruang), per_student()),
        ("exam_room", &room.exam, Some(&other_room), pages()),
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

/// Frame berikutnya berjenis `kind`; event ujian lain dilewati, galat yang tidak ditunggu tidak.
async fn until(ws: &mut WsClient, kind: &str) -> Frame {
    loop {
        let frame = ws.recv().await;
        let got = frame.json()["type"].clone();
        if got == kind {
            return frame;
        }
        assert_ne!(got, "error", "menunggu {kind}: {}", frame.json());
    }
}

/// E2E alur 7 (ADR-0037): memilih `assigned_only` baru mencatat; menegakkan ABAC-05 menutup rute dan
/// melepas langganan yang berjalan; mengembalikan ke `shadow` membukanya lagi.
#[tokio::test]
async fn sekolah_menegakkan_penugasan_lalu_mengembalikannya() {
    let room = room().await;
    room.start().await;
    let participant = room.participant().await;
    let proctor = room.staff_as("authz-proktor").await;
    let topic = format!("exam:{}:staff", room.exam);
    let subscribe = json!({ "type": "subscribe", "topic": topic });
    let mut ws = open(room.env(), 1, &proctor.access).await;
    ws.send_json(subscribe.clone()).await;
    until(&mut ws, "subscribed").await;

    room.proctor_scope("assigned_only").await;
    until(&mut ws, "authz_changed").await;
    assert_eq!(room.permitted(&proctor, &participant).await, all());

    // Langganan belum dilepas selama masih dicatat: tidak ada galat sebelum mode berubah.
    room.enforce("ABAC-05").await;
    until(&mut ws, "authz_changed").await;
    error_frame(&until(&mut ws, "error").await, json!(topic), "forbidden");
    assert_eq!(
        room.permitted(&proctor, &participant).await,
        BTreeSet::new()
    );

    room.set_mode("ABAC-05", "shadow").await;
    until(&mut ws, "authz_changed").await;
    ws.send_json(subscribe).await;
    until(&mut ws, "subscribed").await;
    assert_eq!(room.permitted(&proctor, &participant).await, all());
}

/// ADR-0036: kejadian siswa tanpa ujian hari itu sampai ke staf yang mengawasi seluruh sekolah; saat
/// `assigned_only` ditegakkan hanya ke Operator ke atas.
#[tokio::test]
async fn kejadian_tanpa_ujian_untuk_pengawas_seluruh_sekolah() {
    let room = room().await;
    let two_days = 2 * 24 * 60;
    room.window(two_days, two_days + 60).await;
    let operator = &room.users.operator;
    let proctor = room.staff_as("authz-proktor").await;
    let (mut ws, mut all) = (
        open(room.env(), 1, &proctor.access).await,
        open(room.env(), 2, &operator.access).await,
    );
    let unread = async |who: &Login| room.opened(who, "").await["unread"].clone();

    room.connected(FIRST).await;
    room.refused("hp", manual(), "account_in_use").await;
    until(&mut ws, "device_event").await;
    until(&mut all, "device_event").await;
    assert_eq!(
        room.rows("SELECT count(*)::text FROM notifications WHERE exam_id IS NULL")
            .await,
        ["1"]
    );
    assert_eq!(unread(&proctor).await, 1);
    assert_eq!(unread(operator).await, 1);

    room.proctor_scope("assigned_only").await;
    room.enforce("ABAC-05").await;
    assert_eq!(unread(&proctor).await, 0);
    assert_eq!(unread(operator).await, 1);

    // Pengawas satu ujian tidak mengawasi seluruh sekolah, apa pun cakupannya.
    room.proctor_scope("all_exams").await;
    let who = room.proctor("exam", &room.exam, None).await;
    assert_eq!(unread(&who).await, 0);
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

#[tokio::test]
async fn penugasan_berlaku_di_sekitar_jendela_sesi() {
    let room = room().await;
    room.start().await;
    let participant = room.participant().await;
    let sesi = room
        .rows("SELECT session_slot_id::text FROM exam_session_windows")
        .await
        .remove(0);
    let report = BTreeSet::from(["focus-indicators", "violations"]);
    let (over, early) = ((-180, -70), (40, 130));

    // Bawaan `shadow`: tidak ada yang ditolak, divergensinya tercatat.
    let who = room.proctor("exam", &room.exam, None).await;
    room.window(over.0, over.1).await;
    assert_eq!(
        room.permitted_in_exam(&who, &participant).await,
        in_exam(all())
    );
    let recorded = room.divergences().await;
    assert!(
        recorded.contains(&"exams:monitor|allow|deny|ABAC-06".to_owned()),
        "{recorded:?}"
    );
    assert!(
        recorded.iter().all(|row| row.ends_with("|ABAC-06")),
        "{recorded:?}"
    );

    room.enforce("ABAC-06").await;
    let who = room.proctor("exam", &room.exam, None).await;
    room.window(over.0, over.1).await;
    assert_eq!(room.permitted_in_exam(&who, &participant).await, report);
    let path = format!("/exams/{}/participants", room.exam);
    let reply = room.staff(0, &who, (Method::GET, &path), None, None).await;
    assert_eq!(reply.body["details"]["policy_id"], "ABAC-06");

    // Tambah Waktu milik satu siswa menggeser akhirnya, juga bagi halaman seluruh ujian.
    room.exec(
        "INSERT INTO exam_time_extensions
             (tenant_id, id, exam_id, participant_id, minutes, created_by)
         SELECT p.tenant_id, gen_random_uuid(), p.exam_id, p.id, 15, e.created_by
           FROM exam_participants p JOIN exams e ON e.tenant_id = p.tenant_id AND e.id = p.exam_id",
    )
    .await;
    assert_eq!(
        room.permitted_in_exam(&who, &participant).await,
        in_exam(all())
    );

    // Angkanya dari `tenant_settings`.
    room.window(over.0, over.1).await;
    room.assignment_limits(30, 90).await;
    assert_eq!(
        room.permitted_in_exam(&who, &participant).await,
        in_exam(all())
    );

    // Sebelum ujian semuanya tertutup, termasuk laporannya.
    let who = room.proctor("exam_session", &room.exam, Some(&sesi)).await;
    room.window(early.0, early.1).await;
    assert_eq!(
        room.permitted_in_exam(&who, &participant).await,
        BTreeSet::new()
    );
    room.assignment_limits(45, 60).await;
    assert_eq!(
        room.permitted_in_exam(&who, &participant).await,
        in_exam(per_student())
    );

    // Operator tidak dibatasi waktu.
    room.window(over.0, over.1).await;
    let operator = room.permitted(&room.users.operator, &participant).await;
    assert_eq!(operator, all());
}

#[tokio::test]
async fn pemilik_paket_tidak_mengawasi_ujiannya_bila_dinyalakan() {
    let room = room().await;
    room.start().await;
    let participant = room.participant().await;
    let proctor = room.staff_as("authz-proktor").await;
    room.exec(
        "UPDATE question_packages
            SET owner_id = (SELECT id FROM users WHERE username = 'authz-proktor')",
    )
    .await;
    assert_eq!(room.permitted(&proctor, &participant).await, all());
    assert_eq!(room.divergences().await, Vec::<String>::new());

    room.enforce("ABAC-07").await;
    room.window(-10, 80).await;
    let denied = room.permitted(&proctor, &participant).await;
    assert_eq!(denied, BTreeSet::new());
    room.exec(
        "UPDATE question_packages
            SET owner_id = (SELECT id FROM users WHERE username = 'authz-operator')",
    )
    .await;
    assert_eq!(room.permitted(&proctor, &participant).await, all());
    room.window(-10, 80).await;
    let operator = room.permitted(&room.users.operator, &participant).await;
    assert_eq!(operator, all());
}
