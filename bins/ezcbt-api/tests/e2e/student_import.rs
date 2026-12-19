//! F1-02.2: import siswa `POST /api/v1/admin/students/import` (PRD MST-01, 8, 9; Q-115, Q-118) dengan
//! PostgreSQL, Dragonfly, dan Garage asli: berkas diperiksa dan disimpan berprefix tenant, job
//! `import_students` dibuat lewat `enqueue_tenant_job` (tenant dari sesi, `max_attempts = 1`), lalu
//! dijalankan seperti worker: baris dibuat atau diperbarui per transaksi, galat per baris
//! dilaporkan di `job_runs`, dan berkas dihapus. Idempotency-Key dan batas berkas. Akses per peran
//! diuji suite `tests/authz`. Semua data sintetis.

use application::student_import::RunStudentImport;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use domain::student_import::MAX_IMPORT_ROWS;
use domain::tenant::TenantId;
use infrastructure::crypto::{WrappedDek, card_password_aad};
use infrastructure::dragonfly::DragonflyPublisher;
use infrastructure::postgres::{PgCardCredentials, PgStudents, PgTenantJobs};
use infrastructure::s3::S3Storage;
use infrastructure::spreadsheet::CalamineSheets;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, login, role_permissions, seed};
use crate::support::{A, Env, HOST_A, Reply, keys, setup_with_storage, xlsx};

const PATH: &str = "/api/v1/admin/students/import";
const BOUNDARY: &str = "batas-impor-ezcbt";

/// Admin sekolah, serta username dan sesi guru (staf lain, pemegang peran non-siswa).
async fn prepared() -> (Env, Login, String, Login) {
    let env = setup_with_storage().await;
    let users = seed(&env).await;
    let (_, id, username) = users
        .iter()
        .find(|(role, _, _)| *role == UserRole::AdminSekolah)
        .expect("admin");
    let admin = login(&env, id, username).await;
    let (_, guru_id, guru) = users
        .iter()
        .find(|(role, _, _)| *role == UserRole::Guru)
        .expect("guru");
    let guru_login = login(&env, guru_id, guru).await;
    (env, admin, guru.clone(), guru_login)
}

/// `GET /api/v1/jobs/{id}`.
async fn get_job(env: &Env, who: &Login, id: &str) -> Reply {
    env.send(
        Request::builder()
            .method(Method::GET)
            .uri(format!("/api/v1/jobs/{id}"))
            .header(HOST, HOST_A)
            .header(AUTHORIZATION, format!("Bearer {}", who.access))
            .body(Body::empty())
            .expect("request"),
    )
    .await
}

fn not_found(reply: &Reply) {
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    assert_eq!(reply.body["code"], "not_found");
}

fn upload_request(who: &Login, key: Option<&str>, file: Option<&[u8]>) -> Request<Body> {
    let mut body = Vec::new();
    if let Some(file) = file {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"siswa.xlsx\"\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(file);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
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
    env.send(upload_request(who, Some(key), Some(file))).await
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

/// Menjalankan job seperti `ImportStudentsJob` di worker, dengan payload dari baris `jobs`.
async fn run_job(env: &Env, job: &str) {
    let (tenant, payload): (Uuid, Value) =
        sqlx::query_as("SELECT tenant_id, payload FROM jobs WHERE id = $1::uuid")
            .bind(job)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("baris jobs");
    let pool = env.app_pool().await;
    let runner = RunStudentImport::new(
        S3Storage::new(&env.s3),
        CalamineSheets,
        PgTenantJobs::new(pool.clone()),
        PgStudents::new(pool.clone()),
        PgCardCredentials::new(pool, keys(), env.hasher()),
        DragonflyPublisher::new(env.redis.clone()),
    );
    runner
        .run(
            Some(TenantId::from_uuid(tenant)),
            Uuid::parse_str(job).expect("uuid"),
            &payload,
        )
        .await
        .expect("job import");
}

/// Kunci objek di bucket uji.
async fn objects(env: &Env) -> Vec<String> {
    crate::media::bucket(env).await.0
}

async fn job_run(env: &Env, job: &str) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object('status', status, 'kind', kind, 'total', total,
                'processed', processed, 'created', created, 'updated', updated,
                'failed', failed, 'errors', errors, 'created_by', created_by::text)
           FROM job_runs WHERE id = $1::uuid",
    )
    .bind(job)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("job_runs")
}

