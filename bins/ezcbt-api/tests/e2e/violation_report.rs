//! F2-08.1: `GET /admin/exams/{id}/violations` dan `/focus-indicators` (PRD AUD-01, 9; Q-175 opsi a)
//! dari kejadian yang ditulis rutenya masing-masing. Urutan lintas halaman, saringan, dan isolasinya
//! diuji rinci di `crates/infrastructure/tests/violation_report.rs`; matriks peran di `tests/authz`.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::device_requests::{Room, manual, room};
use crate::question_packages::call;
use crate::student_exams::STUDENT_EXAMS;
use crate::support::Reply;

impl Room {
    async fn logs(&self, route: &str, kind: &str) {
        let path = format!("{STUDENT_EXAMS}/{}/{route}", self.exam);
        let body = json!({
            "client_event_id": Uuid::now_v7().to_string(),
            "type": kind,
            "occurred_at": "2026-12-01T08:15:02.120Z",
        });
        let reply = call(self.env(), Method::POST, &path, &self.student, Some(body)).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    async fn acts(&self, path: &str, key: Option<&str>, body: Option<Value>) {
        let path = format!("/exams/{}/{path}", self.exam);
        let to = (Method::POST, path.as_str());
        let reply = self.staff(0, &self.users.operator, to, key, body).await;
        assert!(reply.status.is_success(), "{path}: {}", reply.body);
    }

    async fn timeline(&self, route: &str) -> Reply {
        let path = format!("/exams/{}/{route}", self.exam);
        self.staff(1, &self.users.operator, (Method::GET, &path), None, None)
            .await
    }
}

#[tokio::test]
async fn kejadian_dari_semua_rute_tampil_dalam_satu_linimasa() {
    let room = room().await;
    room.start().await;
    let participant = room.participant().await;
    room.logs("violations", "tab_hidden").await;
    room.logs("indicators", "render_stalled").await;
    room.acts(
        &format!("participants/{participant}/warn"),
        None,
        Some(json!({ "message": "Fokus pada layar." })),
    )
    .await;
    let key = Uuid::now_v7().to_string();
    let extend = json!({ "all": true, "minutes": 10, "reason": "Listrik padam" });
    room.acts("extend-time", Some(&key), Some(extend)).await;
    room.refused("perangkat-lain", manual(), "device_approval_pending")
        .await;
    room.acts(
        &format!("participants/{participant}/force-submit"),
        None,
        None,
    )
    .await;

    // Halaman berisi dua, dari node lain.
    let mut items = Vec::new();
    let mut query = "violations?limit=2".to_owned();
    loop {
        let reply = room.timeline(&query).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        items.extend(reply.body["items"].as_array().expect("items").clone());
        match reply.body["next_cursor"].as_str() {
            Some(cursor) => query = format!("violations?limit=2&cursor={cursor}"),
            None => break,
        }
    }
    let kinds: Vec<_> = items.iter().map(|item| item["kind"].as_str()).collect();
    assert_eq!(
        kinds,
        [
            "violation",
            "focus_indicator",
            "warning",
            "time_extension",
            "device_request",
            "force_submit"
        ]
        .map(Some)
    );
    let student = json!({
        "id": items[0]["student"]["id"],
        "name": "Siswa Sintetis",
        "nisn": null,
        "class_name": "X-1",
    });
    assert!(student["id"].is_string());
    let operator = json!({ "type": "staff", "name": items[2]["actor"]["name"] });
    assert!(operator["name"].is_string());
    let device = &items[4]["data"]["device_label"];
    assert_eq!(device, "Chrome · perangkat-lain");
    for (item, who, actor, data) in [
        (
            &items[0],
            &student,
            &Value::Null,
            json!({ "type": "tab_hidden", "occurred_at": "2026-12-01T08:15:02.12Z",
                    "unblocked": null, "resolved": null }),
        ),
        (
            &items[1],
            &student,
            &Value::Null,
            json!({ "type": "render_stalled", "occurred_at": "2026-12-01T08:15:02.12Z" }),
        ),
        (
            &items[2],
            &student,
            &operator,
            json!({ "message": "Fokus pada layar.", "acknowledged_at": null }),
        ),
        (
            &items[3],
            &Value::Null,
            &operator,
            json!({ "minutes": 10, "reason": "Listrik padam", "session_slot_name": "Sesi 1" }),
        ),
        (
            &items[4],
            &student,
            &Value::Null,
            json!({ "kind": "device_change", "status": "pending", "device_label": device,
                    "previous_device_label": items[4]["data"]["previous_device_label"],
                    "reason": null, "decided_at": null, "used_at": null }),
        ),
        (
            &items[5],
            &student,
            &operator,
            json!({ "previous_status": "berlangsung", "reason": null }),
        ),
    ] {
        assert_eq!(
            (&item["student"], &item["actor"], &item["data"]),
            (who, actor, &data),
            "{item}"
        );
        assert!(item["at"].is_string() && item["id"].is_string());
    }

    // `/focus-indicators` mengembalikan baris yang sama persis.
    let reply = room.timeline("focus-indicators").await;
    assert_eq!(
        reply.body,
        json!({ "items": [items[1]], "next_cursor": null })
    );
    let reply = room.timeline("violations?kind=warning,force_submit").await;
    assert_eq!(reply.body["items"], json!([items[2], items[5]]));
}

#[tokio::test]
async fn saringan_divalidasi_dan_ujian_yang_tidak_ada_ditolak() {
    let room = room().await;
    let reply = room
        .timeline("violations?kind=&class_id=&student_id=")
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body, json!({ "items": [], "next_cursor": null }));

    let bad = "class_id=X-1&student_id=1&cursor=zz&limit=201";
    let rest = ["class_id", "student_id", "cursor", "limit"];
    for (route, fields) in [
        ("violations?kind=kick&", [&["kind"], &rest[..]].concat()),
        ("focus-indicators?", rest.to_vec()),
    ] {
        let reply = room.timeline(&format!("{route}{bad}")).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        let expected: Vec<_> = fields
            .iter()
            .map(|field| json!({ "field": field, "code": "invalid" }))
            .collect();
        assert_eq!(reply.body["details"]["fields"], json!(expected));
    }
    for unknown in [Uuid::now_v7().to_string(), "bukan-uuid".to_owned()] {
        for route in ["violations", "focus-indicators"] {
            let path = format!("/exams/{unknown}/{route}");
            let reply = room
                .staff(0, &room.users.operator, (Method::GET, &path), None, None)
                .await;
            assert_eq!(reply.status, StatusCode::NOT_FOUND);
            assert_eq!(reply.body["details"]["entity"], "exam");
        }
    }
}
