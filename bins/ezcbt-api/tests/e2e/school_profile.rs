//! F3-08.1: profil sekolah (PRD SET-01, AUD-02; BE §14; Q-184 opsi a) dengan PostgreSQL, Dragonfly,
//! dan Garage asli: isian teks, nama terdaftar, logo dan tanda tangan, penggantian dan penghapusan
//! gambar, berkas yang ditolak, audit, dan sekolah lain. Akses per peran diuji suite `tests/authz`.
//! Isi berkas sintetis.

use api::school_profile::IMAGE_BODY_LIMIT_BYTES;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use domain::school_profile::MAX_PROFILE_IMAGE_BYTES;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use time::{Duration, OffsetDateTime};

use crate::authz::{Login, login, seed};
use crate::media::{bucket, file_code, multipart_file};
use crate::media_download::fetch;
use crate::question_packages::call;
use crate::student_exams::assert_code;
use crate::support::{A, Env, HOST_A, HOST_B, Reply, media_url, setup_with_storage};

const PATH: &str = "/api/v1/admin/settings/school-profile";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
const JPG: &[u8] = b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0";
const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 \x18\0\0\0\x30\x01\0\x9d";

const B: &str = "0193a000-0000-7000-8000-00000000b001";

struct School {
    env: Env,
    admin: Login,
    operator: Login,
}

async fn school() -> School {
    let env = setup_with_storage().await;
    let users = seed(&env).await;
    let as_role = async |wanted: UserRole| {
        let (_, id, username) = users
            .iter()
            .find(|(role, _, _)| *role == wanted)
            .expect("pengguna");
        login(&env, id, username).await
    };
    let admin = as_role(UserRole::AdminSekolah).await;
    let operator = as_role(UserRole::Operator).await;
    School {
        env,
        admin,
        operator,
    }
}

fn upload_request(who: &Login, image: &str, body: Vec<u8>, content_type: &str) -> Request<Body> {
    Request::builder()
        .method(Method::PUT)
        .uri(format!("{PATH}/{image}"))
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access))
        .header(CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .expect("request")
}

impl School {
    async fn read(&self) -> Value {
        let reply = call(&self.env, Method::GET, PATH, &self.admin, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn save(&self, body: Value) -> Reply {
        call(&self.env, Method::PUT, PATH, &self.admin, Some(body)).await
    }

    async fn upload(&self, image: &str, data: &[u8]) -> Reply {
        let (content_type, body) = multipart_file(data);
        self.env
            .send(upload_request(&self.admin, image, body, &content_type))
            .await
    }

    async fn install(&self, image: &str, data: &[u8]) -> Value {
        let reply = self.upload(image, data).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn remove(&self, image: &str) {
        let path = format!("{PATH}/{image}");
        let reply = call(&self.env, Method::DELETE, &path, &self.admin, None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    }

    async fn rows(&self, sql: &str) -> Vec<String> {
        sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
            .fetch_all(&mut self.env.superuser().await)
            .await
            .expect("baris")
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(&mut self.env.superuser().await)
            .await
            .expect("sql");
    }

    /// `details` semua audit profil, berurutan; pelaku dan tenantnya ikut diperiksa.
    async fn audits(&self) -> Vec<Value> {
        self.rows(
            "SELECT jsonb_build_object('tenant', tenant_id, 'actor', actor_id, 'action', action,
                                       'details', details)::text
               FROM audit_logs WHERE resource_type = 'school_profile' ORDER BY created_at",
        )
        .await
        .iter()
        .map(|text| {
            let audit: Value = serde_json::from_str(text).expect("json");
            assert_eq!(audit["tenant"], A);
            assert_eq!(audit["actor"], json!(self.admin.user));
            assert_eq!(audit["action"], "settings:update");
            audit["details"].clone()
        })
        .collect()
    }

    /// Nama sekolah A yang terdaftar di platform.
    async fn registered_name(&self) -> String {
        self.rows(&format!("SELECT name FROM tenants WHERE id = '{A}'"))
            .await
            .remove(0)
    }

    async fn status(&self, host: &str, url: &str) -> StatusCode {
        fetch(&self.env, host, url, None).await.0
    }
}

fn text(name: &str) -> Value {
    json!({
        "name": name,
        "address": "Jalan Contoh 1",
        "city": "Kota Contoh",
        "phone": "021-0000000",
        "principal_name": "Kepala Contoh, M.Pd.",
        "principal_nip": "00000000 000000 0 000",
    })
}

fn url<'a>(profile: &'a Value, field: &str) -> &'a str {
    profile[field].as_str().expect("url")
}

/// ID media di URL bertanda tangan.
fn media_id(url: &str) -> &str {
    url.trim_start_matches("/api/v1/media/")
        .split('?')
        .next()
        .expect("id")
}

#[tokio::test]
async fn teks_tersimpan_diaudit_dan_nama_mengikuti_platform_sampai_diganti() {
    let school = school().await;
    let registered = school.registered_name().await;
    let empty = json!({
        "name": registered, "address": "", "city": "", "phone": "", "principal_name": "",
        "principal_nip": "", "logo_url": null, "signature_url": null,
    });
    assert_eq!(school.read().await, empty);

    // Menyimpan isian yang sama tidak membuat baris atau audit.
    let mut same = empty.clone();
    same.as_object_mut().expect("objek").remove("logo_url");
    assert_eq!(school.save(same).await.status, StatusCode::OK);
    assert!(school.audits().await.is_empty());
    assert!(
        school
            .rows("SELECT tenant_id::text FROM school_profiles")
            .await
            .is_empty()
    );

    // Nama terdaftar yang dikirim ulang tetap mengikuti platform.
    let reply = school.save(text(&format!("  {registered} "))).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["name"], registered);
    assert_eq!(reply.body["principal_name"], "Kepala Contoh, M.Pd.");
    school
        .exec(&format!(
            "UPDATE tenants SET name = 'Nama Baru Platform' WHERE id = '{A}'"
        ))
        .await;
    assert_eq!(school.read().await["name"], "Nama Baru Platform");

