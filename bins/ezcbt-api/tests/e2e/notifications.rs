//! F2-07.1: lonceng notifikasi staf (PRD NTF-02, NTF-05; Q-173 opsi a, ADR-0032) lewat API: yang
//! terjadi saat staf tidak terhubung tetap tersimpan, dan hanya staf yang dapat membacanya. Hitungan
//! bersamaan, masa simpan, dan isolasi tenant diuji di `crates/infrastructure/tests/notifications.rs`.

use application::ports::rbac::RbacStore as _;
use axum::http::{Method, StatusCode};
use domain::audit::Actor;
use domain::authz::catalog::SYSTEM_ROLES;
use domain::tenant::TenantId;
use fred::interfaces::KeysInterface as _;
use infrastructure::postgres::PgRbacStore;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, PASSWORD, login};
use crate::device_requests::{FIRST, Room, manual, reset, room};
use crate::question_packages::call;
use crate::student_exams::{STUDENT_EXAMS, assert_code};
use crate::support::{A, HOST_A, Reply};

const BELL: &str = "/api/v1/admin/notifications";
const READ: &str = "/api/v1/admin/notifications/read";

impl Room {
    async fn bell(&self, who: &Login, query: &str) -> Reply {
        let path = format!("{BELL}{query}");
        call(self.env(), Method::GET, &path, who, None).await
    }

    pub(crate) async fn opened(&self, who: &Login, query: &str) -> Value {
        let reply = self.bell(who, query).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn reads(&self, who: &Login, up_to: &Value) -> Reply {
        let body = json!({ "up_to": up_to });
        call(self.env(), Method::POST, READ, who, Some(body)).await
    }

    async fn reports(&self) {
        let path = format!("{STUDENT_EXAMS}/{}/violations", self.exam);
        let body = json!({
            "client_event_id": Uuid::now_v7().to_string(),
            "type": "tab_hidden",
            "occurred_at": "2026-12-01T08:15:02.120Z",
        });
        let reply = call(self.env(), Method::POST, &path, &self.student, Some(body)).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
}

#[tokio::test]
async fn kejadian_saat_staf_tidak_terhubung_tersimpan_dan_dapat_ditandai() {
    let room = room().await;
    let (operator, admin) = (&room.users.operator, &room.users.admin);
    assert_eq!(
        room.opened(operator, "").await,
        json!({ "items": [], "unread": 0, "next_cursor": null })
    );

    // Tidak ada WebSocket staf yang terbuka selama kejadian ini.
    room.connected(FIRST).await;
    room.refused("hp", manual(), "account_in_use").await;
    room.refused("hp", manual(), "account_in_use").await;
    room.refused("hp", reset(), "login_reset_pending").await;
    room.start().await;
    room.reports().await;

    let bell = room.opened(operator, "").await;
    let items = bell["items"].as_array().expect("items");
    let kinds: Vec<_> = items
        .iter()
        .map(|item| (item["kind"].clone(), item["data"].clone()))
        .collect();
    let device = |kind: &str| {
        let data = json!({
            "kind": kind, "device_label": "Chrome · hp", "previous_device_label": null,
        });
        (json!("device_event"), data)
    };
    // Percobaan kedua dalam semenit tidak dicatat lagi, sama dengan event-nya.
    assert_eq!(
        kinds,
        [
            (
                json!("violation"),
                json!({
                    "type": "tab_hidden", "strikes": 1, "strike_limit": 5, "blocked": false,
                })
            ),
            device("reset_requested"),
            device("account_in_use"),
        ]
    );
    let student = room.rows("SELECT id::text FROM students").await.remove(0);
    for item in items {
        assert_eq!(item["exam_id"], room.exam.as_str());
        assert_eq!(item["exam_title"], "PSAT perangkat");
        assert_eq!(item["student_id"], student.as_str());
        assert_eq!(item["student_name"], "Siswa Sintetis");
        assert_eq!(item["class_name"], "X-1");
        assert_eq!(item["read"], false);
        assert!(item["created_at"].is_string());
    }
    assert!(items[0]["participant_id"].is_string());
    assert_eq!(items[1]["participant_id"], Value::Null, "belum mulai");
    assert_eq!(bell["unread"], 3);

    // Halaman kecil, lalu lanjutannya.
    let first = room.opened(operator, "?limit=2").await;
    assert_eq!(first["items"].as_array().expect("items")[..], items[..2]);
    let cursor = first["next_cursor"].as_str().expect("cursor");
    let rest = room
        .opened(operator, &format!("?limit=2&cursor={cursor}"))
        .await;
    assert_eq!(rest["items"].as_array().expect("items")[..], items[2..]);
    assert_eq!(rest["next_cursor"], Value::Null);

    // Penanda baca milik masing-masing staf.
    let done = room.reads(operator, &items[0]["id"]).await;
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.body);
    let after = room.opened(operator, "").await;
    assert_eq!(after["unread"], 0);
    assert_eq!(after["items"][2]["read"], true);
    assert_eq!(room.opened(admin, "").await["unread"], 3);

    // Staf yang ditambahkan sesudahnya mulai dari lonceng kosong.
    let env = room.env();
    let id = env
        .add_user_as(A, "proktor-baru", PASSWORD, "proktor", "active")
        .await;
    let tenant = TenantId::from_uuid(Uuid::parse_str(A).expect("tenant"));
    PgRbacStore::new(env.app_pool().await)
        .seed_system_roles(tenant, SYSTEM_ROLES, Actor::System)
        .await
        .expect("peran sistem");
    let new = login(env, &id, "proktor-baru").await;
    assert_eq!(room.opened(&new, "").await["items"], json!([]));
}

#[tokio::test]
async fn hanya_staf_dan_masukan_yang_salah_ditolak() {
    let room = room().await;
    let (admin, student) = (&room.users.admin, &room.student);
    assert_code(
        &room.bell(student, "").await,
        StatusCode::FORBIDDEN,
        "forbidden",
    );
    let up_to = json!(Uuid::now_v7().to_string());
    let denied = room.reads(student, &up_to).await;
    assert_code(&denied, StatusCode::FORBIDDEN, "forbidden");

    for (query, field) in [("?cursor=zz", "cursor"), ("?limit=0", "limit")] {
        let reply = room.bell(admin, query).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        let fields = json!([{ "field": field, "code": "invalid" }]);
        assert_eq!(reply.body["details"]["fields"], fields);
    }
    for (value, code) in [("", "required"), ("bukan-uuid", "invalid")] {
        let reply = room.reads(admin, &json!(value)).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        let fields = json!([{ "field": "up_to", "code": code }]);
        assert_eq!(reply.body["details"]["fields"], fields);
    }
    let unknown = room.reads(admin, &up_to).await;
    assert_code(&unknown, StatusCode::NOT_FOUND, "not_found");

    // Sekolah yang ditangguhkan tetap membaca dan menandai.
    room.start().await;
    room.reports().await;
    room.exec("UPDATE tenants SET status = 'suspended'").await;
    let key = format!("host:{HOST_A}");
    let _: i64 = room.env().redis.del(key).await.expect("cache host");
    let bell = room.opened(admin, "").await;
    let done = room.reads(admin, &bell["items"][0]["id"]).await;
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.body);
    assert_eq!(room.opened(admin, "").await["unread"], 0);
}
