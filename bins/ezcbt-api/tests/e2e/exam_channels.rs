//! F2-01.1: kanal ujian di gateway WebSocket (BE §9.8, §11.3; Q-159 opsi a, ADR-0023) lewat TCP asli
//! di beberapa node: `exam:{eid}:staff` hanya bagi pemegang `exams:monitor`, dan peserta otomatis
//! mengikuti `exam:{eid}:students` walau *Mulai* dilayani node lain.

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use application::exam_channels::ExamChannels;
use application::ports::authz::{Action, Authorizer, EffectivePermissions, Principal, Resource};
use application::ports::realtime::{Event, EventPublisher as _, StaffAudience};
use application::realtime::ConnCtx;
use axum::http::{Method, StatusCode};
use domain::exam::ExamId;
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use fred::interfaces::PubsubInterface as _;
use infrastructure::dragonfly::DragonflyPublisher;
use infrastructure::postgres::{PgExams, PgMonitoring, PgStudentExams};
use serde_json::{Value, json};
use shared::error::{AppError, ErrorCode};
use uuid::Uuid;

use crate::access_manage;
use crate::authz::{login, role_permissions};
use crate::device_requests::{Room, room};
use crate::question_packages::{self, tenant};
use crate::realtime::{error_frame, open, wait_subscribers};
use crate::support::A;
use crate::ws_client::{Frame, WsClient};

const QUIET: Duration = Duration::from_millis(400);

impl Room {
    fn topic(&self, audience: &str) -> String {
        format!("exam:{}:{audience}", self.exam)
    }

    async fn members(&self, audience: &str, nodes: i64) {
        let channel = format!("t:{A}:{}", self.topic(audience));
        wait_subscribers(self.env(), &channel, nodes).await;
    }

    /// Event staf ujian ini.
    async fn announce(&self) {
        let exam = ExamId::from_uuid(Uuid::parse_str(&self.exam).expect("uuid"));
        let event = Event::DeviceDecided {
            audience: StaffAudience::ExamStaff,
            exam,
            students: Vec::new(),
        };
        DragonflyPublisher::new(self.env().redis.clone())
            .publish(tenant(A), &event)
            .await;
    }
}

async fn subscribe(ws: &mut WsClient, topic: &str) -> Frame {
    ws.send_json(json!({ "type": "subscribe", "topic": topic }))
        .await;
    ws.recv().await
}

fn subscribed(frame: &Frame, topic: &str) {
    let body = frame.json();
    assert_eq!(body["type"], "subscribed", "{body}");
    assert_eq!(body["topic"], topic);
    assert_eq!(body["data"], json!({}));
    assert!(body["at"].is_string());
    assert!(body.get("tenant_id").is_none() && body.get("seq").is_none());
}

#[tokio::test]
async fn pencabutan_izin_menghentikan_langganan_tanpa_login_ulang() {
    let room = room().await;
    let env = room.env();
    let topic = room.topic("staff");
    // Guru tanpa penugasan pengawas dan siswa peserta ujian itu sendiri ditolak.
    let mut guru = open(env, 0, &room.users.guru.access).await;
    error_frame(
        &subscribe(&mut guru, &topic).await,
        json!(topic),
        "forbidden",
    );
    let mut student = open(env, 0, &room.student.access).await;
    for audience in ["staff", "students"] {
        let topic = room.topic(audience);
        error_frame(
            &subscribe(&mut student, &topic).await,
            json!(topic),
            "forbidden",
        );
    }
    room.members("staff", 0).await;

    let (role, _) = role_permissions(env, "pengawas").await;
    let granted = access_manage::call(
        env,
        Method::POST,
        "assignments",
        &room.users.admin,
        Some(json!({
            "user_id": room.users.guru.user,
            "role_id": role,
            "scope": { "type": "tenant" },
        })),
    )
    .await;
    assert_eq!(granted.status, StatusCode::CREATED, "{}", granted.body);
    let assignment = granted.body["id"].as_str().expect("id").to_owned();
    let teacher = login(env, &room.users.guru.user, "authz-guru").await;

    // Dua node; masing-masing menerima event setelah `subscribed`.
    let mut watcher = open(env, 1, &teacher.access).await;
    subscribed(&subscribe(&mut watcher, &topic).await, &topic);
    let mut operator = open(env, 2, &room.users.operator.access).await;
    subscribed(&subscribe(&mut operator, &topic).await, &topic);
    room.members("staff", 2).await;
    room.announce().await;
    for ws in [&mut watcher, &mut operator] {
        let event = ws.recv().await.json();
        assert_eq!(
            (&event["type"], &event["topic"]),
            (&json!("device_event"), &json!(topic))
        );
    }

    let revoked = access_manage::call(
        env,
        Method::DELETE,
        &format!("assignments/{assignment}"),
        &room.users.admin,
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT, "{}", revoked.body);
    room.members("staff", 1).await;
    // `authz_changed` untuk semua staf, lalu pemberitahuan bahwa langganannya dihentikan.
    assert_eq!(watcher.recv().await.json()["type"], "authz_changed");
    error_frame(&watcher.recv().await, json!(topic), "forbidden");
    room.announce().await;
    assert_eq!(watcher.recv_within(QUIET).await, None, "tidak ada event");
    error_frame(
        &subscribe(&mut watcher, &topic).await,
        json!(topic),
        "forbidden",
    );
    // Operator tetap berlangganan, sampai ia berhenti sendiri.
    assert_eq!(operator.recv().await.json()["type"], "authz_changed");
    assert_eq!(operator.recv().await.json()["type"], "device_event");
    operator
        .send_json(json!({ "type": "unsubscribe", "topic": topic }))
        .await;
    room.members("staff", 0).await;
}

