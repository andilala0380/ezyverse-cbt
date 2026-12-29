//! F0-19: gateway WebSocket lewat TCP asli dengan PostgreSQL dan Dragonfly asli (BE §11, §18):
//! tiket, frame klien, `seq` berurutan di 2 node, `authz_changed`, `force_logout`, antrean penuh
//! (4008), batas diam, presence, dan `reconnect_hint`.

use std::time::Duration;

use api::ws::HubConfig;
use application::ports::realtime::{AuthzAudience, Event, EventPublisher};
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Request, StatusCode};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use fred::interfaces::{KeysInterface as _, PubsubInterface as _};
use infrastructure::dragonfly::DragonflyPublisher;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::support::{A, Env, HOST_A, HOST_B, setup, setup_with};
use crate::ws_client::{Frame, WsClient, connect};

const PASSWORD: &str = "kata-sandi-uji-1";
const DEVICE: &str = "perangkat-uji";
const ROLE_STAFF: &str = "0193a000-0000-7000-8000-0000000019a1";
const ROLE_STUDENT: &str = "0193a000-0000-7000-8000-0000000019a2";

fn tenant() -> TenantId {
    TenantId::from_uuid(Uuid::parse_str(A).expect("uuid"))
}

fn user_id(raw: &str) -> UserId {
    UserId::from_uuid(Uuid::parse_str(raw).expect("uuid"))
}

