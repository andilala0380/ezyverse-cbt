//! `GET /admin/exams/{id}/violations`, `/focus-indicators` (PRD AUD-01, 9; Q-175 opsi a), dan ekspor
//! Excel-nya (Q-176 opsi a) dari kejadian yang ditulis rutenya masing-masing. Urutan lintas halaman,
//! saringan, dan isolasinya diuji rinci di `crates/infrastructure/tests/violation_report.rs`; matriks peran di `tests/authz`.

use std::io::Cursor;

use application::ports::rbac::RbacStore as _;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_TYPE, HOST};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use calamine::{Data, Reader as _, Xlsx};
use domain::audit::Actor;
use domain::authz::catalog::SYSTEM_ROLES;
use infrastructure::postgres::PgRbacStore;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::PASSWORD;
use crate::device_requests::{Room, manual, room};
use crate::question_packages::{B, call, tenant};
use crate::student_exams::STUDENT_EXAMS;
use crate::support::{A, Env, HOST_A, HOST_B, Reply};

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

    /// Status, header, dan byte jawaban ekspor.
    async fn exported(
        &self,
        host: &str,
        access: &str,
        exam: &str,
        filter: &Value,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/admin/exams/{exam}/violations/export"))
            .header(HOST, host)
            .header(AUTHORIZATION, format!("Bearer {access}"))
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(filter.to_string()))
            .expect("request");
        self.env().send_raw(request).await
    }

    async fn export_audits(&self) -> Vec<Value> {
        self.rows(
            "SELECT jsonb_build_object('actor', actor_id, 'type', resource_type,
                                       'id', resource_id, 'details', details)::text
               FROM audit_logs WHERE action = 'exports:create' ORDER BY created_at",
        )
        .await
        .iter()
        .map(|text| serde_json::from_str(text).expect("json"))
        .collect()
    }

    async fn timeline(&self, route: &str) -> Reply {
        let path = format!("/exams/{}/{route}", self.exam);
        self.staff(1, &self.users.operator, (Method::GET, &path), None, None)
            .await
    }
}

/// Satu kejadian dari tiap jenis, terlama lebih dulu.
async fn eventful() -> Room {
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
    room
}