async fn class(env: &Env, code: &str) -> String {
    sqlx::query_scalar(
        "INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ($1::uuid, uuidv7(), $2, 10) RETURNING id::text",
    )
    .bind(A)
    .bind(code)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("kelas")
}

async fn named(env: &Env, table: &str, name: &str) -> String {
    let sql = format!(
        "INSERT INTO {table} (tenant_id, id, name, capacity)
         VALUES ($1::uuid, uuidv7(), $2, 30) RETURNING id::text"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(A)
        .bind(name)
        .fetch_one(&mut env.superuser().await)
        .await
        .expect(table)
}

async fn create_student(env: &Env, admin: &Login, username: &str, class_id: &str) -> Value {
    let reply = env
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/admin/students")
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {}", admin.access))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "username": username, "name": "Lama", "class_id": class_id })
                        .to_string(),
                ))
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body
}

async fn student_login(env: &Env, username: &str, password: &str) -> StatusCode {
    env.send(
        Request::builder()
            .method(Method::POST)
            .uri("/api/v1/auth/login")
            .header(HOST, HOST_A)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": username, "password": password, "device_id": "perangkat-impor" })
                    .to_string(),
            ))
            .expect("request"),
    )
    .await
    .status
}

/// Password Kartu Login siswa, dibuka dari `card_password_enc` dengan KEK uji.
async fn card_password(env: &Env, username: &str) -> String {
    let mut su = env.superuser().await;
    let (student, enc): (Uuid, Vec<u8>) = sqlx::query_as(
        "SELECT s.id, s.card_password_enc FROM students s
           JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
          WHERE s.tenant_id = $1::uuid AND u.username = $2",
    )
    .bind(A)
    .bind(username)
    .fetch_one(&mut su)
    .await
    .expect("siswa");
    let (bytes, kek_version): (Vec<u8>, i32) =
        sqlx::query_as("SELECT dek_wrapped, dek_kek_version FROM tenants WHERE id = $1::uuid")
            .bind(A)
            .fetch_one(&mut su)
            .await
            .expect("DEK");
    let tenant = Uuid::parse_str(A).expect("uuid");
    let dek = keys()
        .unwrap_dek(tenant, &WrappedDek { bytes, kek_version })
        .expect("buka DEK");
    let plain = dek
        .decrypt_field(&card_password_aad(tenant, student), &enc)
        .expect("dekripsi");
    String::from_utf8(plain).expect("utf-8")
}

