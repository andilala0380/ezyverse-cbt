//! F2-11.2: keputusan pengawas atas permintaan perangkat dan *Keluarkan sesi lama* (PRD PRC-09,
//! PRC-12, AUTH-04..07; Q-158 opsi a, ADR-0022), dari permintaan di halaman login sampai siswa
//! masuk. Sisi loginnya diuji di `device_requests.rs`; matriks peran di `tests/authz`.

use std::time::Duration;

use application::ports::audit::AuditEntry;
use application::ports::devices::{
    DecideOutcome, Decided, Decision, DeviceRequestQuery, DeviceRequestStore as _,
};
use application::ports::job_runs::IdempotentRequest;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::audit::{Actor, AuditAction};
use domain::authz::exam_coverage::ExamCoverage;
use domain::device::{DecisionSkip, DeviceRequestId};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use fred::interfaces::{EventInterface as _, PubsubInterface as _};
use infrastructure::dragonfly;
use infrastructure::postgres::PgDeviceRequests;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::Login;
use crate::device_requests::{FIRST, Room, manual, reset, retry, room};
use crate::support::{A, HOST_A, Reply};

fn key() -> String {
    Uuid::now_v7().to_string()
}

impl Room {
    pub(crate) async fn staff(
        &self,
        node: usize,
        who: &Login,
        (method, path): (Method, &str),
        key: Option<&str>,
        body: Option<Value>,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/v1/admin{path}"))
            .header(HOST, HOST_A)
            .header(AUTHORIZATION, format!("Bearer {}", who.access));
        if let Some(key) = key {
            request = request.header("Idempotency-Key", key);
        }
        let body = match body {
            None => Body::empty(),
            Some(body) => {
                request = request.header(CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
        };
        self.env()
            .send_to(node, request.body(body).expect("request"))
            .await
    }

    async fn list(&self, query: &str) -> Value {
        let path = format!("/exams/{}/device-requests{query}", self.exam);
        let reply = self
            .staff(0, &self.users.operator, (Method::GET, &path), None, None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn decide_with(&self, node: usize, key: Option<&str>, body: Value) -> Reply {
        let path = format!("/exams/{}/device-requests/decide", self.exam);
        let to = (Method::POST, path.as_str());
        self.staff(node, &self.users.operator, to, key, Some(body))
            .await
    }

    async fn decide(&self, body: Value) -> Value {
        let reply = self.decide_with(0, Some(&key()), body).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    /// ID permintaan `device` yang terakhir.
    async fn request_id(&self, device: &str) -> String {
        sqlx::query_scalar(
            "SELECT id::text FROM device_change_requests WHERE device_id = $1
              ORDER BY requested_at DESC LIMIT 1",
        )
        .bind(device)
        .fetch_one(&mut self.env().superuser().await)
        .await
        .expect("permintaan")
    }

    async fn asks(&self, device: &str) -> String {
        self.refused(device, manual(), "device_approval_pending")
            .await;
        self.request_id(device).await
    }

    async fn end_session(&self, student: &str) -> Reply {
        let path = format!("/students/{student}/end-session");
        let to = (Method::POST, path.as_str());
        self.staff(0, &self.users.operator, to, None, None).await
    }

    pub(crate) async fn student_id(&self) -> String {
        self.rows("SELECT id::text FROM students").await.remove(0)
    }

    async fn audits(&self) -> Vec<Value> {
        self.rows(
            "SELECT jsonb_build_object('action', a.action, 'actor', a.actor_id,
                                       'type', a.resource_type, 'id', a.resource_id,
                                       'details', a.details)::text
               FROM audit_logs a
              WHERE a.action IN ('device_request:decide', 'student:end_session')
              ORDER BY a.created_at",
        )
        .await
        .iter()
        .map(|text| serde_json::from_str(text).expect("json"))
        .collect()
    }
}

#[tokio::test]
async fn disetujui_pengawas_lalu_siswa_masuk() {
    let room = room().await;
    room.start().await;
    let id = room.asks("hp").await;

    let listed = room.list("").await;
    let item = &listed["items"][0];
    assert_eq!(listed["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(listed["next_cursor"], Value::Null);
    let requested_at = item["requested_at"].clone();
    assert!(requested_at.is_string());
    assert_eq!(
        *item,
        json!({
            "id": id,
            "kind": "device_change",
            "status": "pending",
            "student_id": room.student_id().await,
            "student_name": "Siswa Sintetis",
            "nisn": null,
            "class_name": "X-1",
            "device_label": "Chrome · hp",
            "previous_device_label": null,
            "ip": "203.0.113.7",
            "requested_at": requested_at,
            "stale": false,
            "decided_at": null,
            "decided_by_name": null,
            "reason": null,
            "expires_at": null,
            "used_at": null,
        })
    );

    assert_eq!(
        room.decide(json!({ "request_ids": [id], "approve": true }))
            .await,
        json!({ "processed": [id], "skipped": [] })
    );
    assert_eq!(
        room.rows(
            "SELECT (expires_at - decided_at)::text FROM device_change_requests
              WHERE decided_at > now() - interval '1 minute'",
        )
        .await,
        vec!["00:15:00"]
    );
    room.enters("hp", retry()).await;
    assert_eq!(room.active_devices().await, vec!["hp"]);
    let item = room.list("").await["items"][0].clone();
    assert_eq!(item["status"], "approved");
    let operator = room
        .rows("SELECT username FROM users WHERE role = 'operator'")
        .await;
    assert_eq!(item["decided_by_name"], operator[0], "profil belum bernama");
    assert!(item["used_at"].is_string() && item["expires_at"].is_string());

    assert_eq!(
        room.audits().await,
        vec![json!({
            "action": "device_request:decide",
            "actor": room.users.operator.user,
            "type": "exam",
            "id": room.exam,
            "details": { "approve": true, "request_ids": [id] },
        })]
    );
}

#[tokio::test]
async fn setujui_massal_melewati_yang_lama_dan_penolakan_membawa_alasan() {
    let room = room().await;
    room.start().await;
    let old = room.asks("lama").await;
    room.exec(
        "UPDATE device_change_requests SET requested_at = requested_at - interval '16 minutes'",
    )
    .await;
    let fresh = room.asks("baru").await;
    let other = Uuid::now_v7().to_string();
    let listed = room.list("").await;
    let stale: Vec<_> = listed["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| (item["id"].clone(), item["stale"].clone()))
        .collect();
    assert_eq!(
        stale,
        vec![(json!(old), json!(true)), (json!(fresh), json!(false))]
    );

    assert_eq!(
        room.decide(json!({ "request_ids": [other, old, fresh, fresh], "approve": true }))
            .await,
        json!({
            "processed": [fresh],
            "skipped": [
                { "id": other, "reason": "not_found" },
                { "id": old, "reason": "stale" },
            ],
        })
    );
    // Dipilih sendirian, permintaan lama boleh disetujui.
    assert_eq!(
        room.decide(json!({ "request_ids": [old], "approve": true }))
            .await["processed"],
        json!([old])
    );
    assert_eq!(
        room.decide(json!({ "request_ids": [old], "approve": false }))
            .await,
        json!({ "processed": [], "skipped": [{ "id": old, "reason": "not_pending" }] })
    );

    // Penolakan massal tidak melewati permintaan lama, dan alasannya sampai ke siswa.
    let first = room.asks("satu").await;
    let second = room.asks("dua").await;
    room.exec(
        "UPDATE device_change_requests SET requested_at = requested_at - interval '16 minutes'
          WHERE status = 'pending'",
    )
    .await;
    let body = json!({
        "request_ids": [first, second],
        "approve": false,
        "reason": "  Kembali ke komputer 12 ",
    });
    assert_eq!(
        room.decide(body).await,
        json!({ "processed": [first, second], "skipped": [] })
    );
    for device in ["satu", "dua"] {
        assert_eq!(
            room.refused(device, retry(), "device_request_rejected")
                .await,
            json!({ "reason": "Kembali ke komputer 12" })
        );
    }
    // Yang dilewati tidak dicatat sebagai keputusan: hanya tiga aksi yang memutuskan sesuatu.
    let audits = room.audits().await;
    assert_eq!(audits.len(), 3);
    assert_eq!(
        audits[2]["details"],
        json!({
            "approve": false,
            "reason": "Kembali ke komputer 12",
            "request_ids": [first, second],
        })
    );
}

#[tokio::test]
async fn daftar_mendahulukan_yang_menunggu_dan_berhalaman() {
    let room = room().await;
    room.start().await;
    let mut ids = Vec::new();
    for device in ["a", "b", "c"] {
        ids.push(room.asks(device).await);
    }
    room.decide(json!({ "request_ids": [ids[0]], "approve": false }))
        .await;
    let mut seen = Vec::new();
    let mut query = "?limit=1".to_owned();
    loop {
        let page = room.list(&query).await;
        assert_eq!(page["items"].as_array().map(Vec::len), Some(1));
        seen.push(page["items"][0]["id"].as_str().expect("id").to_owned());
        match page["next_cursor"].as_str() {
            Some(cursor) => query = format!("?limit=1&cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(seen, vec![ids[1].clone(), ids[2].clone(), ids[0].clone()]);
}

#[tokio::test]
async fn kunci_idempoten_dan_validasi() {
    let room = room().await;
    room.start().await;
    let id = room.asks("hp").await;
    let approve = json!({ "request_ids": [id], "approve": true });

    let invalid = |field: &str, code: &str| json!([{ "field": field, "code": code }]);
    for (key, body, expected) in [
        (
            None,
            approve.clone(),
            invalid("Idempotency-Key", "required"),
        ),
        (
            Some("bukan-uuid"),
            approve.clone(),
            invalid("Idempotency-Key", "invalid"),
        ),
        (
            Some(key().as_str()),
            json!({ "approve": true }),
            invalid("request_ids", "required"),
        ),
        (
            Some(key().as_str()),
            json!({ "request_ids": ["x"], "approve": true }),
            invalid("request_ids", "invalid"),
        ),
        (
            Some(key().as_str()),
            json!({ "request_ids": [id] }),
            invalid("approve", "required"),
        ),
        (
            Some(key().as_str()),
            json!({ "request_ids": [id], "approve": true, "reason": "Boleh" }),
            invalid("reason", "invalid"),
        ),
    ] {
        let reply = room.decide_with(0, key, body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.body
        );
        assert_eq!(reply.body["details"]["fields"], expected, "{}", reply.body);
    }
    assert_eq!(room.requests().await, vec!["device_change|pending|hp|f"]);

    // Dua kiriman kembar bersamaan, lalu kiriman ulang: satu keputusan, jawaban yang sama.
    let key = key();
    let (one, two) = tokio::join!(
        room.decide_with(0, Some(&key), approve.clone()),
        room.decide_with(1, Some(&key), approve.clone()),
    );
    let again = room.decide_with(2, Some(&key), approve).await;
    for reply in [one, two, again] {
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.body, json!({ "processed": [id], "skipped": [] }));
    }
    let other = json!({ "request_ids": [id], "approve": false });
    let reply = room.decide_with(0, Some(&key), other).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "idempotency_conflict");
    assert_eq!(room.audits().await.len(), 1);
}

#[tokio::test]
async fn dua_pengawas_bersamaan_hanya_satu_yang_memutuskan() {
    let room = room().await;
    room.start().await;
    for round in 0..5 {
        let device = format!("p{round}");
        let id = room.asks(&device).await;
        let (yes, no) = (key(), key());
        let (approved, rejected) = tokio::join!(
            room.decide_with(
                0,
                Some(&yes),
                json!({ "request_ids": [id], "approve": true })
            ),
            room.decide_with(
                1,
                Some(&no),
                json!({ "request_ids": [id], "approve": false })
            ),
        );
        let lost = json!({ "processed": [], "skipped": [{ "id": id, "reason": "not_pending" }] });
        let won = json!({ "processed": [id], "skipped": [] });
        let status = room.requests().await.pop().expect("permintaan");
        if status.contains("approved") {
            assert_eq!((approved.body, rejected.body), (won, lost), "{round}");
        } else {
            assert_eq!((approved.body, rejected.body), (lost, won), "{round}");
        }
    }
    assert_eq!(room.audits().await.len(), 5);
}

#[tokio::test]
async fn keputusan_dikabarkan_ke_staf_ujian_dan_semua_staf() {
    let room = room().await;
    room.start().await;
    let id = room.asks("hp").await;
    let env = room.env();
    let listener = dragonfly::connect(&env.redis_url, Duration::from_millis(500))
        .await
        .expect("klien pendengar");
    let mut messages = listener.message_rx();
    let exam_staff = format!("exam:{}:staff", room.exam);
    for topic in ["staff", exam_staff.as_str()] {
        listener
            .subscribe(format!("t:{A}:{topic}"))
            .await
            .expect("subscribe");
    }
    room.decide(json!({ "request_ids": [id], "approve": true }))
        .await;
    // Tidak ada yang diputuskan: tidak ada event.
    room.decide(json!({ "request_ids": [id], "approve": true }))
        .await;
    room.enters("hp", retry()).await;

    let mut events = Vec::new();
    for _ in 0..4 {
        let message = tokio::time::timeout(Duration::from_secs(5), messages.recv())
            .await
            .expect("event tiba")
            .expect("pesan");
        let envelope: Value =
            serde_json::from_str(&message.value.convert::<String>().expect("teks")).expect("json");
        assert_eq!(envelope["type"], "device_event");
        events.push(envelope);
    }
    let student = room.student_id().await;
    for (event, topic) in events.iter().zip([exam_staff.as_str(), "staff"]) {
        assert_eq!(event["topic"], topic);
        assert_eq!(
            event["data"],
            json!({ "kind": "decided", "exam_id": room.exam, "student_ids": [student] })
        );
    }
    for event in &events[2..] {
        assert_eq!(event["data"]["kind"], "switched");
    }
    assert!(messages.try_recv().is_err(), "tidak ada event lain");
}

#[tokio::test]
async fn keluarkan_sesi_lama_melepas_perangkat_tanpa_mengubah_ujian() {
    let room = room().await;
    room.start().await;
    room.connected(FIRST).await;
    let student = room.student_id().await;

    let reply = room.end_session(&student).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert!(room.active_devices().await.is_empty());
    assert_eq!(
        room.rows("SELECT status FROM exam_participants").await,
        vec!["berlangsung"]
    );
    // Tanpa sesi pun berhasil.
    let reply = room.end_session(&student).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    room.enters("hp", manual()).await;
    assert!(room.requests().await.is_empty(), "tanpa izin");

    // Akun staf dan siswa yang tidak ada bukan sasarannya.
    for id in [
        room.users.guru.user.clone(),
        Uuid::now_v7().to_string(),
        "x".to_owned(),
    ] {
        let reply = room.end_session(&id).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
        assert_eq!(reply.body["details"]["entity"], "student");
    }
    let entry = json!({
        "action": "student:end_session",
        "actor": room.users.operator.user,
        "type": "student",
        "id": student,
        "details": {},
    });
    assert_eq!(room.audits().await, vec![entry.clone(), entry]);
}

#[tokio::test]
async fn reset_login_sebelum_mulai_dan_batas_ujian_serta_sekolah() {
    let room = room().await;
    room.connected(FIRST).await;
    room.refused("hp", reset(), "login_reset_pending").await;
    let id = room.request_id("hp").await;
    assert_eq!(room.list("").await["items"][0]["kind"], "login_reset");

    // Sekolah lain tidak melihat permintaan maupun siswanya, dan tidak dapat memutuskannya.
    let store = PgDeviceRequests::new(room.env().app_pool().await);
    let other = room
        .rows("SELECT id::text FROM tenants WHERE slug = 'sekolah-b'")
        .await;
    let other = TenantId::from_uuid(Uuid::parse_str(&other[0]).expect("uuid"));
    let exam = ExamId::from_uuid(Uuid::parse_str(&room.exam).expect("uuid"));
    let student = Uuid::parse_str(&room.student_id().await).expect("uuid");
    let all = DeviceRequestQuery {
        after: None,
        fetch: 10,
    };
    assert!(
        store
            .list(other, exam, &ExamCoverage::Whole, &all)
            .await
            .expect("daftar")
            .is_empty()
    );
    assert_eq!(
        store
            .student_account(other, StudentId::from_uuid(student))
            .await
            .expect("akun"),
        None
    );
    let stranger = room
        .env()
        .add_user_as(
            &other.to_string(),
            "proktor-b",
            "sandi-uji-123",
            "proktor",
            "active",
        )
        .await;
    let stranger = UserId::from_uuid(Uuid::parse_str(&stranger).expect("uuid"));
    let request = DeviceRequestId::from_uuid(Uuid::parse_str(&id).expect("uuid"));
    let outcome = store
        .decide(
            other,
            &Decision {
                exam,
                requests: vec![request],
                approve: true,
                reason: None,
            },
            &ExamCoverage::Whole,
            &IdempotentRequest {
                key: Uuid::now_v7(),
                user: stranger,
                route: "uji",
                request_hash: [0; 32],
            },
            &AuditEntry::new(
                Actor::User(stranger),
                AuditAction::DeviceRequestDecide,
                None,
            ),
        )
        .await
        .expect("keputusan");
    assert_eq!(
        outcome,
        DecideOutcome::Decided {
            decided: Decided {
                processed: vec![],
                skipped: vec![(request, DecisionSkip::NotFound)],
            },
            students: vec![],
        }
    );
    assert_eq!(room.list("").await["items"][0]["status"], "pending");

    // Ujian yang tidak ada → 404; belum ada baris peserta pun permintaannya dapat diputuskan.
    let path = format!("/exams/{}/device-requests/decide", Uuid::now_v7());
    let body = json!({ "request_ids": [id], "approve": true });
    let reply = room
        .staff(
            0,
            &room.users.operator,
            (Method::POST, &path),
            Some(&key()),
            Some(body.clone()),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    assert_eq!(room.decide(body).await["processed"], json!([id]));
    assert!(
        room.rows("SELECT id::text FROM exam_participants")
            .await
            .is_empty()
    );
    room.enters("hp", retry()).await;
}