async fn login(env: &Env, username: &str) -> String {
    let body = json!({ "username": username, "password": PASSWORD, "device_id": DEVICE });
    let reply = env
        .send(
            Request::post("/api/v1/auth/login")
                .header(HOST, HOST_A)
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["access_token"]
        .as_str()
        .expect("access_token")
        .to_owned()
}

fn call(path: &str, access: Option<&str>) -> axum::http::request::Builder {
    let request = Request::post(path).header(HOST, HOST_A);
    match access {
        Some(access) => request.header(AUTHORIZATION, format!("Bearer {access}")),
        None => request,
    }
}

async fn ticket(env: &Env, access: &str) -> String {
    let reply = env
        .send(
            call("/api/v1/ws/ticket", Some(access))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let ticket = reply.body["ticket"].as_str().expect("ticket").to_owned();
    assert_eq!(reply.body.as_object().map(|body| body.len()), Some(1));
    ticket
}

pub(crate) async fn open(env: &Env, node: usize, access: &str) -> WsClient {
    let ticket = ticket(env, access).await;
    connect(env.addrs[node], HOST_A, &format!("/ws?ticket={ticket}"))
        .await
        .open()
}

/// Jumlah node yang melanggani `channel`.
async fn subscribers(env: &Env, channel: &str) -> i64 {
    let reply: Vec<String> = env.redis.pubsub_numsub(channel).await.expect("NUMSUB");
    reply
        .get(1)
        .and_then(|count| count.parse().ok())
        .expect("jumlah")
}

pub(crate) async fn wait_subscribers(env: &Env, channel: &str, expected: i64) {
    for _ in 0..100 {
        if subscribers(env, channel).await == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "{channel}: penerima {} ≠ {expected}",
        subscribers(env, channel).await
    );
}

pub(crate) fn error_frame(frame: &Frame, topic: Value, code: &str) {
    let body = frame.json();
    assert_eq!(body["type"], "error", "{body}");
    assert_eq!(body["topic"], topic, "{body}");
    assert_eq!(body["data"], json!({ "code": code }), "{body}");
    assert!(body.get("tenant_id").is_none() && body.get("seq").is_none());
}

#[tokio::test]
async fn tiket_sekali_pakai_dan_frame_klien() {
    let env = setup().await;
    let user = env.add_user(A, "siswa-ws", PASSWORD, "active").await;
    let access = login(&env, "siswa-ws").await;

    // Tanpa access token (Q-087).
    let reply = env
        .send(
            call("/api/v1/ws/ticket", None)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.body["code"], "token_expired");

    let issued = ticket(&env, &access).await;
    assert_eq!(issued.len(), 64);
    assert!(
        issued
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );

    // Tiket tidak ada, tidak sah, atau milik tenant lain (Q-085, Q-087).
    let missing = format!("/ws?ticket={}", "0".repeat(64));
    for path in ["/ws", "/ws?ticket=", "/ws?ticket=abc", missing.as_str()] {
        let (status, body) = connect(env.addrs[0], HOST_A, path).await.rejected();
        assert_eq!(
            (status, &body["code"]),
            (401, &json!("ws_ticket_invalid")),
            "{path}"
        );
    }
    let path = format!("/ws?ticket={issued}");
    let (status, body) = connect(env.addrs[0], HOST_B, &path).await.rejected();
    assert_eq!((status, &body["code"]), (401, &json!("ws_ticket_invalid")));

    // Tiket berlaku di node mana pun di host tenant penerbitnya, sekali saja.
    let mut ws = connect(env.addrs[1], HOST_A, &path).await.open();
    let (status, body) = connect(env.addrs[2], HOST_A, &path).await.rejected();
    assert_eq!((status, &body["code"]), (401, &json!("ws_ticket_invalid")));

    // Langganan yang ditolak dan frame tidak sah dibalas galat; koneksi tetap terbuka (Q-084, Q-088).
    let other = format!("t:{}:staff", Uuid::now_v7());
    ws.send_json(json!({ "type": "subscribe", "topic": other }))
        .await;
    error_frame(&ws.recv().await, json!(other), "forbidden");
    let exam = format!("exam:{}:staff", Uuid::now_v7());
    ws.send_json(json!({ "type": "subscribe", "topic": exam }))
        .await;
    error_frame(&ws.recv().await, json!(exam), "forbidden");
    ws.send_json(json!({ "type": "subscribe", "topic": "nilai" }))
        .await;
    error_frame(&ws.recv().await, json!("nilai"), "validation_failed");
    ws.send_text("bukan json").await;
    error_frame(&ws.recv().await, Value::Null, "validation_failed");
    ws.send_json(json!({ "type": "kick" })).await;
    error_frame(&ws.recv().await, Value::Null, "validation_failed");

    // `ping`, `ack`, dan `unsubscribe` topik dikenal tidak dibalas; `ping` memperbarui presence.
    let presence = format!("t:{A}:presence:{user}");
    let _: i64 = env.redis.del(&presence).await.expect("DEL");
    ws.send_json(json!({ "type": "ping" })).await;
    ws.send_json(json!({ "type": "ack", "seq": 1 })).await;
    ws.send_json(json!({ "type": "unsubscribe", "topic": "staff" }))
        .await;
    ws.send_json(json!({ "type": "unsubscribe", "topic": "?" }))
        .await;
    error_frame(&ws.recv().await, json!("?"), "validation_failed");
    let device: Option<String> = env.redis.get(&presence).await.expect("GET");
    assert_eq!(device.as_deref(), Some(DEVICE));
    let ttl: i64 = env.redis.ttl(&presence).await.expect("TTL");
    assert!((1..=45).contains(&ttl), "{ttl}");

    // Frame lebih dari 4 KiB menutup koneksi 1009 (Q-088).
    ws.send_json(json!({ "type": "ping", "pad": "x".repeat(5000) }))
        .await;
    assert_eq!(ws.recv().await, Frame::Close(Some(1009)));

    // Sesi pemilik tiket sudah dicabut (Q-085).
    let revoked = ticket(&env, &access).await;
    let reply = env
        .send(
            call("/api/v1/auth/logout", Some(&access))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let path = format!("/ws?ticket={revoked}");
    let (status, body) = connect(env.addrs[0], HOST_A, &path).await.rejected();
    assert_eq!((status, &body["code"]), (401, &json!("session_revoked")));
}

/// Peran kustom sintetis: `pengawas_uji` (staf) dan `siswa` (bukan staf).
async fn seed_roles(env: &Env, both: &str, staff_only: &str) {
    let sql = format!(
        "INSERT INTO roles (tenant_id, id, key, name) VALUES
             ('{A}', '{ROLE_STAFF}', 'pengawas_uji', 'Pengawas Uji'),
             ('{A}', '{ROLE_STUDENT}', 'siswa', 'Siswa');
         INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth) VALUES
             ('{A}', '{ROLE_STAFF}', '{ROLE_STAFF}', 0),
             ('{A}', '{ROLE_STUDENT}', '{ROLE_STUDENT}', 0);
         INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, exam_id, valid_from) VALUES
             ('{A}', gen_random_uuid(), '{both}', '{ROLE_STAFF}', 'tenant', NULL, now()),
             ('{A}', gen_random_uuid(), '{both}', '{ROLE_STUDENT}', 'tenant', NULL, now()),
             ('{A}', gen_random_uuid(), '{staff_only}', '{ROLE_STAFF}', 'tenant', NULL, now());"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut env.superuser().await)
        .await
        .expect("seed peran");
}

fn seq(frame: &Frame) -> i64 {
    frame.json()["seq"].as_i64().expect("seq")
}

#[tokio::test]
async fn dua_node_seq_berurutan_authz_changed_dan_force_logout() {
    let env = setup().await;
    let switcher = env.add_user(A, "staf-ws-1", PASSWORD, "active").await;
    let staff = env.add_user(A, "staf-ws-2", PASSWORD, "active").await;
    seed_roles(&env, &switcher, &staff).await;
    let switcher_access = login(&env, "staf-ws-1").await;
    let mut a = open(&env, 0, &switcher_access).await;
    let mut b = open(&env, 1, &login(&env, "staf-ws-2").await).await;
    let staff_channel = format!("t:{A}:staff");
    wait_subscribers(&env, &staff_channel, 2).await;
    wait_subscribers(&env, "platform:broadcast", 2).await;

    // `seq` naik berurutan tanpa celah di kedua node, walau dipublish serentak (ADR-0007 butir 3).
    let mut publishers = Vec::new();
    for _ in 0..3 {
        let publisher = DragonflyPublisher::new(env.redis.clone());
        publishers.push(tokio::spawn(async move {
            for _ in 0..20 {
                publisher
                    .publish(tenant(), &Event::AuthzChanged(AuthzAudience::Staff))
                    .await;
            }
        }));
    }
    for publisher in publishers {
        publisher.await.expect("publish");
    }
    let mut seen = [Vec::new(), Vec::new()];
    for (client, seen) in [&mut a, &mut b].into_iter().zip(&mut seen) {
        for _ in 0..60 {
            let frame = client.recv().await;
            assert_eq!(frame.json()["topic"], "staff");
            seen.push(seq(&frame));
        }
    }
    assert!(
        seen[0].windows(2).all(|pair| pair[1] == pair[0] + 1),
        "{:?}",
        seen[0]
    );
    assert_eq!(seen[0], seen[1]);

    // Beralih ke peran `siswa` saja: `authz_changed` di kanal pengguna, lalu kanal staf dilepas
    // node 0 (Q-086).
    let reply = env
        .send(
            Request::put("/api/v1/auth/session/roles")
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {switcher_access}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "role_ids": [ROLE_STUDENT] }).to_string(),
                ))
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let changed = a.recv().await.json();
    assert_eq!(changed["type"], "authz_changed");
    assert_eq!(changed["topic"], format!("user:{switcher}"));
    assert_eq!(changed["data"], json!({}));
    wait_subscribers(&env, &staff_channel, 1).await;
    wait_subscribers(&env, "platform:broadcast", 1).await;

    // Event staf tidak lagi sampai ke koneksi A; event berikutnya di kanal pengguna sampai.
    let publisher = DragonflyPublisher::new(env.redis.clone());
    publisher
        .publish(tenant(), &Event::AuthzChanged(AuthzAudience::Staff))
        .await;
    let session = sqlx::query_scalar::<_, String>(
        "SELECT id::text FROM sessions WHERE user_id = $1::uuid AND revoked_at IS NULL",
    )
    .bind(&switcher)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("sesi");
    publisher
        .publish(
            tenant(),
            &Event::ForceLogout {
                user: user_id(&switcher),
                session: SessionId::from_uuid(Uuid::parse_str(&session).expect("uuid")),
            },
        )
        .await;
    assert_eq!(b.recv().await.json()["type"], "authz_changed");
    // `force_logout` untuk sesi koneksi ini diteruskan, lalu koneksi ditutup 1000 (Q-089).
    let logout = a.recv().await.json();
    assert_eq!(logout["type"], "force_logout");
    assert_eq!(logout["data"], json!({ "session_id": session }));
    assert_eq!(a.recv().await, Frame::Close(Some(1000)));
    wait_subscribers(&env, &format!("t:{A}:user:{switcher}"), 0).await;
}

