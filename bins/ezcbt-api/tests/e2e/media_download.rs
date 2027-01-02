//! F1-04.2: unduh media lewat URL bertanda tangan `GET /api/v1/media/{media_id}` (BE §14; Q-123)
//! dengan PostgreSQL, Dragonfly, dan Garage asli: berkas utuh dan range request, header respons,
//! semua kegagalan sebagai `404 not_found`, URL di respons upload media, dan `photo_url` siswa.
//! Isi berkas sintetis.

use application::ports::storage::MediaAssetStore as _;
use axum::body::Body;
use axum::http::header::{
    ACCEPT_RANGES, AUTHORIZATION, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, HOST, RANGE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use domain::identity::UserRole;
use domain::media::MediaAssetId;
use domain::tenant::TenantId;
use infrastructure::postgres::PgMediaAssets;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::authz::{Login, login, seed};
use crate::support::{
    A, CONSOLE_HOST, Env, HOST_A, HOST_B, media_url, put_media, setup_with_storage,
};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";

/// PNG sintetis sepanjang `len` byte dengan isi yang berbeda di setiap posisi.
fn content(len: usize) -> Vec<u8> {
    let mut data = PNG.to_vec();
    data.extend((PNG.len()..len).map(|i| (i * 31 % 251) as u8));
    data
}

async fn prepared(role: UserRole) -> (Env, Login) {
    let env = setup_with_storage().await;
    let users = seed(&env).await;
    let (_, id, username) = users.iter().find(|(r, _, _)| *r == role).expect("pengguna");
    let who = login(&env, id, username).await;
    (env, who)
}

pub(crate) async fn fetch(
    env: &Env,
    host: &str,
    url: &str,
    range: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut request = Request::builder().uri(url).header(HOST, host);
    if let Some(range) = range {
        request = request.header(RANGE, range);
    }
    env.send_raw(request.body(Body::empty()).expect("request"))
        .await
}

fn header(headers: &HeaderMap, name: impl axum::http::header::AsHeaderName) -> &str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

/// Header BE §14 yang wajib ada di setiap respons media; mengembalikan `max-age`.
fn assert_media_headers(headers: &HeaderMap) -> i64 {
    assert_eq!(header(headers, CONTENT_SECURITY_POLICY), "sandbox");
    assert_eq!(header(headers, X_CONTENT_TYPE_OPTIONS), "nosniff");
    assert_eq!(header(headers, ACCEPT_RANGES), "bytes");
    let cache = header(headers, CACHE_CONTROL);
    cache
        .strip_prefix("private, max-age=")
        .and_then(|age| age.parse().ok())
        .unwrap_or_else(|| panic!("Cache-Control: {cache}"))
}

fn later(minutes: i64) -> OffsetDateTime {
    OffsetDateTime::now_utc() + Duration::minutes(minutes)
}

#[tokio::test]
async fn berkas_utuh_dan_range_request() {
    let (env, _) = prepared(UserRole::Guru).await;
    let data = content(5000);
    let id = put_media(&env, "media", &data).await;
    let url = media_url(A, &id, later(10));

    let (status, headers, body) = fetch(&env, HOST_A, &url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, data);
    assert_eq!(header(&headers, CONTENT_TYPE), "image/png");
    assert_eq!(header(&headers, CONTENT_LENGTH), "5000");
    let max_age = assert_media_headers(&headers);
    assert!((590..=600).contains(&max_age), "max-age {max_age}");

    for (range, start, end) in [
        ("bytes=0-99", 0, 99),
        ("bytes=1000-2999", 1000, 2999),
        ("bytes=-10", 4990, 4999),
        ("bytes=4500-", 4500, 4999),
        ("bytes=4990-99999", 4990, 4999),
    ] {
        let (status, headers, body) = fetch(&env, HOST_A, &url, Some(range)).await;
        assert_eq!(status, StatusCode::PARTIAL_CONTENT, "{range}");
        assert_eq!(body, data[start..=end], "{range}");
        assert_eq!(
            header(&headers, CONTENT_RANGE),
            format!("bytes {start}-{end}/5000"),
            "{range}"
        );
        assert_eq!(
            header(&headers, CONTENT_LENGTH),
            (end - start + 1).to_string(),
            "{range}"
        );
        assert_media_headers(&headers);
    }

    let (status, headers, body) = fetch(&env, HOST_A, &url, Some("bytes=5000-")).await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(header(&headers, CONTENT_RANGE), "bytes */5000");
    assert!(body.is_empty());
    assert_media_headers(&headers);

    for range in ["bytes=0-1,10-20", "bytes=abc", "bytes=9-3"] {
        let (status, _, body) = fetch(&env, HOST_A, &url, Some(range)).await;
        assert_eq!(status, StatusCode::OK, "{range}");
        assert_eq!(body, data, "{range}");
    }
}

#[tokio::test]
async fn url_yang_tidak_sah_dijawab_not_found() {
    let (env, _) = prepared(UserRole::Guru).await;
    let id = put_media(&env, "media", PNG).await;
    let url = media_url(A, &id, later(10));
    let (base, query) = url.split_once('?').expect("query");
    let (exp, sig) = query.split_once('&').expect("exp&sig");
    let flipped = {
        let mut sig = sig.to_owned().into_bytes();
        let last = sig.len() - 2;
        sig[last] = if sig[last] == b'A' { b'B' } else { b'A' };
        String::from_utf8(sig).expect("utf-8")
    };
    let other_tenant = Uuid::now_v7().to_string();
    let unknown = Uuid::now_v7().to_string();
    let cases = [
        ("tanpa query", HOST_A, base.to_owned()),
        ("tanpa sig", HOST_A, format!("{base}?{exp}")),
        ("tanpa exp", HOST_A, format!("{base}?{sig}")),
        ("sig diubah", HOST_A, format!("{base}?{exp}&{flipped}")),
        ("exp diubah", HOST_A, format!("{base}?exp=9999999999&{sig}")),
        ("kedaluwarsa", HOST_A, media_url(A, &id, later(-1))),
        (
            "ditandatangani untuk tenant lain",
            HOST_A,
            media_url(&other_tenant, &id, later(10)),
        ),
        ("dipakai di host tenant B", HOST_B, url.clone()),
        ("host konsol platform", CONSOLE_HOST, url.clone()),
        (
            "media tidak dikenal",
            HOST_A,
            media_url(A, &unknown, later(10)),
        ),
        (
            "ID bukan UUID",
            HOST_A,
            format!("/api/v1/media/bukan-uuid?{query}"),
        ),
    ];
    for (name, host, url) in cases {
        let (status, _, body) = fetch(&env, host, &url, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
        let body: Value = serde_json::from_slice(&body).expect("envelope");
        assert_eq!(body["code"], "not_found", "{name}");
    }

    // Repository: media hanya ditemukan di tenant pemiliknya dan selama belum dihapus.
    let store = PgMediaAssets::new(env.app_pool().await);
    let media = MediaAssetId::from_uuid(Uuid::parse_str(&id).expect("uuid"));
    let tenant_a = TenantId::from_uuid(Uuid::parse_str(A).expect("uuid"));
    let stored = store
        .find(tenant_a, media)
        .await
        .expect("find")
        .expect("ada");
    assert_eq!(stored.storage_key, format!("tenants/{A}/media/{id}.png"));
    assert_eq!(stored.size_bytes, PNG.len() as u64);
    let tenant_other = TenantId::from_uuid(Uuid::now_v7());
    assert_eq!(store.find(tenant_other, media).await.expect("find"), None);

    // URL yang sah berhenti berlaku begitu media dihapus.
    assert_eq!(fetch(&env, HOST_A, &url, None).await.0, StatusCode::OK);
    sqlx::query("UPDATE media_assets SET deleted_at = now() WHERE id = $1::uuid")
        .bind(&id)
        .execute(&mut env.superuser().await)
        .await
        .expect("hapus");
    assert_eq!(
        fetch(&env, HOST_A, &url, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(store.find(tenant_a, media).await.expect("find"), None);
}

#[tokio::test]
async fn upload_media_mengembalikan_url_60_menit() {
    let (env, guru) = prepared(UserRole::Guru).await;
    let data = content(2000);
    let mut body = b"--batas-unduh\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
    body.extend_from_slice(&data);
    body.extend_from_slice(b"\r\n--batas-unduh--\r\n");
    let before = OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .expect("detik");
    let reply = env
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/admin/media")
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {}", guru.access))
                .header(CONTENT_TYPE, "multipart/form-data; boundary=batas-unduh")
                .body(Body::from(body))
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let id = reply.body["id"].as_str().expect("id");
    let url = reply.body["url"].as_str().expect("url");
    assert!(
        url.starts_with(&format!("/api/v1/media/{id}?exp=")),
        "{url}"
    );
    let expires = OffsetDateTime::parse(
        reply.body["url_expires_at"]
            .as_str()
            .expect("url_expires_at"),
        &time::format_description::well_known::Rfc3339,
    )
    .expect("waktu");
    assert!(
        expires >= before + Duration::minutes(60) && expires <= later(60),
        "{expires}"
    );

    // Dipakai seperti `<img src>`: tanpa Authorization.
    let (status, headers, downloaded) = fetch(&env, HOST_A, url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(downloaded, data);
    let max_age = assert_media_headers(&headers);
    assert!((3590..=3600).contains(&max_age), "max-age {max_age}");
}

#[tokio::test]
async fn daftar_siswa_memuat_photo_url() {
    let (env, admin) = prepared(UserRole::AdminSekolah).await;
    let kelas: String = sqlx::query_scalar(
        "INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ($1::uuid, uuidv7(), 'X-UNDUH', 10) RETURNING id::text",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("kelas");
    let mut ids = Vec::new();
    for username in ["berfoto", "tanpafoto"] {
        let reply = env
            .send(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/admin/students")
                    .header(HOST, HOST_A)
                    .header(AUTHORIZATION, format!("Bearer {}", admin.access))
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({ "username": username, "name": username, "class_id": kelas })
                            .to_string(),
                    ))
                    .expect("request"),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        assert_eq!(reply.body["photo_url"], Value::Null);
        ids.push(reply.body["id"].as_str().expect("id").to_owned());
    }
    let photo = content(1500);
    let photo_id = put_media(&env, "photos", &photo).await;
    sqlx::query("UPDATE students SET photo_asset_id = $1::uuid WHERE id = $2::uuid")
        .bind(&photo_id)
        .bind(&ids[0])
        .execute(&mut env.superuser().await)
        .await
        .expect("pasang foto");

    let reply = env
        .send(
            Request::builder()
                .uri("/api/v1/admin/students?limit=100")
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {}", admin.access))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let items = reply.body["items"].as_array().expect("items");
    let item = |id: &str| {
        items
            .iter()
            .find(|item| item["id"] == id)
            .unwrap_or_else(|| panic!("siswa {id}"))
    };
    assert_eq!(item(&ids[1])["photo_url"], Value::Null);
    let url = item(&ids[0])["photo_url"].as_str().expect("photo_url");
    assert!(
        url.starts_with(&format!("/api/v1/media/{photo_id}?exp=")),
        "{url}"
    );

    let (status, headers, body) = fetch(&env, HOST_A, url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, photo);
    let max_age = assert_media_headers(&headers);
    assert!((3590..=3600).contains(&max_age), "max-age {max_age}");
}
