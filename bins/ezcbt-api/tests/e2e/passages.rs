//! F1-05.3: wacana `/api/v1/admin/passages` (PRD QB-05; Q-127 opsi a) dengan PostgreSQL asli:
//! gambar, audio, dan video dirujuk lewat `media_id` dengan statistik media dan URL bertanda tangan,
//! rujukan ke media yang tidak ada atau foto siswa ditolak, soal hanya merujuk wacana paket yang
//! sama, wacana yang dipakai soal tidak dapat dihapus, hak ubah mengikuti paket, salin paket
//! menyalin wacana beserta kaitannya, audit, dan isolasi tenant. Akses per izin diuji suite
//! `tests/authz`.

use application::ports::passages::PassageStore as _;
use axum::http::{Method, StatusCode};
use domain::question_bank::PassageId;
use infrastructure::postgres::PgPassages;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::Login;
use crate::question_packages::{
    B, PACKAGES, Users, bing_psat, call, create, fields, id, prepared, tenant,
};
use crate::support::{A, Env, Reply};

const PASSAGES: &str = "/api/v1/admin/passages";

/// Media tenant A kategori `category` berjenis `kind` tanpa objek di storage (cukup barisnya untuk
/// pemeriksaan rujukan dan statistik).
pub async fn insert_media(env: &Env, category: &str, kind: &str) -> String {
    let (content_type, ext) = match kind {
        "audio" => ("audio/mpeg", "mp3"),
        "video" => ("video/mp4", "mp4"),
        _ => ("image/png", "png"),
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO media_assets (tenant_id, id, category, kind, content_type, ext, size_bytes,
                                   storage_key, created_by)
         SELECT $1::uuid, $2, $3, $4, $5, $6, 64,
                'tenants/' || $1 || '/' || $3 || '/' || $2 || '.' || $6, id
           FROM users WHERE tenant_id = $1::uuid ORDER BY created_at, id LIMIT 1",
    )
    .bind(A)
    .bind(id)
    .bind(category)
    .bind(kind)
    .bind(content_type)
    .bind(ext)
    .execute(&mut env.superuser().await)
    .await
    .expect("media uji");
    id.to_string()
}

async fn package_of(users: &Users, who: &Login, master: &(String, String)) -> String {
    id(&create(&users.env, who, &master.0, &master.1, "Paket wacana").await)
}

async fn post_passage(env: &Env, who: &Login, package: &str, content: &str) -> Reply {
    call(
        env,
        Method::POST,
        PASSAGES,
        who,
        Some(json!({ "package_id": package, "title": "Teks bacaan", "content": content })),
    )
    .await
}

async fn passage(env: &Env, who: &Login, package: &str, content: &str) -> Value {
    let reply = post_passage(env, who, package, content).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body
}

fn essay(passage: Option<&str>) -> Value {
    json!({ "type": "essay", "content": "Jelaskan isi teks.", "passage_id": passage })
}

fn questions_path(package: &str) -> String {
    format!("{PACKAGES}/{package}/questions")
}