    // Nama yang disimpan sekolah tidak lagi ikut, dan nama di platform tidak berubah.
    let reply = school.save(text("SMA Contoh Kop")).await;
    assert_eq!(reply.body["name"], "SMA Contoh Kop");
    assert_eq!(school.registered_name().await, "Nama Baru Platform");
    assert_eq!(school.read().await, reply.body);

    let audits = school.audits().await;
    assert_eq!(audits.len(), 2);
    assert_eq!(
        audits[0]["city"],
        json!({ "from": "", "to": "Kota Contoh" })
    );
    assert!(audits[0].get("name").is_none(), "{}", audits[0]);
    assert_eq!(
        audits[1],
        json!({ "name": { "from": "Nama Baru Platform", "to": "SMA Contoh Kop" } })
    );
    // Hanya baris sekolah ini.
    assert_eq!(
        school
            .rows("SELECT tenant_id::text FROM school_profiles")
            .await,
        [A]
    );
}

#[tokio::test]
async fn isian_yang_salah_ditolak_tanpa_perubahan() {
    let school = school().await;
    let mut wrong = text(" ");
    wrong["address"] = json!("a".repeat(301));
    wrong["city"] = json!("Kota\u{0}");
    let reply = school.save(wrong).await;
    assert_code(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        reply.body["details"]["fields"],
        json!([
            { "field": "name", "code": "required" },
            { "field": "address", "code": "invalid" },
            { "field": "city", "code": "invalid" },
        ])
    );
    // Isian yang tidak dikirim tidak dianggap kosong.
    let reply = school.save(json!({ "name": "SMA Contoh" })).await;
    assert_code(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(school.read().await["name"], school.registered_name().await);
    assert!(school.audits().await.is_empty());
}

#[tokio::test]
async fn gambar_dipasang_diganti_dan_dihapus() {
    let school = school().await;
    let first = school.install("logo", PNG).await;
    let logo = url(&first, "logo_url").to_owned();
    assert_eq!(first["signature_url"], Value::Null);
    let signature = url(&school.install("signature", JPG).await, "signature_url").to_owned();
    assert_eq!(
        fetch(&school.env, HOST_A, &logo, None).await.2,
        PNG,
        "isi logo"
    );
    assert_eq!(fetch(&school.env, HOST_A, &signature, None).await.2, JPG);

    // Keduanya di prefix sekolah; tanda tangan di kategorinya sendiri.
    let (mut keys, pending) = bucket(&school.env).await;
    keys.sort();
    assert_eq!(pending, 0);
    assert_eq!(
        keys,
        [
            format!("tenants/{A}/media/{}.png", media_id(&logo)),
            format!("tenants/{A}/signatures/{}.jpg", media_id(&signature)),
        ]
    );

    // Sekolah lain: URL milik A, dan URL yang ditandatangani untuk B, sama-sama tidak ditemukan.
    let later = OffsetDateTime::now_utc() + Duration::minutes(5);
    for url in [&logo, &signature] {
        assert_eq!(school.status(HOST_B, url).await, StatusCode::NOT_FOUND);
        let forged = media_url(B, media_id(url), later);
        assert_eq!(school.status(HOST_B, &forged).await, StatusCode::NOT_FOUND);
    }

    // Logo lama tidak terbaca lagi setelah diganti; tanda tangan dan teks tidak ikut berubah.
    let second = school.install("logo", WEBP).await;
    let new_logo = url(&second, "logo_url").to_owned();
    assert_eq!(school.status(HOST_A, &logo).await, StatusCode::NOT_FOUND);
    assert_eq!(school.status(HOST_A, &new_logo).await, StatusCode::OK);
    assert_eq!(
        media_id(url(&second, "signature_url")),
        media_id(&signature)
    );
    assert_eq!(school.save(text("SMA Contoh")).await.status, StatusCode::OK);
    assert_eq!(
        media_id(url(&school.read().await, "logo_url")),
        media_id(&new_logo)
    );

    // Menghapus dua kali aman dan hanya sekali tercatat.
    school.remove("signature").await;
    school.remove("signature").await;
    let profile = school.read().await;
    assert_eq!(profile["signature_url"], Value::Null);
    assert_eq!(profile["city"], "Kota Contoh");
    assert_eq!(
        school.status(HOST_A, &signature).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(school.status(HOST_A, &new_logo).await, StatusCode::OK);

    let mut audits = school.audits().await;
    audits.retain(|details| details.get("city").is_none());
    assert_eq!(
        audits,
        [
            json!({ "logo": "changed" }),
            json!({ "signature": "changed" }),
            json!({ "logo": "changed" }),
            json!({ "signature": "removed" }),
        ]
    );
}

#[tokio::test]
async fn berkas_yang_tidak_diterima_tidak_meninggalkan_apa_pun() {
    let school = school().await;
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><rect/></svg>"#;
    for (data, code) in [
        (&svg[..], "type_not_allowed"),
        (
            b"<!DOCTYPE html><script>alert(1)</script>",
            "type_not_allowed",
        ),
        (b"GIF89a\x01\0\x01\0\0\0\0", "type_not_allowed"),
        (b"ID3\x04\0\0\0\0\0\0\xFF\xFB\x90\x64", "type_not_allowed"),
        (b"%PDF-1.7\n", "type_not_allowed"),
        (b"", "required"),
    ] {
        for image in ["logo", "signature"] {
            assert_eq!(file_code(&school.upload(image, data).await), code);
        }
    }
    let max = usize::try_from(MAX_PROFILE_IMAGE_BYTES).expect("usize");
    let sized = |len: usize| {
        let mut data = PNG.to_vec();
        data.resize(len, 0);
        data
    };
    let reply = school.upload("signature", &sized(max + 1)).await;
    assert_eq!(file_code(&reply), "too_large");
    let declared = |who: &Login| {
        let (content_type, body) = multipart_file(PNG);
        let mut request = upload_request(who, "logo", body, &content_type);
        request
            .headers_mut()
            .insert(CONTENT_LENGTH, (IMAGE_BODY_LIMIT_BYTES + 1).into());
        school.env.send(request)
    };
    assert_eq!(file_code(&declared(&school.admin).await), "too_large");
    // Izin diperiksa sebelum berkasnya.
    assert_code(
        &declared(&school.operator).await,
        StatusCode::FORBIDDEN,
        "forbidden",
    );
    let json = upload_request(&school.admin, "logo", b"{}".to_vec(), "application/json");
    assert_eq!(file_code(&school.env.send(json).await), "required");

    // Pencatatan yang gagal menghapus objeknya lagi.
    school
        .exec(
            "CREATE FUNCTION uji_tolak_profil() RETURNS trigger LANGUAGE plpgsql AS
               $$ BEGIN RAISE EXCEPTION 'uji: profil ditolak'; END $$;
             CREATE TRIGGER uji_tolak_profil BEFORE INSERT ON school_profiles
               FOR EACH ROW EXECUTE FUNCTION uji_tolak_profil();",
        )
        .await;
    assert_eq!(
        school.upload("logo", PNG).await.status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(bucket(&school.env).await, (Vec::new(), 0));
    assert!(
        school
            .rows("SELECT id::text FROM media_assets")
            .await
            .is_empty()
    );
    assert!(school.audits().await.is_empty());

    school
        .exec("DROP TRIGGER uji_tolak_profil ON school_profiles")
        .await;
    school.install("logo", &sized(max)).await;
}

/// Sekolah yang ditangguhkan membaca profilnya, tetapi tidak mengubahnya.
#[tokio::test]
async fn sekolah_yang_ditangguhkan_hanya_dapat_membaca() {
    use fred::interfaces::KeysInterface as _;

    let school = school().await;
    school.exec("UPDATE tenants SET status = 'suspended'").await;
    let key = format!("host:{HOST_A}");
    let _: i64 = school.env.redis.del(key).await.expect("cache host");
    for reply in [
        school.save(text("SMA Contoh")).await,
        school.upload("logo", PNG).await,
    ] {
        assert_code(&reply, StatusCode::FORBIDDEN, "tenant_suspended");
    }
    assert_eq!(school.read().await["city"], "");
    assert_eq!(bucket(&school.env).await, (Vec::new(), 0));
}
