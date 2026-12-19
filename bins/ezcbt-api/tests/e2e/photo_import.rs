//! F1-02.3: upload ZIP foto siswa `POST /api/v1/admin/students/photos` (PRD MST-03; BE §12, §14;
//! Q-121) dengan PostgreSQL, Dragonfly, dan Garage asli: ZIP diperiksa tanpa didekompresi dan
//! disimpan berprefix tenant, job `import_photos_zip` dibuat lewat `enqueue_tenant_job`
//! (`max_attempts = 1`), lalu dijalankan seperti worker: foto dipasang ke siswa dengan nama objek
//! acak, foto lama di-soft-delete, entri gagal dilaporkan di `job_runs`, dan ZIP dihapus. Zip
//! bomb, batas entri, dan Idempotency-Key. Akses per peran diuji suite `tests/authz`. Semua data
//! sintetis.

use application::photo_import::RunPhotoImport;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use domain::photo_import::MAX_ZIP_ENTRIES;
use domain::tenant::TenantId;
use infrastructure::archive::ZipArchives;
use infrastructure::dragonfly::DragonflyPublisher;
use infrastructure::postgres::{PgStudents, PgTenantJobs};
use infrastructure::s3::S3Storage;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, login, seed};
use crate::support::{A, Env, HOST_A, Reply, setup_with_storage, zip_file};

const PATH: &str = "/api/v1/admin/students/photos";
const BOUNDARY: &str = "batas-foto-ezcbt";
/// Batas foto job uji (`PHOTO_MAX_BYTES` bawaan, 2 MB).
const PHOTO_MAX_BYTES: u64 = 2 * 1024 * 1024;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
const JPG: &[u8] = b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0";

async fn prepared() -> (Env, Login) {
    let env = setup_with_storage().await;
    let users = seed(&env).await;
    let (_, id, username) = users
        .iter()
        .find(|(role, _, _)| *role == UserRole::AdminSekolah)
        .expect("admin");
    let admin = login(&env, id, username).await;
    (env, admin)
}

fn upload_request(who: &Login, key: Option<&str>, file: &[u8]) -> Request<Body> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"foto.zip\"\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(PATH)
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        );
    if let Some(key) = key {
        request = request.header("Idempotency-Key", key);
    }
    request.body(Body::from(body)).expect("request")
}

async fn upload(env: &Env, who: &Login, key: &str, file: &[u8]) -> Reply {
    env.send(upload_request(who, Some(key), file)).await
}

fn job_id(reply: &Reply) -> String {
    assert_eq!(reply.status, StatusCode::ACCEPTED, "{}", reply.body);
    reply.body["job_id"].as_str().expect("job_id").to_owned()
}

fn rejected(reply: &Reply) -> Vec<(String, String)> {
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], "validation_failed");
    reply.body["details"]["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .map(|f| {
            (
                f["field"].as_str().expect("field").to_owned(),
                f["code"].as_str().expect("code").to_owned(),
            )
        })
        .collect()
}

fn pair(field: &str, code: &str) -> Vec<(String, String)> {
    vec![(field.to_owned(), code.to_owned())]
}

/// Menjalankan job seperti `ImportPhotosJob` di worker.
async fn run_job(env: &Env, job: &str) {
    let pool = env.app_pool().await;
    RunPhotoImport::new(
        S3Storage::new(&env.s3),
        ZipArchives,
        PgTenantJobs::new(pool.clone()),
        PgStudents::new(pool),
        DragonflyPublisher::new(env.redis.clone()),
        PHOTO_MAX_BYTES,
    )
    .run(
        Some(TenantId::from_uuid(Uuid::parse_str(A).expect("uuid"))),
        Uuid::parse_str(job).expect("uuid"),
    )
    .await
    .expect("job foto");
}

async fn objects(env: &Env) -> Vec<String> {
    crate::media::bucket(env).await.0
}

async fn get_job(env: &Env, who: &Login, id: &str) -> Value {
    let reply = env
        .send(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/v1/jobs/{id}"))
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {}", who.access))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

/// Siswa baru lewat API; mengembalikan id-nya.
async fn student(
    env: &Env,
    admin: &Login,
    class_id: &str,
    username: &str,
    nisn: Option<&str>,
) -> String {
    let reply = env
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/admin/students")
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {}", admin.access))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "username": username, "name": "Siswa Foto", "class_id": class_id, "nisn": nisn })
                        .to_string(),
                ))
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body["id"].as_str().expect("id").to_owned()
}

/// Foto siswa: `(id media, kategori, jenis, ext, kunci objek, nama asal, dihapus)`.
async fn photo_of(
    env: &Env,
    student: &str,
) -> Option<(String, String, String, String, String, Option<String>, bool)> {
    sqlx::query_as(
        "SELECT m.id::text, m.category, m.kind, m.ext, m.storage_key, m.original_name,
                m.deleted_at IS NOT NULL
           FROM students s JOIN media_assets m
             ON m.tenant_id = s.tenant_id AND m.id = s.photo_asset_id
          WHERE s.tenant_id = $1::uuid AND s.id = $2::uuid",
    )
    .bind(A)
    .bind(student)
    .fetch_optional(&mut env.superuser().await)
    .await
    .expect("foto")
}

/// Isi acak yang tidak terkompresi (deflate tidak memperkecilnya), diawali magic PNG.
fn noisy_png(len: usize) -> Vec<u8> {
    let mut state: u32 = 0x1234_5678;
    let mut data = PNG.to_vec();
    while data.len() < len {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        data.push(state.to_le_bytes()[0]);
    }
    data
}