#[tokio::test]
async fn media_dirujuk_lewat_media_id_dengan_statistik() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let image = insert_media(env, "media", "image").await;
    let audio = insert_media(env, "media", "audio").await;
    let video = insert_media(env, "media", "video").await;
    let photo = insert_media(env, "photos", "image").await;

    let content = format!(
        "![peta|320](media:{image})\n\nDengarkan [audio](media:{audio}) dan tonton \
         [video](media:{video}). Ulang: ![](media:{image}) $x^2$"
    );
    let created = passage(env, &users.guru, &package, &content).await;
    assert_eq!(created["title"], "Teks bacaan");
    assert_eq!(created["content"], content.as_str());
    assert_eq!(
        created["media_stats"],
        json!({ "image": 1, "audio": 1, "video": 1 })
    );
    for media in [&image, &audio, &video] {
        let url = created["media"][media.as_str()]
            .as_str()
            .expect("url media");
        assert!(
            url.starts_with(&format!("/api/v1/media/{media}?exp=")),
            "{url}"
        );
    }

    // Foto siswa dan media yang tidak ada bukan media soal; judul wajib.
    let missing = Uuid::now_v7();
    for bad in [
        format!("![](media:{photo})"),
        format!("![](media:{missing})"),
    ] {
        let reply = post_passage(env, &users.guru, &package, &bad).await;
        assert_eq!(
            fields(&reply),
            json!([{ "field": "content", "code": "invalid" }])
        );
    }
    let reply = call(
        env,
        Method::POST,
        PASSAGES,
        &users.guru,
        Some(json!({ "package_id": package, "title": " ", "content": "" })),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "title", "code": "required" },
            { "field": "content", "code": "required" },
        ])
    );

    // Daftar wajib menyebut paket; menyunting mengganti judul dan konten.
    let reply = call(env, Method::GET, PASSAGES, &users.guru, None).await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "package_id", "code": "required" }])
    );
    let path = format!("{PASSAGES}/{}", id(&created));
    let reply = call(
        env,
        Method::PUT,
        &path,
        &users.guru,
        Some(json!({ "title": "Teks bacaan 2", "content": format!("Hanya ![](media:{audio})") })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["title"], "Teks bacaan 2");
    assert_eq!(
        reply.body["media_stats"],
        json!({ "image": 0, "audio": 1, "video": 0 })
    );
    assert_eq!(reply.body["created_at"], created["created_at"]);
    let reply = call(
        env,
        Method::GET,
        &format!("{PASSAGES}?package_id={package}&limit=1"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(reply.body["items"][0]["title"], "Teks bacaan 2");
    assert_eq!(reply.body["next_cursor"], Value::Null);
}

#[tokio::test]
async fn soal_merujuk_wacana_paket_sama_dan_wacana_terpakai_tidak_terhapus() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let other = package_of(&users, &users.guru, &master).await;
    let own = id(&passage(env, &users.guru, &package, "Bacalah teks berikut.").await);
    let foreign = id(&passage(env, &users.guru, &other, "Teks paket lain.").await);

    let reply = call(
        env,
        Method::POST,
        &questions_path(&package),
        &users.guru,
        Some(essay(Some(&foreign))),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "passage_id", "code": "invalid" }])
    );
    let reply = call(
        env,
        Method::POST,
        &questions_path(&package),
        &users.guru,
        Some(essay(Some(&own))),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.body["passage_id"], own.as_str());
    let question = format!("{}/{}", questions_path(&package), id(&reply.body));

    // Wacana yang dipakai soal tidak dapat dihapus.
    let passage_path = format!("{PASSAGES}/{own}");
    let reply = call(env, Method::DELETE, &passage_path, &users.guru, None).await;
    assert_eq!(fields(&reply), json!([{ "field": "id", "code": "in_use" }]));

    // Soal dilepas dari wacana (tetap tanpa wacana bila `passage_id` tidak dikirim), lalu wacana
    // dapat dihapus dan tidak dapat dirujuk lagi.
    let reply = call(
        env,
        Method::PUT,
        &question,
        &users.guru,
        Some(json!({ "content": "Jelaskan isi teks." })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["passage_id"], Value::Null);
    let reply = call(env, Method::DELETE, &passage_path, &users.guru, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let reply = call(env, Method::GET, &passage_path, &users.guru, None).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.body["details"]["entity"], "passage");
    let reply = call(
        env,
        Method::PUT,
        &question,
        &users.guru,
        Some(essay(Some(&own))),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "passage_id", "code": "invalid" }])
    );

    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs
          WHERE tenant_id = $1::uuid AND resource_type = 'passage'
          ORDER BY created_at, id",
    )
    .bind(A)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("audit");
    assert_eq!(
        actions,
        ["passage:create", "passage:create", "passage:delete"]
    );
}

