//! F2-06.2, F2-09.4: sakelar *Kumpulkan otomatis saat waktu habis* (PRD PRC-11, SET-02, AUD-02; Q-172 opsi
//! a): pratinjau jumlah peserta, audit nilai lama dan baru, versi pengaturan di cache host, tenant
//! yang ditangguhkan, dan isolasi tenant; `proctor_scope` (ADR-0037). Kesamaan pratinjau dengan putaran job diuji di
//! `crates/worker/tests/auto_submit.rs`; matriks peran di `tests/authz`.

use axum::http::{Method, StatusCode};
use fred::interfaces::KeysInterface as _;
use serde_json::{Value, json};

use crate::device_requests::{Room, room};
use crate::question_packages::call;
use crate::student_exams::assert_code;
use crate::support::{A, HOST_A, Reply};

const SETTINGS: &str = "/api/v1/admin/settings";
const PREVIEW: &str = "/api/v1/admin/settings/auto-submit-preview";

impl Room {
    async fn as_admin(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
        call(self.env(), method, path, &self.users.admin, body).await
    }

    async fn read(&self, path: &str) -> Value {
        let reply = self.as_admin(Method::GET, path, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn save(&self, body: Value) -> Value {
        let reply = self.as_admin(Method::PUT, SETTINGS, Some(body)).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    /// `tenant|menyala|versi`, urut tenant.
    async fn stored(&self) -> Vec<String> {
        self.rows(
            "SELECT concat_ws('|', right(tenant_id::text, 4), auto_submit_expired, version)
               FROM tenant_settings ORDER BY tenant_id",
        )
        .await
    }

    async fn setting_audits(&self) -> Vec<Value> {
        self.rows(
            "SELECT jsonb_build_object('tenant', tenant_id, 'actor', actor_id,
                                       'type', resource_type, 'details', details)::text
               FROM audit_logs WHERE action = 'settings:security' ORDER BY created_at",
        )
        .await
        .iter()
        .map(|text| serde_json::from_str(text).expect("json"))
        .collect()
    }

    /// Versi pengaturan yang dipegang cache host; `None` bila tidak ada di cache.
    async fn cached(&self) -> Option<String> {
        let key = format!("host:{HOST_A}");
        self.env().redis.get(key).await.expect("cache host")
    }
}

fn settings(auto_submit: bool, scope: &str) -> Value {
    json!({ "auto_submit_expired": auto_submit, "proctor_scope": scope })
}

/// Hanya perubahan `proctor_scope` yang menentukan izin, sehingga hanya itu yang menaikkan epoch.
#[tokio::test]
async fn cakupan_pengawas_tersimpan_diaudit_dan_menaikkan_epoch() {
    let room = room().await;
    let epochs = async || {
        room.rows("SELECT concat_ws('|', right(id::text, 4), authz_epoch) FROM tenants ORDER BY id")
            .await
    };
    let before = epochs().await;
    for wrong in [json!("semua"), json!(""), json!(true)] {
        let body = json!({ "proctor_scope": wrong, "auto_submit_expired": true });
        let reply = room.as_admin(Method::PUT, SETTINGS, Some(body)).await;
        assert_code(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
    }
    room.save(json!({ "auto_submit_expired": true })).await;
    room.save(json!({ "proctor_scope": "all_exams" })).await;
    assert_eq!(epochs().await, before);

    let assigned = json!({ "proctor_scope": "assigned_only" });
    assert_eq!(
        room.save(assigned.clone()).await,
        settings(true, "assigned_only")
    );
    let after = epochs().await;
    assert_ne!(after[0], before[0]);
    assert_eq!(after[1..], before[1..], "tenant lain tidak berubah");
    room.save(assigned).await;
    assert_eq!(epochs().await, after);

    let audits = room.setting_audits().await;
    assert_eq!(audits.len(), 2);
    assert_eq!(
        audits[1]["details"],
        json!({ "proctor_scope": { "from": "all_exams", "to": "assigned_only" } })
    );
    assert_eq!(audits[1]["actor"], json!(room.users.admin.user));
}

#[tokio::test]
async fn pratinjau_lalu_nyala_dan_mati_tercatat_di_audit() {
    let room = room().await;
    let before = room.stored().await;
    let off = settings(false, "all_exams");
    let on = settings(true, "all_exams");
    assert_eq!(room.read(SETTINGS).await, off);

    // Masih punya waktu: tidak ada yang akan dikumpulkan.
    room.start().await;
    assert_eq!(room.read(PREVIEW).await, json!({ "total": 0, "exams": [] }));
    room.exec(
        "UPDATE exam_session_windows SET starts_at = now() - interval '9 hours';
         UPDATE exam_participants SET started_at = now() - interval '8 hours';",
    )
    .await;
    let expired = json!({
        "total": 1,
        "exams": [{ "exam_id": room.exam, "title": "PSAT perangkat", "count": 1 }],
    });
    assert_eq!(room.read(PREVIEW).await, expired);
    assert_eq!(
        room.stored().await,
        before,
        "pratinjau tidak mengubah apa pun"
    );

    // Bentuk body yang salah dan body kosong tidak mengubah apa pun.
    let wrong = json!({ "auto_submit_expired": "ya" });
    let reply = room.as_admin(Method::PUT, SETTINGS, Some(wrong)).await;
    assert_code(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(room.save(json!({})).await, off);
    assert_eq!(room.save(off.clone()).await, off);
    assert_eq!(room.stored().await, before);
    assert!(room.setting_audits().await.is_empty());

    let old = room.cached().await.expect("host ada di cache");
    assert_eq!(room.save(on.clone()).await, on);
    assert_eq!(room.cached().await, None, "cache host dihapus");
    assert_eq!(room.read(SETTINGS).await, on);
    assert_ne!(room.cached().await.expect("cache baru"), old);

    // Tenant lain tidak berubah.
    let after = room.stored().await;
    assert_eq!(before[0], "a001|f|0");
    assert_eq!(after[0], "a001|t|1");
    assert_eq!(after[1..], before[1..]);

    // Pratinjau sama setelah menyala; mematikan juga tercatat.
    assert_eq!(room.read(PREVIEW).await, expired);
    assert_eq!(room.save(off.clone()).await, off);
    let entry = |from: bool, to: bool| {
        json!({
            "tenant": A,
            "actor": room.users.admin.user,
            "type": "tenant_settings",
            "details": { "auto_submit_expired": { "from": from, "to": to } },
        })
    };
    assert_eq!(
        room.setting_audits().await,
        [entry(false, true), entry(true, false)]
    );
}

#[tokio::test]
async fn sekolah_yang_ditangguhkan_hanya_dapat_membaca() {
    let room = room().await;
    room.exec("UPDATE tenants SET status = 'suspended'").await;
    let key = format!("host:{HOST_A}");
    let _: i64 = room.env().redis.del(key).await.expect("cache host");
    let before = room.stored().await;
    let on = json!({ "auto_submit_expired": true });
    let reply = room.as_admin(Method::PUT, SETTINGS, Some(on)).await;
    assert_code(&reply, StatusCode::FORBIDDEN, "tenant_suspended");
    let reply = room.as_admin(Method::GET, PREVIEW, None).await;
    assert_code(&reply, StatusCode::FORBIDDEN, "tenant_suspended");
    assert_eq!(room.stored().await, before);
    assert!(room.setting_audits().await.is_empty());
    assert_eq!(room.read(SETTINGS).await, settings(false, "all_exams"));
}
