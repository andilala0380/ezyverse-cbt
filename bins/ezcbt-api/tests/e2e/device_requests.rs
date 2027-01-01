//! F2-11.1: izin pindah perangkat dan reset login di sisi login (PRD AUTH-04..06, 7.3; BE §8.1,
//! §8.4; Q-157 opsi a, ADR-0021) di 3 node yang berbagi PostgreSQL dan Dragonfly. Keputusan
//! pengawas ditulis langsung ke database; rutenya diuji di `device_decisions.rs`. Kombinasi aturannya diuji rinci
//! di `crates/domain/src/device.rs` dan `crates/application/src/identity.rs`.

use std::time::Duration;

use axum::body::Body;
use axum::http::header::{CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use fred::interfaces::{EventInterface as _, KeysInterface as _, PubsubInterface as _};
use fred::types::Expiration;
use infrastructure::dragonfly;
use serde_json::{Value, json};

use crate::authz::PASSWORD;
use crate::exams::{class, slot};
use crate::question_packages::{Users, bing_psat, id, prepared};
use crate::student_exams::{at, essays, exam, start, student};
use crate::support::{A, Env, HOST_A, NODES, Reply};

const SISWA: &str = "siswa-perangkat";
/// Perangkat login pertama siswa (`crate::authz::login`).
pub(crate) const FIRST: &str = "perangkat-authz";

/// Ujian yang jendelanya sedang terbuka dan satu siswa pesertanya, sudah masuk di [`FIRST`].
pub(crate) struct Room {
    pub(crate) users: Users,
    pub(crate) exam: String,
    pub(crate) token: String,
    pub(crate) student: crate::authz::Login,
}

pub(crate) async fn room() -> Room {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let kelas = class(env, &users.admin, "X-1").await;
    let sesi = slot(env, &users.admin, "Sesi 1").await;
    let window = (at(-time::Duration::hours(1)), at(time::Duration::hours(1)));
    let created = exam(
        &users,
        &master,
        "PSAT perangkat",
        window,
        (&kelas, &sesi),
        false,
        &essays(),
    )
    .await;
    let student = student(env, SISWA, &kelas, &sesi).await;
    Room {
        exam: id(&created),
        token: created["token"].as_str().expect("token").to_owned(),
        student,
        users,
    }
}

impl Room {
    pub(crate) fn env(&self) -> &Env {
        &self.users.env
    }

    pub(crate) async fn start(&self) {
        let reply = start(self.env(), &self.student, &self.exam, &self.token).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    pub(crate) async fn login(&self, node: usize, device: &str, flags: Value) -> Reply {
        let mut body = json!({
            "username": SISWA,
            "password": PASSWORD,
            "device_id": device,
            "device_label": format!("Chrome · {device}"),
        });
        body.as_object_mut()
            .expect("objek")
            .extend(flags.as_object().expect("objek").clone());
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/auth/login")
            .header(HOST, HOST_A)
            .header(CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", "203.0.113.7")
            .body(Body::from(body.to_string()))
            .expect("request");
        self.env().send_to(node, request).await
    }

    /// Login yang harus ditolak dengan `code`; mengembalikan `details`.
    pub(crate) async fn refused(&self, device: &str, flags: Value, code: &str) -> Value {
        let reply = self.login(0, device, flags).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
        assert_eq!(reply.body["code"], code, "{}", reply.body);
        reply.body["details"].clone()
    }

    pub(crate) async fn enters(&self, device: &str, flags: Value) {
        let reply = self.login(1, device, flags).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    pub(crate) async fn connected(&self, device: &str) {
        let key = format!("t:{A}:presence:{}", self.student.user);
        let () = self
            .env()
            .redis
            .set(key, device, Some(Expiration::EX(45)), None, false)
            .await
            .expect("presence");
    }

    pub(crate) async fn disconnected(&self) {
        let key = format!("t:{A}:presence:{}", self.student.user);
        let _: i64 = self.env().redis.del(key).await.expect("presence");
    }

    pub(crate) async fn exec(&self, sql: &'static str) {
        sqlx::raw_sql(sql)
            .execute(&mut self.env().superuser().await)
            .await
            .expect("sql");
    }

    pub(crate) async fn rows(&self, sql: &'static str) -> Vec<String> {
        sqlx::query_scalar(sql)
            .fetch_all(&mut self.env().superuser().await)
            .await
            .expect("baris")
    }

    /// `kind|status|perangkat|terpakai`, urut waktu.
    pub(crate) async fn requests(&self) -> Vec<String> {
        self.rows(
            "SELECT concat_ws('|', kind, status, device_id, used_at IS NOT NULL)
               FROM device_change_requests ORDER BY requested_at",
        )
        .await
    }

    pub(crate) async fn active_devices(&self) -> Vec<String> {
        self.rows(
            "SELECT s.device_id FROM sessions s JOIN users u ON u.id = s.user_id
              WHERE u.username = 'siswa-perangkat' AND s.revoked_at IS NULL",
        )
        .await
    }

    async fn approve(&self) {
        self.exec(
            "UPDATE device_change_requests r
                SET status = 'approved', decided_at = now(), expires_at = now() + interval '15 minutes',
                    decided_by = (SELECT id FROM users u WHERE u.tenant_id = r.tenant_id
                                                           AND u.role = 'admin_sekolah' LIMIT 1)
              WHERE status = 'pending'",
        )
        .await;
    }
}

pub(crate) fn manual() -> Value {
    json!({})
}

pub(crate) fn reset() -> Value {
    json!({ "request_reset": true })
}

pub(crate) fn retry() -> Value {
    json!({ "auto_retry": true })
}

#[tokio::test]
async fn pindah_perangkat_saat_ujian_butuh_izin_sekali_pakai() {
    let room = room().await;
    room.start().await;

    // Perangkat lama tidak terhubung, tetapi ujiannya berjalan: izin tetap diperlukan.
    room.refused("hp", manual(), "device_approval_pending")
        .await;
    for _ in 0..3 {
        room.refused("hp", retry(), "device_approval_pending").await;
    }
    room.refused("hp", manual(), "device_approval_pending")
        .await;
    assert_eq!(
        room.requests().await,
        vec!["device_change|pending|hp|f"],
        "satu permintaan walau login diulang"
    );
    assert_eq!(
        room.rows(
            "SELECT concat_ws('|', r.device_label, r.previous_device_label, host(r.ip), s.name)
               FROM device_change_requests r JOIN students s ON s.id = r.student_id",
        )
        .await,
        vec!["Chrome · hp|203.0.113.7|Siswa Sintetis"],
        "perangkat pertama masuk tanpa label"
    );
    // Percobaan ulang otomatis tidak memenuhi riwayat login.
    let logged = "SELECT outcome FROM login_logs WHERE outcome <> 'success' ORDER BY created_at";
    assert_eq!(
        room.rows(logged).await,
        vec!["device_approval_pending", "device_approval_pending"]
    );
    assert_eq!(room.active_devices().await, vec![FIRST]);
    // Password salah tidak membuka status permintaan.
    let wrong = room.login(0, "hp", json!({ "password": "salah" })).await;
    assert_eq!(wrong.body["code"], "invalid_credentials", "{}", wrong.body);

    room.approve().await;
    room.enters("hp", retry()).await;
    assert_eq!(room.requests().await, vec!["device_change|approved|hp|t"]);
    assert_eq!(room.active_devices().await, vec!["hp"]);
    // Login ulang di perangkat yang sudah diizinkan bebas; ujiannya tetap berjalan.
    room.enters("hp", manual()).await;
    assert_eq!(
        room.rows("SELECT status FROM exam_participants").await,
        vec!["berlangsung"]
    );

    // Kembali ke perangkat pertama, lalu ke hp lagi: izin lama sudah terpakai, dan tidak
    // menghalangi permintaan baru.
    room.refused(FIRST, manual(), "device_approval_pending")
        .await;
    room.approve().await;
    room.enters(FIRST, retry()).await;
    room.refused("hp", manual(), "device_approval_pending")
        .await;
    assert_eq!(
        room.requests().await,
        vec![
            "device_change|approved|hp|t".to_owned(),
            format!("device_change|approved|{FIRST}|t"),
            "device_change|pending|hp|f".to_owned(),
        ]
    );
}

#[tokio::test]
async fn izin_kedaluwarsa_dan_penolakan() {
    let room = room().await;
    room.start().await;
    room.refused("hp", manual(), "device_approval_pending")
        .await;
    room.approve().await;
    room.exec("UPDATE device_change_requests SET expires_at = now() - interval '1 second'")
        .await;
    // Halaman tunggu tidak membuat permintaan sendiri; siswa ditawari reset login.
    room.refused("hp", retry(), "account_in_use").await;
    room.refused("hp", reset(), "device_approval_pending").await;
    room.exec(
        "UPDATE device_change_requests r
            SET status = 'rejected', decided_at = now(), reason = 'Kembali ke komputer 12',
                decided_by = (SELECT id FROM users u WHERE u.tenant_id = r.tenant_id
                                                       AND u.role = 'admin_sekolah' LIMIT 1)
          WHERE status = 'pending'",
    )
    .await;
    assert_eq!(
        room.refused("hp", retry(), "device_request_rejected").await,
        json!({ "reason": "Kembali ke komputer 12" })
    );
    // Login manual sesudah ditolak boleh meminta lagi.
    room.refused("hp", manual(), "device_approval_pending")
        .await;
    assert_eq!(
        room.requests().await,
        vec![
            "device_change|approved|hp|f",
            "device_change|rejected|hp|f",
            "device_change|pending|hp|f",
        ]
    );
}

#[tokio::test]
async fn keluar_akun_tidak_melepas_perangkat_dan_ujian_lama_tidak_mengunci() {
    let room = room().await;
    room.start().await;
    let logout = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/logout")
        .header(HOST, HOST_A)
        .header("authorization", format!("Bearer {}", room.student.access))
        .body(Body::empty())
        .expect("request");
    assert_eq!(room.env().send(logout).await.status, StatusCode::NO_CONTENT);
    room.refused("hp", manual(), "device_approval_pending")
        .await;

    // Masih terkunci selama pengumpulan diterima: sampai 15 menit sesudah jendela berakhir.
    room.exec(
        "UPDATE exam_session_windows
            SET starts_at = now() - interval '2 hours', ends_at = now() - interval '14 minutes'",
    )
    .await;
    room.refused("hp", retry(), "device_approval_pending").await;
    room.exec("UPDATE exam_session_windows SET ends_at = now() - interval '16 minutes'")
        .await;
    room.enters("hp", manual()).await;
}

#[tokio::test]
async fn reset_login_untuk_ujian_hari_itu() {
    let room = room().await;
    room.connected(FIRST).await;

    // Belum mulai: ditolak hanya karena perangkat lain terhubung, dan izin hanya bila diminta.
    room.refused("hp", manual(), "account_in_use").await;
    assert!(room.requests().await.is_empty());
    room.refused("hp", reset(), "login_reset_pending").await;
    room.refused("hp", retry(), "login_reset_pending").await;
    assert_eq!(room.requests().await, vec!["login_reset|pending|hp|f"]);
    room.approve().await;
    room.enters("hp", retry()).await;
    assert_eq!(room.requests().await, vec!["login_reset|approved|hp|t"]);
    assert_eq!(room.active_devices().await, vec!["hp"]);

    // "Hari itu" di zona waktu tenant: mulai pada detik terakhir hari ini masih termasuk,
    // tengah malam sesudahnya tidak.
    room.connected("hp").await;
    room.exec(
        "UPDATE exam_session_windows w
            SET starts_at = ((now() AT TIME ZONE t.timezone)::date + 1 - interval '1 second')
                                AT TIME ZONE t.timezone,
                ends_at = now() + interval '2 days'
           FROM tenants t WHERE t.id = w.tenant_id",
    )
    .await;
    room.refused("tablet", reset(), "login_reset_pending").await;
    room.exec("UPDATE exam_session_windows SET starts_at = starts_at + interval '1 second'")
        .await;
    room.refused("laptop", reset(), "login_reset_unavailable")
        .await;
    // Ujian yang sudah berakhir atau sudah dikumpulkan bukan tujuan permintaan.
    room.exec(
        "UPDATE exam_session_windows
            SET starts_at = now() - interval '2 hours', ends_at = now() - interval '1 second'",
    )
    .await;
    room.refused("laptop", reset(), "login_reset_unavailable")
        .await;
    room.exec("UPDATE exam_session_windows SET ends_at = now() + interval '1 hour'")
        .await;
    room.refused("laptop", reset(), "login_reset_pending").await;

    // Perangkat lama terputus: login biasa, tanpa izin.
    room.disconnected().await;
    room.enters("pc", manual()).await;
}

#[tokio::test]
async fn tiga_node_bersamaan_dengan_izin_menyisakan_tepat_satu_sesi() {
    let room = room().await;
    room.start().await;
    for round in 0..5 {
        // Tiga perangkat dengan izin masing-masing, login serentak di tiga node.
        let devices: Vec<String> = (0..NODES).map(|n| format!("p{round}-{n}")).collect();
        for device in &devices {
            room.refused(device, manual(), "device_approval_pending")
                .await;
        }
        room.approve().await;
        let replies = tokio::join!(
            room.login(0, &devices[0], retry()),
            room.login(1, &devices[1], retry()),
            room.login(2, &devices[2], retry()),
        );
        for reply in [&replies.0, &replies.1, &replies.2] {
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        }
        assert_eq!(room.active_devices().await.len(), 1, "putaran {round}");
    }

    // Tanpa izin: login serentak dari perangkat yang sama membuat satu permintaan.
    let replies = tokio::join!(
        room.login(0, "baru", manual()),
        room.login(1, "baru", manual()),
        room.login(2, "baru", manual()),
    );
    for reply in [&replies.0, &replies.1, &replies.2] {
        assert_eq!(reply.body["code"], "device_approval_pending");
    }
    let pending = "SELECT device_id FROM device_change_requests WHERE status = 'pending'";
    assert_eq!(room.rows(pending).await, vec!["baru"]);
    assert_eq!(room.active_devices().await.len(), 1);
}

#[tokio::test]
async fn device_event_ke_staf_dan_staf_ujian() {
    let room = room().await;
    let env = room.env();
    let listener = dragonfly::connect(&env.redis_url, Duration::from_millis(500))
        .await
        .expect("klien pendengar");
    let mut messages = listener.message_rx();
    let staff = "staff".to_owned();
    let exam_staff = format!("exam:{}:staff", room.exam);
    for topic in [&staff, &exam_staff] {
        listener
            .subscribe(format!("t:{A}:{topic}"))
            .await
            .expect("subscribe");
    }

    // Percobaan kedua dalam semenit tidak dikabarkan lagi.
    room.connected(FIRST).await;
    room.refused("hp", manual(), "account_in_use").await;
    room.refused("hp", manual(), "account_in_use").await;
    room.refused("hp", reset(), "login_reset_pending").await;
    room.approve().await;
    room.enters("hp", retry()).await;

    let mut events = Vec::new();
    for _ in 0..6 {
        let message = tokio::time::timeout(Duration::from_secs(5), messages.recv())
            .await
            .expect("event tiba")
            .expect("pesan");
        let envelope: Value =
            serde_json::from_str(&message.value.convert::<String>().expect("teks")).expect("json");
        assert_eq!(envelope["type"], "device_event");
        events.push(envelope);
    }
    let sent: Vec<(&str, &str)> = events
        .iter()
        .map(|event| {
            (
                event["data"]["kind"].as_str().expect("kind"),
                event["topic"].as_str().expect("topic"),
            )
        })
        .collect();
    assert_eq!(
        sent,
        ["account_in_use", "reset_requested", "switched"]
            .into_iter()
            .flat_map(|kind| [(kind, exam_staff.as_str()), (kind, staff.as_str())])
            .collect::<Vec<_>>()
    );
    let student = room.rows("SELECT id::text FROM students").await.remove(0);
    assert_eq!(
        events[2]["data"],
        json!({
            "kind": "reset_requested",
            "student_id": student,
            "student_name": "Siswa Sintetis",
            "class_name": "X-1",
            "exam_id": room.exam,
            "participant_id": null,
            "device_label": "Chrome · hp",
            "previous_device_label": null,
        })
    );
    assert!(messages.try_recv().is_err(), "tidak ada event lain");
}