#[tokio::test]
async fn hak_ubah_wacana_mengikuti_paket() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let theirs = package_of(&users, &users.guru_b, &master).await;
    let text = passage(env, &users.guru_b, &theirs, "Teks milik guru B.").await;
    let path = format!("{PASSAGES}/{}", id(&text));
    let list = format!("{PASSAGES}?package_id={theirs}");
    let update = json!({ "title": "Diambil alih", "content": "Isi baru." });

    // Tidak dibagikan: wacana dan paketnya tidak terlihat.
    for (method, body) in [
        (Method::GET, None),
        (Method::PUT, Some(update.clone())),
        (Method::DELETE, None),
    ] {
        let reply = call(env, method.clone(), &path, &users.guru, body).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method}");
        assert_eq!(reply.body["details"]["entity"], "passage");
    }
    let reply = call(env, Method::GET, &list, &users.guru, None).await;
    assert_eq!(reply.body["details"]["entity"], "question_package");
    let reply = post_passage(env, &users.guru, &theirs, "Sisipan.").await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.body["details"]["entity"], "question_package");

    // Dibagikan: wacana terlihat, tetapi tidak dapat diubah.
    let reply = call(
        env,
        Method::PUT,
        &format!("{PACKAGES}/{theirs}/shares"),
        &users.guru_b,
        Some(json!({ "shares": [{ "user_id": users.guru.user, "mode": "view" }] })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = call(env, Method::GET, &path, &users.guru, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = call(env, Method::GET, &list, &users.guru, None).await;
    assert_eq!(reply.body["items"].as_array().map(Vec::len), Some(1));
    for reply in [
        post_passage(env, &users.guru, &theirs, "Sisipan.").await,
        call(env, Method::PUT, &path, &users.guru, Some(update.clone())).await,
        call(env, Method::DELETE, &path, &users.guru, None).await,
    ] {
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
        assert_eq!(reply.body["code"], "forbidden");
    }

    // Admin Sekolah (cabang kurikulum) boleh mengubah wacana paket siapa pun (ADR-0009).
    let reply = call(env, Method::PUT, &path, &users.admin, Some(update)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["title"], "Diambil alih");
}

#[tokio::test]
async fn salin_paket_menyalin_wacana_dan_kaitannya() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let kept = passage(env, &users.guru, &package, "Teks yang dipakai.").await;
    let dropped = passage(env, &users.guru, &package, "Teks yang dihapus.").await;
    let reply = call(
        env,
        Method::DELETE,
        &format!("{PASSAGES}/{}", id(&dropped)),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    for passage in [Some(id(&kept)), None] {
        let reply = call(
            env,
            Method::POST,
            &questions_path(&package),
            &users.guru,
            Some(essay(passage.as_deref())),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    }

    let reply = call(
        env,
        Method::POST,
        &format!("{PACKAGES}/{package}/copy"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let copy = id(&reply.body);
    let reply = call(
        env,
        Method::GET,
        &format!("{PASSAGES}?package_id={copy}"),
        &users.guru,
        None,
    )
    .await;
    let passages = reply.body["items"].as_array().expect("items").clone();
    assert_eq!(passages.len(), 1);
    assert_eq!(passages[0]["content"], kept["content"]);
    assert_eq!(passages[0]["package_id"], copy.as_str());
    assert_ne!(passages[0]["id"], kept["id"]);
    let reply = call(env, Method::GET, &questions_path(&copy), &users.guru, None).await;
    let questions = reply.body["items"].as_array().expect("items").clone();
    assert_eq!(questions.len(), 2);
    assert_eq!(questions[0]["passage_id"], passages[0]["id"]);
    assert_eq!(questions[1]["passage_id"], Value::Null);
}

#[tokio::test]
async fn wacana_terisolasi_per_tenant() {
    let users = prepared().await;
    let env = &users.env;
    let master = bing_psat(&users).await;
    let package = package_of(&users, &users.guru, &master).await;
    let created = passage(env, &users.guru, &package, "Teks tenant A.").await;
    let passage_id = PassageId::from_uuid(Uuid::parse_str(&id(&created)).expect("uuid"));
    let store = PgPassages::new(env.app_pool().await);
    assert!(
        store
            .find(tenant(A), passage_id)
            .await
            .expect("find")
            .is_some()
    );
    assert_eq!(store.find(tenant(B), passage_id).await.expect("find"), None);
}