#[tokio::test]
async fn baris_dibuat_diperbarui_dan_ditolak_per_baris() {
    let (env, admin, guru, guru_login) = prepared().await;
    let kelas = class(&env, "X-IPA-1").await;
    let sesi = named(&env, "exam_session_slots", "Sesi 1").await;
    let ruang = named(&env, "rooms", "Lab 1").await;
    let budi = create_student(&env, &admin, "budi", &kelas).await;
    let citra = create_student(&env, &admin, "citra", &kelas).await;
    let reply = env
        .send(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!(
                    "/api/v1/admin/students/{}",
                    citra["id"].as_str().expect("id")
                ))
                .header(HOST, HOST_A)
                .header(AUTHORIZATION, format!("Bearer {}", admin.access))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    // Peran guru dipegang siswa "dedi" lewat jalur langsung (API menolaknya, SSD Q-060).
    let dedi = create_student(&env, &admin, "dedi", &kelas).await;
    let (guru_role, _) = role_permissions(&env, "guru").await;
    sqlx::query(
        "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type)
         VALUES ($1::uuid, uuidv7(), $2::uuid, $3::uuid, 'tenant')",
    )
    .bind(A)
    .bind(dedi["user_id"].as_str().expect("user_id"))
    .bind(&guru_role)
    .execute(&mut env.superuser().await)
    .await
    .expect("peran guru");

    let file = xlsx(&[
        &[
            "Username", "NAMA", "kelas", "nisn", "sesi", "ruang", "password", "agama", "catatan",
        ],
        &[
            "ani",
            "Ani",
            "x ipa 1",
            "0012345678",
            "sesi 1",
            "LAB 1",
            "",
            "Islam",
            "x",
        ],
        &[
            "budi",
            "Budi Baru",
            "X-IPA-1",
            "",
            "",
            "",
            "rahasia-baru-1",
            "",
            "",
        ],
        &["Ani", "Ani Kembar", "X-IPA-1", "", "", "", "", "", ""],
        &[guru.as_str(), "Guru", "X-IPA-1", "", "", "", "", "", ""],
        &["citra", "Citra", "X-IPA-1", "", "", "", "", "", ""],
        &["dedi", "Dedi", "X-IPA-1", "", "", "", "", "", ""],
        &["eko", "Eko", "X-IPS-9", "", "", "", "", "", ""],
        &["fani", "Fani", "X-IPA-1", "", "", "", "", "Lainnya", ""],
        &["", "", "", "", "", "", "", "", ""],
        &["gina", "", "X-IPA-1", "", "", "", "", "", ""],
    ]);
    let key = Uuid::new_v4().to_string();
    let job = job_id(&upload(&env, &admin, &key, &file).await);

    let (tenant, kind, max_attempts, status): (Uuid, String, i32, String) = sqlx::query_as(
        "SELECT tenant_id, kind, max_attempts, status FROM jobs WHERE id = $1::uuid",
    )
    .bind(&job)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("jobs");
    assert_eq!(
        (
            tenant.to_string(),
            kind.as_str(),
            max_attempts,
            status.as_str()
        ),
        (A.to_owned(), "import_students", 1, "queued")
    );
    let stored = objects(&env).await;
    assert_eq!(stored, [format!("tenants/{A}/imports/{job}.xlsx")]);
    let queued = job_run(&env, &job).await;
    assert_eq!(queued["status"], "queued");
    assert_eq!(queued["total"], 9);
    assert_eq!(queued["created_by"], admin.user.as_str());
    let reply = get_job(&env, &admin, &job).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body,
        json!({ "status": "queued", "kind": "import_students", "total": 9, "processed": 0,
                "created": 0, "updated": 0, "failed": 0, "errors": [] })
    );
    // Hanya pembuat job yang dapat membacanya (Q-120).
    not_found(&get_job(&env, &guru_login, &job).await);
    not_found(&get_job(&env, &admin, &Uuid::new_v4().to_string()).await);
    not_found(&get_job(&env, &admin, "bukan-uuid").await);

    run_job(&env, &job).await;

    let reply = get_job(&env, &admin, &job).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let done = reply.body;
    assert_eq!(done["kind"], "import_students");
    assert_eq!(
        [
            &done["status"],
            &done["processed"],
            &done["created"],
            &done["updated"],
            &done["failed"]
        ],
        [
            &json!("succeeded"),
            &json!(9),
            &json!(1),
            &json!(1),
            &json!(7)
        ]
    );
    assert_eq!(
        done["errors"],
        json!([
            { "row": 4, "field": "username", "code": "duplicate_in_file" },
            { "row": 5, "field": "username", "code": "role_conflict" },
            { "row": 6, "field": "username", "code": "taken" },
            { "row": 7, "field": "username", "code": "constraint_violation", "constraint": "ssd_student_staff" },
            { "row": 8, "field": "kelas", "code": "invalid" },
            { "row": 9, "field": "agama", "code": "invalid" },
            { "row": 11, "field": "nama", "code": "required" },
        ])
    );
    assert!(objects(&env).await.is_empty(), "berkas dihapus setelah job");

    // Siswa baru: master dicocokkan tanpa membedakan huruf, password dibuat dan bisa dipakai login.
    let (nisn, class_id, slot, room, religion, role): (
        Option<String>,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    ) = sqlx::query_as(
        "SELECT s.nisn, s.class_id::text, s.session_slot_id::text, s.room_id::text, s.religion, u.role
           FROM students s JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
          WHERE s.tenant_id = $1::uuid AND u.username = 'ani'",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("ani");
    assert_eq!(
        (
            nisn.as_deref(),
            class_id,
            slot,
            room,
            religion.as_deref(),
            role.as_str()
        ),
        (
            Some("0012345678"),
            kelas.clone(),
            Some(sesi),
            Some(ruang),
            Some("Islam"),
            "siswa"
        )
    );
    let generated = card_password(&env, "ani").await;
    assert_eq!(generated.len(), 8);
    assert_eq!(student_login(&env, "ani", &generated).await, StatusCode::OK);

    // Siswa lama: sel kosong = tidak berubah, password baru di hash dan ciphertext.
    let (name, status): (String, String) = sqlx::query_as(
        "SELECT s.name, u.status FROM students s
           JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
          WHERE s.id = $1::uuid",
    )
    .bind(budi["id"].as_str().expect("id"))
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("budi");
    assert_eq!((name.as_str(), status.as_str()), ("Budi Baru", "active"));
    assert_eq!(card_password(&env, "budi").await, "rahasia-baru-1");
    assert_eq!(
        student_login(&env, "budi", "rahasia-baru-1").await,
        StatusCode::OK
    );

    // Job yang sudah selesai tidak dijalankan ulang.
    run_job(&env, &job).await;
    assert_eq!(job_run(&env, &job).await["created"], 1);
}

