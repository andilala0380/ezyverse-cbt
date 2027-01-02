//! F1-04.1: upload media `POST /api/v1/admin/media` (PRD QB-06; BE §14; Q-116, Q-117) dengan
//! PostgreSQL, Dragonfly, dan Garage asli: jenis dari magic bytes (nama dan `Content-Type` klien
//! diabaikan), kunci objek berprefix tenant, batas 100 MB, dan objek yang dihapus lagi bila baris
//! `media_assets` gagal dibuat. Akses per peran diuji suite `tests/authz`. Isi berkas sintetis.

use api::media::BODY_LIMIT_BYTES;
use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region};
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use domain::media::MAX_MEDIA_BYTES;
use serde_json::Value;
use sqlx::Row as _;
use uuid::Uuid;

use crate::authz::{Login, login, seed};
use crate::support::{A, Env, HOST_A, Reply, S3_BUCKET, setup_with_storage};

const PATH: &str = "/api/v1/admin/media";
const BOUNDARY: &str = "batas-uji-ezcbt";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
const MP3: &[u8] = b"ID3\x04\0\0\0\0\0\0\xFF\xFB\x90\x64";

/// Header kotak `ftyp` MP4 (brand `isom`).
fn mp4() -> Vec<u8> {
    let mut head = vec![0, 0, 0, 0x18];
    head.extend_from_slice(b"ftypisom\0\0\x02\0isomiso2");
    head.extend_from_slice(&[0; 64]);
    head
}

async fn prepared() -> (Env, Login) {
    let env = setup_with_storage().await;
    let users = seed(&env).await;
    let (_, id, username) = users
        .iter()
        .find(|(role, _, _)| *role == UserRole::Guru)
        .expect("guru");
    let guru = login(&env, id, username).await;
    (env, guru)
}

/// Satu bagian multipart: nama field, nama berkas, `Content-Type` yang diklaim klien, dan isi.
struct Part<'a> {
    name: &'a str,
    filename: Option<&'a str>,
    content_type: &'a str,
    data: &'a [u8],
}

fn file<'a>(filename: &'a str, content_type: &'a str, data: &'a [u8]) -> Part<'a> {
    Part {
        name: "file",
        filename: Some(filename),
        content_type,
        data,
    }
}

fn multipart(parts: &[Part<'_>]) -> Vec<u8> {
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        let disposition = match part.filename {
            Some(filename) => format!(
                "Content-Disposition: form-data; name=\"{}\"; filename=\"{filename}\"\r\n",
                part.name
            ),
            None => format!("Content-Disposition: form-data; name=\"{}\"\r\n", part.name),
        };
        body.extend_from_slice(disposition.as_bytes());
        body.extend_from_slice(format!("Content-Type: {}\r\n\r\n", part.content_type).as_bytes());
        body.extend_from_slice(part.data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

/// Header `Content-Type` dan body multipart dengan satu berkas di field `file`.
pub(crate) fn multipart_file(data: &[u8]) -> (String, Vec<u8>) {
    (
        format!("multipart/form-data; boundary={BOUNDARY}"),
        multipart(&[file("gambar.png", "image/png", data)]),
    )
}

fn upload_request(who: &Login, body: Vec<u8>) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(PATH)
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .expect("request")
}

async fn upload(env: &Env, who: &Login, parts: &[Part<'_>]) -> Reply {
    env.send(upload_request(who, multipart(parts))).await
}

fn rejected(reply: &Reply) -> Value {
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], "validation_failed");
    reply.body["details"]["fields"].clone()
}

pub(crate) fn file_code(reply: &Reply) -> String {
    let fields = rejected(reply);
    assert_eq!(fields[0]["field"], "file", "{fields}");
    fields[0]["code"].as_str().expect("code").to_owned()
}

fn s3_client(env: &Env) -> aws_sdk_s3::Client {
    let sdk = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .http_client(aws_smithy_http_client::Builder::new().build_http())
        .endpoint_url(&env.s3.endpoint)
        .region(Region::new(env.s3.region.clone()))
        .credentials_provider(Credentials::new(
            env.s3.access_key.expose(),
            env.s3.secret_key.expose(),
            None,
            None,
            "uji",
        ))
        .force_path_style(true)
        .build();
    aws_sdk_s3::Client::from_conf(sdk)
}

/// Kunci semua objek dan jumlah upload multipart yang belum selesai di bucket uji.
pub(crate) async fn bucket(env: &Env) -> (Vec<String>, usize) {
    let client = s3_client(env);
    let objects = client
        .list_objects_v2()
        .bucket(S3_BUCKET)
        .send()
        .await
        .expect("list_objects_v2");
    let keys = objects
        .contents()
        .iter()
        .filter_map(|object| object.key().map(str::to_owned))
        .collect();
    let uploads = client
        .list_multipart_uploads()
        .bucket(S3_BUCKET)
        .send()
        .await
        .expect("list_multipart_uploads")
        .uploads()
        .len();
    (keys, uploads)
}

async fn media_rows(env: &Env) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM media_assets")
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("count")
}