/// Mengizinkan semua aksi, sehingga yang menolak hanya batas tenant.
struct AllowAll;

impl Authorizer for AllowAll {
    async fn authorize(&self, _: &Principal, _: Action, _: &Resource) -> Result<(), AppError> {
        Ok(())
    }

    async fn effective_permissions(&self, _: &Principal) -> Result<EffectivePermissions, AppError> {
        unreachable!()
    }
}

#[tokio::test]
async fn ujian_sekolah_lain_ditolak_seperti_ujian_yang_tidak_ada() {
    let room = room().await;
    let pool = room.env().app_pool().await;
    let channels = ExamChannels::new(
        PgExams::new(pool.clone()),
        PgStudentExams::new(pool.clone()),
        PgMonitoring::new(pool),
        AllowAll,
    );
    let other = room
        .rows("SELECT id::text FROM tenants WHERE slug = 'sekolah-b'")
        .await;
    let ctx = |tenant: TenantId| ConnCtx {
        tenant,
        user: UserId::from_uuid(Uuid::parse_str(&room.student.user).expect("uuid")),
        session: SessionId::from_uuid(Uuid::now_v7()),
        device: None,
        active_roles: vec!["proktor".to_owned()],
        client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
    };
    let exam = ExamId::from_uuid(Uuid::parse_str(&room.exam).expect("uuid"));
    let own = ctx(tenant(A));
    let stranger = ctx(tenant(&other[0]));
    channels.monitor(&own, exam).await.expect("sekolah sendiri");
    for (ctx, exam) in [(&stranger, exam), (&own, ExamId::from_uuid(Uuid::now_v7()))] {
        let err = channels.monitor(ctx, exam).await.expect_err("ditolak");
        assert_eq!(err.code(), ErrorCode::Forbidden);
    }

    room.start().await;
    let now = time::OffsetDateTime::now_utc();
    assert_eq!(channels.joined(&own, now).await.expect("daftar"), [exam]);
    assert!(
        channels
            .joined(&stranger, now)
            .await
            .expect("daftar")
            .is_empty()
    );
}

#[tokio::test]
async fn peserta_mengikuti_kanal_ujian_dari_node_mana_pun() {
    let room = room().await;
    let env = room.env();
    // Terdaftar tetapi belum mulai: belum mengikuti kanalnya.
    let mut ws = open(env, 1, &room.student.access).await;
    wait_subscribers(env, &format!("t:{A}:user:{}", room.student.user), 1).await;
    room.members("students", 0).await;

    // *Mulai* dilayani node 0, soketnya di node 1.
    room.start().await;
    room.members("students", 1).await;
    let payload = json!({ "type": "uji", "topic": room.topic("students"), "seq": 1, "data": {} });
    let channel = format!("t:{A}:{}", room.topic("students"));
    let () = env
        .redis
        .publish(&channel, payload.to_string())
        .await
        .expect("publish");
    let received: Value = ws.recv().await.json();
    assert_eq!(received, payload, "`exam_joined` tidak sampai ke klien");

    // Menyambung ulang di node lain, juga setelah ujiannya dikumpulkan.
    drop(ws);
    room.members("students", 0).await;
    room.exec("UPDATE exam_participants SET status = 'selesai', finished_at = now()")
        .await;
    let again = open(env, 2, &room.student.access).await;
    room.members("students", 1).await;
    drop(again);
    room.members("students", 0).await;

    // Jendela pengumpulan sudah tutup.
    room.exec(
        "UPDATE exam_session_windows
            SET starts_at = now() - interval '2 hours', ends_at = now() - interval '16 minutes'",
    )
    .await;
    let mut late = open(env, 2, &room.student.access).await;
    late.send_json(json!({ "type": "unsubscribe", "topic": "?" }))
        .await;
    error_frame(&late.recv().await, json!("?"), "validation_failed");
    room.members("students", 0).await;
}

#[tokio::test]
async fn dragonfly_mati_menutup_koneksi_pengawas_dan_membiarkan_siswa() {
    let room = room().await;
    let env = room.env();
    let topic = room.topic("staff");
    let mut watcher = open(env, 0, &room.users.operator.access).await;
    subscribed(&subscribe(&mut watcher, &topic).await, &topic);
    // Staf di node yang sama tanpa layar pengawas.
    let mut staff = open(env, 0, &room.users.guru.access).await;
    let mut student = open(env, 0, &room.student.access).await;

    env.dragonfly.stop().await.expect("hentikan dragonfly");
    let closed = watcher.recv_within(Duration::from_secs(5)).await;
    assert_eq!(closed, Some(Frame::Close(Some(1000))));
    assert_eq!(student.recv_within(QUIET).await, None, "siswa");
    assert_eq!(staff.recv_within(QUIET).await, None, "staf lain");
    // Tiket baru tidak bisa diterbitkan, sehingga klien beralih ke polling (FE §10.4).
    let operator = &room.users.operator;
    let ticket =
        question_packages::call(env, Method::POST, "/api/v1/ws/ticket", operator, None).await;
    assert!(ticket.status.is_server_error(), "{}", ticket.status);
}