#[tokio::test]
async fn kunci_idempoten_dan_batas_berkas() {
    let (env, admin, _, _) = prepared().await;
    class(&env, "X-1").await;
    let file = xlsx(&[&["username", "nama", "kelas"], &["ani", "Ani", "X-1"]]);

    assert_eq!(
        rejected(&env.send(upload_request(&admin, None, Some(&file))).await),
        pair("Idempotency-Key", "required")
    );
    assert_eq!(
        rejected(
            &env.send(upload_request(&admin, Some("bukan-uuid"), Some(&file)))
                .await
        ),
        pair("Idempotency-Key", "invalid")
    );

    let key = Uuid::new_v4().to_string();
    let first = job_id(&upload(&env, &admin, &key, &file).await);
    let again = job_id(&upload(&env, &admin, &key, &file).await);
    assert_eq!(first, again, "kunci dan berkas sama → job sama");
    let other = xlsx(&[&["username", "nama", "kelas"], &["budi", "Budi", "X-1"]]);
    let reply = upload(&env, &admin, &key, &other).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["code"], "idempotency_conflict");
    let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM job_runs")
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("hitung");
    assert_eq!(runs, 1);

    let fresh = || Uuid::new_v4().to_string();
    assert_eq!(
        rejected(&env.send(upload_request(&admin, Some(&fresh()), None)).await),
        pair("file", "required")
    );
    let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), png).await),
        pair("file", "type_not_allowed")
    );
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), b"PK\x03\x04bukan xlsx").await),
        pair("file", "type_not_allowed")
    );
    let mut rows: Vec<Vec<String>> = vec![vec!["username".into(), "nama".into(), "kelas".into()]];
    for i in 0..=MAX_IMPORT_ROWS {
        rows.push(vec![format!("s{i}"), "Siswa".into(), "X-1".into()]);
    }
    let rows: Vec<Vec<&str>> = rows
        .iter()
        .map(|r| r.iter().map(String::as_str).collect())
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), &xlsx(&rows)).await),
        pair("file", "too_large")
    );
    // Zip bomb berbentuk xlsx: rasio dekompresi diperiksa sebelum dibaca (Q-121).
    let bomb =
        crate::support::zip_file(&[("xl/worksheets/sheet1.xml", &vec![b' '; 4 * 1024 * 1024])]);
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), &bomb).await),
        pair("file", "compression_ratio")
    );
    let mut big = b"PK\x03\x04".to_vec();
    big.resize(5 * 1024 * 1024 + 1, 0);
    assert_eq!(
        rejected(&upload(&env, &admin, &fresh(), &big).await),
        pair("file", "too_large")
    );

    let stored = objects(&env).await;
    assert_eq!(stored, [format!("tenants/{A}/imports/{first}.xlsx")]);
}