#[tokio::test]
async fn gambar_audio_video_tersimpan_dengan_kunci_tenant() {
    let (env, guru) = prepared().await;
    let mut png = PNG.to_vec();
    png.extend_from_slice(&[0x42; 70_000]);
    let video = mp4();
    let cases: [(&[u8], &str, &str, &str, &str); 3] = [
        (&png, "  Gambar soal 1.png ", "image", "image/png", "png"),
        (MP3, "lagu.mp3", "audio", "audio/mpeg", "mp3"),
        (&video, "klip.bin", "video", "video/mp4", "mp4"),
    ];
    for (data, name, kind, content_type, ext) in cases {
        // `Content-Type` klien sengaja salah: jenis diambil dari isi berkas.
        let reply = upload(
            &env,
            &guru,
            &[Part {
                name: "file",
                filename: Some(name),
                content_type: "application/octet-stream",
                data,
            }],
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        assert_eq!(reply.body["kind"], kind);
        assert_eq!(reply.body["content_type"], content_type);
        assert_eq!(reply.body["size_bytes"], data.len());
        assert_eq!(reply.body["original_name"], name.trim());
        // Kunci objek tidak pernah keluar; URL unduhan bertanda tangan ditambahkan F1-04.2 (Q-123).
        assert!(reply.body.get("storage_key").is_none());
        let id = reply.body["id"].as_str().expect("id");
        assert!(
            reply.body["url"]
                .as_str()
                .is_some_and(|url| url.starts_with(&format!("/api/v1/media/{id}?exp="))),
            "{}",
            reply.body
        );

        let row = sqlx::query(
            "SELECT storage_key, created_by::text AS created_by, ext FROM media_assets
              WHERE id = $1",
        )
        .bind(Uuid::parse_str(id).expect("uuid"))
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("baris media");
        let key: String = row.get("storage_key");
        assert_eq!(key, format!("tenants/{A}/media/{id}.{ext}"));
        assert_eq!(row.get::<String, _>("created_by"), guru.user);

        let object = s3_client(&env)
            .head_object()
            .bucket(S3_BUCKET)
            .key(&key)
            .send()
            .await
            .expect("objek tersimpan");
        assert_eq!(object.content_length(), Some(data.len() as i64));
        assert_eq!(object.content_type(), Some(content_type));
    }
}

#[tokio::test]
async fn svg_html_xml_dan_skrip_ditolak_tanpa_objek() {
    let (env, guru) = prepared().await;
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><rect/></svg>"#;
    let html = b"<!DOCTYPE html><html><body><script>alert(1)</script></body></html>";
    let xml = b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    let script = b"#!/bin/sh\nrm -rf /\n";
    let zip = b"PK\x03\x04\x14\0\0\0\0\0";
    for (data, name, claimed) in [
        (&svg[..], "gambar.png", "image/png"),
        (&html[..], "soal.jpg", "image/jpeg"),
        (&xml[..], "data.svg", "image/svg+xml"),
        (&script[..], "audio.mp3", "audio/mpeg"),
        (&zip[..], "video.mp4", "video/mp4"),
    ] {
        let reply = upload(&env, &guru, &[file(name, claimed, data)]).await;
        assert_eq!(file_code(&reply), "type_not_allowed", "{name}");
    }
    assert_eq!(media_rows(&env).await, 0);
    assert_eq!(bucket(&env).await, (Vec::new(), 0));
}

#[tokio::test]
async fn tanpa_berkas_ditolak_required() {
    let (env, guru) = prepared().await;
    let other = Part {
        name: "catatan",
        filename: None,
        content_type: "text/plain",
        data: b"bukan berkas",
    };
    assert_eq!(file_code(&upload(&env, &guru, &[other]).await), "required");
    assert_eq!(
        file_code(&upload(&env, &guru, &[file("kosong.png", "image/png", b"")]).await),
        "required"
    );
    let json = Request::builder()
        .method(Method::POST)
        .uri(PATH)
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", guru.access))
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("request");
    assert_eq!(file_code(&env.send(json).await), "required");

    // Field `file` dipakai walau ada field lain sebelumnya.
    let reply = upload(
        &env,
        &guru,
        &[
            Part {
                name: "catatan",
                filename: None,
                content_type: "text/plain",
                data: b"abc",
            },
            file("a.png", "image/png", PNG),
        ],
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
}

#[tokio::test]
async fn di_atas_100_mb_ditolak_tanpa_objek() {
    let (env, guru) = prepared().await;

    // `Content-Length` yang sudah melewati batas ditolak sebelum body dibaca.
    let mut declared = upload_request(&guru, multipart(&[file("a.png", "image/png", PNG)]));
    declared
        .headers_mut()
        .insert(CONTENT_LENGTH, (BODY_LIMIT_BYTES + 1).into());
    assert_eq!(file_code(&env.send(declared).await), "too_large");

    // Tanpa `Content-Length`: dihitung saat mengalir.
    let mut data = PNG.to_vec();
    data.resize(usize::try_from(MAX_MEDIA_BYTES + 1).expect("usize"), 0);
    let reply = upload(&env, &guru, &[file("besar.png", "image/png", &data)]).await;
    assert_eq!(file_code(&reply), "too_large");
    assert_eq!(media_rows(&env).await, 0);
    assert_eq!(bucket(&env).await, (Vec::new(), 0));
}

#[tokio::test]
async fn baris_gagal_dibuat_objek_dihapus() {
    let (env, guru) = prepared().await;
    sqlx::raw_sql(
        "CREATE FUNCTION uji_tolak_media() RETURNS trigger LANGUAGE plpgsql AS
           $$ BEGIN RAISE EXCEPTION 'uji: insert media ditolak'; END $$;
         CREATE TRIGGER uji_tolak_media BEFORE INSERT ON media_assets
           FOR EACH ROW EXECUTE FUNCTION uji_tolak_media();",
    )
    .execute(&mut env.superuser().await)
    .await
    .expect("trigger");
    let reply = upload(&env, &guru, &[file("a.png", "image/png", PNG)]).await;
    assert_eq!(
        reply.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{}",
        reply.body
    );
    assert_eq!(media_rows(&env).await, 0);
    assert_eq!(bucket(&env).await, (Vec::new(), 0));
}