#[tokio::test]
async fn foto_dipasang_diganti_dan_entri_gagal_dilaporkan() {
    let (env, admin) = prepared().await;
    let kelas: String = sqlx::query_scalar(
        "INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ($1::uuid, uuidv7(), 'X-FOTO', 10) RETURNING id::text",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("kelas");
    let budi = student(&env, &admin, &kelas, "Budi", None).await;
    let siti = student(&env, &admin, &kelas, "siti", Some("0012345679")).await;
    let citra = student(&env, &admin, &kelas, "citra", None).await;
    student(&env, &admin, &kelas, "eko", None).await;
    student(&env, &admin, &kelas, "dodi", None).await;
    let reply = env
        .send(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/admin/students/{citra}"))
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {}", admin.access))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);

    let big = noisy_png(PHOTO_MAX_BYTES as usize + 1);
    let file = zip_file(&[
        ("foto/", b""),
        ("foto/budi.png", PNG),
        ("__MACOSX/._budi.png", b"metadata"),
        ("0012345679.jpg", JPG),
        ("citra.png", PNG),
        ("andi.png", PNG),
        ("eko.png", br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#),
        ("dodi.png", &big),
    ]);
    let job = job_id(&upload(&env, &admin, &Uuid::new_v4().to_string(), &file).await);

    let (tenant, kind, max_attempts): (Uuid, String, i32) =
        sqlx::query_as("SELECT tenant_id, kind, max_attempts FROM jobs WHERE id = $1::uuid")
            .bind(&job)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("jobs");
    assert_eq!(
        (tenant.to_string(), kind.as_str(), max_attempts),
        (A.to_owned(), "import_photos_zip", 1)
    );
    assert_eq!(
        objects(&env).await,
        [format!("tenants/{A}/imports/{job}.zip")]
    );
    assert_eq!(
        get_job(&env, &admin, &job).await,
        json!({ "status": "queued", "kind": "import_photos_zip", "total": 6, "processed": 0,
                "created": 0, "updated": 0, "failed": 0, "errors": [] })
    );

    run_job(&env, &job).await;

    assert_eq!(
        get_job(&env, &admin, &job).await,
        json!({ "status": "succeeded", "kind": "import_photos_zip", "total": 6, "processed": 6,
                "created": 0, "updated": 2, "failed": 4, "errors": [
                    { "row": 5, "field": "citra.png", "code": "not_found" },
                    { "row": 6, "field": "andi.png", "code": "not_found" },
                    { "row": 7, "field": "eko.png", "code": "type_not_allowed" },
                    { "row": 8, "field": "dodi.png", "code": "too_large" },
                ] })
    );
    let (budi_photo, category, kind, ext, key, original, deleted) =
        photo_of(&env, &budi).await.expect("foto budi");
    assert_eq!(
        (category.as_str(), kind.as_str(), ext.as_str(), deleted),
        ("photos", "image", "png", false)
    );
    assert_eq!(key, format!("tenants/{A}/photos/{budi_photo}.png"));
    assert_eq!(original.as_deref(), Some("foto/budi.png"));
    let (siti_photo, _, _, ext, siti_key, _, _) = photo_of(&env, &siti).await.expect("foto siti");
    assert_eq!(ext, "jpg");
    let mut stored = objects(&env).await;
    stored.sort();
    let mut expected = vec![key.clone(), siti_key];
    expected.sort();
    assert_eq!(stored, expected, "ZIP dihapus, foto berprefix tenant");
    assert_ne!(budi_photo, siti_photo);

    // ZIP berikutnya mengganti foto Budi; foto lama di-soft-delete.
    let replace = zip_file(&[("BUDI.JPG", JPG)]);
    let job = job_id(&upload(&env, &admin, &Uuid::new_v4().to_string(), &replace).await);
    run_job(&env, &job).await;
    assert_eq!(get_job(&env, &admin, &job).await["updated"], 1);
    let (new_photo, _, _, ext, _, _, deleted) = photo_of(&env, &budi).await.expect("foto baru");
    assert_eq!((ext.as_str(), deleted), ("jpg", false));
    assert_ne!(new_photo, budi_photo);
    let old_deleted: bool = sqlx::query_scalar(
        "SELECT deleted_at IS NOT NULL FROM media_assets WHERE tenant_id = $1::uuid AND id = $2::uuid",
    )
    .bind(A)
    .bind(&budi_photo)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("foto lama");
    assert!(old_deleted);
}

#[tokio::test]
async fn zip_bomb_batas_entri_dan_kunci_idempoten() {
    let (env, admin) = prepared().await;
    let fresh = || Uuid::new_v4().to_string();
    let file = zip_file(&[("budi.png", PNG)]);

    assert_eq!(
        rejected(&env.send(upload_request(&admin, None, &file)).await),
        pair("Idempotency-Key", "required")
    );
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), PNG).await),
        pair("file", "type_not_allowed")
    );
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), b"PK\x03\x04bukan zip").await),
        pair("file", "type_not_allowed")
    );
    // 10 MB nol menjadi kira-kira 10 KB: rasio jauh di atas 100.
    let bomb = zip_file(&[("budi.png", &vec![0u8; 10 * 1024 * 1024])]);
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), &bomb).await),
        pair("file", "compression_ratio")
    );
    let names: Vec<String> = (0..=MAX_ZIP_ENTRIES).map(|i| format!("s{i}.png")).collect();
    let many: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), &zip_file(&many)).await),
        pair("file", "too_large")
    );

    let key = fresh();
    let first = job_id(&upload(&env, &admin, &key, &file).await);
    let again = job_id(&upload(&env, &admin, &key, &file).await);
    assert_eq!(first, again, "kunci dan berkas sama → job sama");
    let reply = upload(&env, &admin, &key, &zip_file(&[("siti.png", PNG)])).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "idempotency_conflict");
    assert_eq!(
        objects(&env).await,
        [format!("tenants/{A}/imports/{first}.zip")]
    );
}