#[tokio::test]
async fn kejadian_dari_semua_rute_tampil_dalam_satu_linimasa() {
    let room = eventful().await;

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

/// Baris data lembar pertama, beserta judul dan kepala kolomnya.
fn sheet(bytes: Vec<u8>) -> Vec<Vec<Data>> {
    let mut book = Xlsx::new(Cursor::new(bytes)).expect("xlsx");
    let names = book.sheet_names();
    assert_eq!(names, ["Laporan Pelanggaran"]);
    let range = book.worksheet_range(&names[0]).expect("lembar");
    range.rows().map(<[Data]>::to_vec).collect()
}

/// Hari kalender Excel dari waktu RFC 3339 UTC, dibulatkan ke detik di WIB.
fn excel_day(at: &str) -> f64 {
    let at = time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
        .expect("waktu");
    let seconds = at.unix_timestamp() + 7 * 3600;
    // 25.569 hari antara epoch Excel dan epoch Unix.
    25_569.0
        + f64::from(i32::try_from(seconds / 60).expect("menit")) / 1_440.0
        + f64::from(i32::try_from(seconds % 60).expect("detik")) / 86_400.0
}

#[tokio::test]
async fn isi_excel_sama_dengan_daftar_untuk_setiap_saringan() {
    let room = eventful().await;
    let all = room.timeline("violations").await;
    let student = all.body["items"][0]["student"]["id"]
        .as_str()
        .expect("siswa")
        .to_owned();
    let class = room.rows("SELECT id::text FROM classes").await.remove(0);
    let other = Uuid::now_v7().to_string();
    let operator = &room.users.operator;

    let filters = [
        (json!({}), String::new(), 6),
        (
            json!({ "kind": "warning,force_submit" }),
            "?kind=warning,force_submit".to_owned(),
            2,
        ),
        (
            json!({ "class_id": class, "student_id": student }),
            format!("?class_id={class}&student_id={student}"),
            6,
        ),
        (
            json!({ "kind": "", "class_id": other }),
            format!("?class_id={other}"),
            0,
        ),
    ];
    for (filter, query, count) in &filters {
        let listed = room.timeline(&format!("violations{query}")).await;
        let listed = listed.body["items"].as_array().expect("items").clone();
        assert_eq!(listed.len(), *count, "{filter}");
        let (status, headers, bytes) = room
            .exported(HOST_A, &operator.access, &room.exam, filter)
            .await;
        assert_eq!(status, StatusCode::OK, "{filter}");
        assert_eq!(
            headers[CONTENT_TYPE],
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        );
        assert_eq!(
            headers[CONTENT_DISPOSITION],
            "attachment; filename=\"Laporan_Pelanggaran_PSAT_perangkat.xlsx\""
        );
        let rows = sheet(bytes);
        assert_eq!(
            rows[0][0],
            Data::String("LAPORAN PELANGGARAN UJIAN - PSAT PERANGKAT".to_owned())
        );
        let head: Vec<String> = rows[3].iter().map(ToString::to_string).collect();
        assert_eq!(
            head,
            [
                "No",
                "Waktu",
                "Nama Peserta",
                "NISN",
                "Kelas",
                "Jenis",
                "Keterangan",
                "Oleh",
                "Status"
            ]
        );
        assert_eq!(rows.len() - 4, listed.len(), "{filter}");
        for (row, item) in rows[4..].iter().zip(&listed) {
            let Data::DateTime(at) = &row[1] else {
                panic!("bukan tanggal: {:?}", row[1]);
            };
            let expected = excel_day(item["at"].as_str().expect("at"));
            assert!((at.as_f64() - expected).abs() < 1e-6, "{item}");
            let name = item["student"]["name"]
                .as_str()
                .unwrap_or("Semua peserta sesi");
            let class = item["student"]["class_name"].as_str().unwrap_or_default();
            let kind = match item["kind"].as_str().expect("kind") {
                "violation" => "Pelanggaran",
                "focus_indicator" => "Indikasi Fokus",
                "warning" => "Teguran Pengawas",
                "force_submit" => "Paksa Kumpul",
                "time_extension" => "Tambah Waktu",
                _ => "Perangkat",
            };
            let by = item["actor"]["name"].as_str().unwrap_or_default();
            let found = [2, 4, 5, 7].map(|column| row[column].to_string());
            assert_eq!(found, [name, class, kind, by], "{item}");
        }
    }

    // Tiap ekspor tercatat dengan pelaku, ujian, saringan, dan jumlah barisnya.
    let audits = room.export_audits().await;
    assert_eq!(audits.len(), filters.len());
    let every = [
        "violation",
        "focus_indicator",
        "warning",
        "force_submit",
        "time_extension",
        "device_request",
    ];
    for (audit, details) in audits.iter().zip([
        json!({ "report": "violations", "kinds": every, "rows": 6 }),
        json!({ "report": "violations", "kinds": ["warning", "force_submit"], "rows": 2 }),
        json!({ "report": "violations", "kinds": every, "class_id": class,
                "student_id": student, "rows": 6 }),
        json!({ "report": "violations", "kinds": every, "class_id": other, "rows": 0 }),
    ]) {
        assert_eq!(
            *audit,
            json!({ "actor": operator.user, "type": "exam", "id": room.exam, "details": details })
        );
    }
}

/// Token `username` di `host`.
async fn token(env: &Env, host: &str, username: &str) -> String {
    let body = json!({ "username": username, "password": PASSWORD, "device_id": "komputer-uji" });
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/login")
        .header(HOST, host)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .expect("request");
    let reply = env.send(request).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned()
}

/// Pengguna tenant A dengan peran kustom yang izinnya hanya `exports:create`.
async fn exporter(env: &Env) -> String {
    let user = env
        .add_user_as(A, "pengekspor", PASSWORD, "guru", "active")
        .await;
    let role = Uuid::now_v7();
    let sql = format!(
        "INSERT INTO roles (tenant_id, id, key, name) VALUES
             ('{A}', '{role}', 'pengekspor', 'Pengekspor');
         INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth) VALUES
             ('{A}', '{role}', '{role}', 0);
         INSERT INTO role_permissions (tenant_id, role_id, permission_key) VALUES
             ('{A}', '{role}', 'exports:create');
         INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, valid_from) VALUES
             ('{A}', gen_random_uuid(), '{user}', '{role}', 'tenant', now());"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut env.superuser().await)
        .await
        .expect("peran pengekspor");
    token(env, HOST_A, "pengekspor").await
}

#[tokio::test]
async fn ekspor_yang_ditolak_tidak_mengirim_berkas_dan_tidak_tercatat() {
    let room = room().await;
    let env = room.env();
    env.add_user_as(B, "operator-b", PASSWORD, "operator", "active")
        .await;
    PgRbacStore::new(env.app_pool().await)
        .seed_system_roles(tenant(B), SYSTEM_ROLES, Actor::System)
        .await
        .expect("peran sistem");
    let foreign = token(env, HOST_B, "operator-b").await;
    let exporter = exporter(env).await;
    let operator = &room.users.operator.access;
    let unknown = Uuid::now_v7().to_string();
    let empty = json!({});
    for (label, host, access, exam, filter, expected) in [
        // Ekspor tidak menjadi jalan membaca laporan tanpa `violations:view`.
        (
            "tanpa violations:view",
            HOST_A,
            exporter.as_str(),
            room.exam.as_str(),
            &empty,
            StatusCode::FORBIDDEN,
        ),
        (
            "sekolah lain",
            HOST_B,
            foreign.as_str(),
            room.exam.as_str(),
            &empty,
            StatusCode::NOT_FOUND,
        ),
        (
            "tidak ada",
            HOST_A,
            operator.as_str(),
            unknown.as_str(),
            &empty,
            StatusCode::NOT_FOUND,
        ),
        (
            "saringan rusak",
            HOST_A,
            operator.as_str(),
            room.exam.as_str(),
            &json!({ "kind": "kick", "class_id": "X-1", "student_id": "1" }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, _, body) = room.exported(host, access, exam, filter).await;
        let body: Value = serde_json::from_slice(&body).expect("amplop galat");
        assert_eq!(status, expected, "{label}: {body}");
    }
    assert_eq!(room.export_audits().await, Vec::<Value>::new());
}