#[tokio::test]
async fn antrean_keluar_penuh_ditutup_4008() {
    let env = setup_with(HubConfig::new(8)).await;
    let user = env.add_user(A, "siswa-lambat", PASSWORD, "active").await;
    let mut ws = open(&env, 0, &login(&env, "siswa-lambat").await).await;
    let channel = format!("t:{A}:user:{user}");
    wait_subscribers(&env, &channel, 1).await;

    // Klien tidak membaca: penyangga TCP penuh, lalu antrean 8 pesan penuh (BE §11.2).
    let payload = format!(r#"{{"type":"uji","pad":"{}"}}"#, "x".repeat(16 * 1024));
    for _ in 0..1000 {
        let _: i64 = env
            .redis
            .publish(&channel, payload.as_str())
            .await
            .expect("PUBLISH");
    }
    let mut texts = 0;
    let close = loop {
        match ws.recv().await {
            Frame::Text(_) => texts += 1,
            Frame::Close(code) => break code,
        }
    };
    assert_eq!(close, Some(4008), "setelah {texts} pesan");
    assert!(texts < 1000);
}

#[tokio::test]
async fn batas_diam_presence_dan_reconnect_hint() {
    let env = setup_with(HubConfig {
        outbound_queue: 256,
        idle_timeout: Duration::from_secs(1),
    })
    .await;
    let user = env.add_user(A, "siswa-diam", PASSWORD, "active").await;
    let access = login(&env, "siswa-diam").await;

    // Tanpa frame klien selama batas diam → 1000 (Q-089).
    let mut idle = open(&env, 0, &access).await;
    assert_eq!(idle.recv().await, Frame::Close(Some(1000)));

    // `ping` menjaga koneksi tetap terbuka dan tidak dibalas.
    let mut ws = open(&env, 0, &access).await;
    for _ in 0..5 {
        ws.send_json(json!({ "type": "ping" })).await;
        assert_eq!(ws.recv_within(Duration::from_millis(400)).await, None);
    }
    let device: Option<String> = env
        .redis
        .get(format!("t:{A}:presence:{user}"))
        .await
        .expect("GET");
    assert_eq!(device.as_deref(), Some(DEVICE));

    // Node berhenti: `reconnect_hint`, lalu sisa koneksi ditutup 1001 (Q-090).
    ws.send_json(json!({ "type": "ping" })).await;
    env.hubs[0].drain(Duration::from_millis(300)).await;
    let hint = ws.recv().await.json();
    assert_eq!(
        hint,
        json!({ "type": "reconnect_hint", "tenant_id": A, "topic": null, "seq": null,
                "at": hint["at"], "data": {} })
    );
    assert!(hint["at"].as_str().is_some_and(|at| at.ends_with('Z')));
    assert_eq!(ws.recv().await, Frame::Close(Some(1001)));

    // Koneksi baru ke node yang sedang berhenti langsung diberi petunjuk dan ditutup.
    let mut late = open(&env, 0, &access).await;
    assert_eq!(late.recv().await.json()["type"], "reconnect_hint");
    assert_eq!(late.recv().await, Frame::Close(Some(1001)));
    // Node lain tetap menerima koneksi.
    let mut other = open(&env, 1, &access).await;
    other.send_json(json!({ "type": "x" })).await;
    error_frame(&other.recv().await, Value::Null, "validation_failed");
}
