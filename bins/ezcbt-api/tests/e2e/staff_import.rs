//! F1-03.2: import guru dan staf `POST /api/v1/admin/system-users/import` (PRD MST-08, 3.4;
//! Q-109, Q-143) dengan PostgreSQL, Dragonfly, dan Garage asli: job `import_staff` dibuat lewat
//! `enqueue_tenant_job` lalu dijalankan seperti worker. Baris dibuat atau diperbarui per transaksi,
//! batasan RBAC dan hak kelola akses dicek ulang per baris, sesi dicabut saat password diganti, dan
//! password tidak tersimpan di laporan, audit, atau payload. Pemeriksaan berkas dan akses per peran
//! diuji `student_import` dan suite `tests/authz`. Semua data sintetis.

use std::time::Duration;

use application::identity::RevocationNotice;
use application::staff_import::RunStaffImport;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use domain::tenant::TenantId;
use infrastructure::dragonfly::{DragonflyPublisher, DragonflyRevocations};
use infrastructure::postgres::{PgStaff, PgTenantJobs};
use infrastructure::s3::S3Storage;
use infrastructure::spreadsheet::CalamineSheets;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, PASSWORD, login, seed};
use crate::support::{A, Env, HOST_A, Reply, setup_with_storage, xlsx};
use crate::system_users::{account, custom_role, me, sql, try_login};

const B: &str = "0193a000-0000-7000-8000-00000000b001";
const PATH: &str = "/api/v1/admin/system-users/import";
const BOUNDARY: &str = "batas-impor-staf";
const HEADER: &[&str] = &["Username", "Nama", "Peran", "Password"];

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

async fn upload(env: &Env, who: &Login, key: &str, rows: &[&[&str]]) -> Reply {
    let mut sheet = vec![HEADER];
    sheet.extend(rows);
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"staf.xlsx\"\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(&xlsx(&sheet));
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let request = Request::builder()
        .method(Method::POST)
        .uri(PATH)
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .header("Idempotency-Key", key)
        .body(Body::from(body));
    env.send(request.expect("request")).await
}

/// Menjalankan job seperti `ImportStaffJob` di worker, dengan payload dari baris `jobs`.
async fn run_job(env: &Env, job: &str) {
    let (tenant, payload): (Uuid, Value) =
        sqlx::query_as("SELECT tenant_id, payload FROM jobs WHERE id = $1::uuid")
            .bind(job)
            .fetch_one(&mut env.superuser().await)
            .await
            .expect("baris jobs");
    let pool = env.app_pool().await;
    RunStaffImport::new(
        S3Storage::new(&env.s3),
        CalamineSheets,
        PgTenantJobs::new(pool.clone()),
        PgStaff::new(pool),
        env.hasher(),
        RevocationNotice::new(
            DragonflyRevocations::new(env.redis.clone()),
            DragonflyPublisher::new(env.redis.clone()),
            Duration::from_secs(43_200),
        ),
        DragonflyPublisher::new(env.redis.clone()),
    )
    .run(
        Some(TenantId::from_uuid(tenant)),
        Uuid::parse_str(job).expect("uuid"),
        &payload,
    )
    .await
    .expect("job import");
}

/// Mengunggah `rows`, menjalankan job-nya, dan mengembalikan `job_id` beserta laporannya dari
/// `GET /api/v1/jobs/{id}`.
async fn import(env: &Env, who: &Login, rows: &[&[&str]]) -> (String, Value) {
    let reply = upload(env, who, &Uuid::new_v4().to_string(), rows).await;
    assert_eq!(reply.status, StatusCode::ACCEPTED, "{}", reply.body);
    let job = reply.body["job_id"].as_str().expect("job_id").to_owned();
    run_job(env, &job).await;
    let request = Request::builder()
        .uri(format!("/api/v1/jobs/{job}"))
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access))
        .body(Body::empty());
    let report = env.send(request.expect("request")).await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.body);
    assert_eq!(report.body["status"], "succeeded");
    (job, report.body)
}

fn counts(report: &Value) -> [i64; 3] {
    ["created", "updated", "failed"].map(|key| report[key].as_i64().expect(key))
}

/// Galat sebagai `(baris, field, kode, batasan)`.
fn errors(report: &Value) -> Vec<(i64, &str, &str, Option<&str>)> {
    report["errors"]
        .as_array()
        .expect("errors")
        .iter()
        .map(|e| {
            (
                e["row"].as_i64().expect("row"),
                e["field"].as_str().expect("field"),
                e["code"].as_str().expect("code"),
                e["constraint"].as_str(),
            )
        })
        .collect()
}

async fn text(env: &Env, query: &str) -> String {
    sqlx::query_scalar(sqlx::AssertSqlSafe(query.to_owned()))
        .fetch_one(&mut env.superuser().await)
        .await
        .expect("kueri")
}

#[tokio::test]
async fn akun_dibuat_diperbarui_dan_baris_gagal_dilaporkan() {
    let (env, admin) = prepared().await;
    let lama = account(&env, &admin, "lama", "guru").await;
    let tetap = account(&env, &admin, "tetap", "guru").await;
    account(&env, &admin, "terhapus", "guru").await;
    sql(
        &env,
        format!(
            "UPDATE staff_profiles SET deleted_at = now()
              WHERE tenant_id = '{A}' AND user_id = (SELECT id FROM users
                    WHERE tenant_id = '{A}' AND username = 'terhapus');
             UPDATE users SET status = 'inactive'
              WHERE tenant_id = '{A}' AND username = 'terhapus';
             INSERT INTO users (tenant_id, id, username, password_hash, role)
                 VALUES ('{A}', gen_random_uuid(), 'siswa.impor', 'x', 'siswa'),
                        ('{B}', gen_random_uuid(), 'baru', 'x', 'guru')"
        ),
    )
    .await;
    let old = try_login(&env, "lama", PASSWORD).await.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned();
    let kept = try_login(&env, "tetap", PASSWORD).await.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned();

    let (job, report) = import(
        &env,
        &admin,
        &[
            &[" baru ", "Guru Baru", "Guru", "sandi-guru-baru"],
            &["LAMA", "Nama Diganti", "guru", "sandi-guru-lama"],
            &["tetap", "Nama Tetap", "", ""],
            &["tanpa.sandi", "Tanpa Sandi", "guru", ""],
            &["siswa.impor", "Siswa", "guru", "sandi-ditolak-1"],
            &["terhapus", "Terhapus", "guru", "sandi-ditolak-2"],
            &["Baru", "Ganda", "guru", "sandi-ditolak-3"],
            &["pindah", "", "kepala", "123"],
        ],
    )
    .await;
    assert_eq!(report["kind"], "import_staff");
    assert_eq!(counts(&report), [1, 2, 5]);
    assert_eq!(
        errors(&report),
        [
            (5, "password", "required", None),
            (6, "username", "role_conflict", None),
            (7, "username", "taken", None),
            (8, "username", "duplicate_in_file", None),
            (9, "nama", "required", None),
            (9, "peran", "invalid", None),
            (9, "password", "invalid", None),
        ]
    );

    // Akun baru langsung bisa masuk; username sama di tenant lain tidak tersentuh.
    let fresh = try_login(&env, "baru", "sandi-guru-baru").await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.body);
    let other =
        format!("SELECT password_hash FROM users WHERE tenant_id = '{B}' AND username = 'baru'");
    assert_eq!(text(&env, &other).await, "x");

    // Password diganti: sesi lama dicabut. Password kosong: sesi dan password tetap.
    assert_eq!(me(&env, &old).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        try_login(&env, "lama", PASSWORD).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        try_login(&env, "lama", "sandi-guru-lama").await.status,
        StatusCode::OK
    );
    assert_eq!(me(&env, &kept).await, StatusCode::OK);
    for (id, name) in [(&lama, "Nama Diganti"), (&tetap, "Nama Tetap")] {
        let query = format!("SELECT name FROM staff_profiles WHERE user_id = '{id}'");
        assert_eq!(text(&env, &query).await, name);
    }

    // Audit per akun menunjuk job; password tidak tersimpan di mana pun, berkas dihapus.
    let query = format!(
        "SELECT string_agg(action, ',' ORDER BY action) FROM audit_logs
          WHERE tenant_id = '{A}' AND details ->> 'import_job_id' = '{job}'"
    );
    assert_eq!(
        text(&env, &query).await,
        "user:create,user:update,user:update"
    );
    let query = format!(
        "SELECT concat((SELECT string_agg(details::text, '') FROM audit_logs),
                       (SELECT row_to_json(r)::text FROM job_runs r WHERE id = '{job}'),
                       (SELECT row_to_json(j)::text FROM jobs j WHERE id = '{job}'))"
    );
    let stored = text(&env, &query).await;
    assert!(!stored.contains("sandi-"), "{stored}");
    let objects = crate::media::bucket(&env).await.0;
    assert!(objects.iter().all(|key| !key.contains(&job)), "{objects:?}");
}

#[tokio::test]
async fn peran_dan_akun_terkunci_tidak_dapat_diubah_lewat_import() {
    let (env, admin) = prepared().await;
    let staf = account(&env, &admin, "tata.usaha", "guru").await;
    custom_role(&env, "tata_usaha", &["users:view", "users:manage"], &staf).await;
    let clerk = login(&env, &staf, "tata.usaha").await;
    account(&env, &admin, "operator.a", "operator").await;
    account(&env, &admin, "guru.a", "guru").await;

    let rows: &[&[&str]] = &[
        &["admin.baru", "Admin Baru", "Admin Sekolah", "sandi-admin-1"],
        &["operator.a", "Diambil Alih", "", "sandi-ambil-alih"],
        &["guru.a", "Guru A", "proktor", ""],
        &["guru.b", "Guru B", "guru", "sandi-guru-b"],
    ];
    let (_, report) = import(&env, &clerk, rows).await;
    assert_eq!(counts(&report), [1, 0, 3]);
    assert_eq!(
        errors(&report),
        [
            (2, "peran", "forbidden", None),
            (3, "username", "forbidden", None),
            (4, "peran", "role_change_not_allowed", None),
        ]
    );
    // Akun terkunci tidak berubah.
    assert_eq!(
        try_login(&env, "operator.a", PASSWORD).await.status,
        StatusCode::OK
    );

    // Pemegang access:manage boleh keduanya, tetapi peran akun lama tetap tidak berubah.
    let (_, report) = import(&env, &admin, rows).await;
    assert_eq!(counts(&report), [1, 2, 1]);
    assert_eq!(
        errors(&report),
        [(4, "peran", "role_change_not_allowed", None)]
    );
    let query = format!("SELECT role FROM users WHERE tenant_id = '{A}' AND username = 'guru.a'");
    assert_eq!(text(&env, &query).await, "guru");
}

#[tokio::test]
async fn kardinalitas_dicek_ulang_per_baris_dan_kunci_idempoten_tidak_membuat_job_kedua() {
    let (env, admin) = prepared().await;
    // Seed sudah punya satu proktor aktif.
    sql(
        &env,
        format!(
            "INSERT INTO role_cardinality (tenant_id, role_id, min_active, max_active)
                 SELECT tenant_id, id, 0, 2 FROM roles
                  WHERE tenant_id = '{A}' AND key = 'proktor'
             ON CONFLICT (tenant_id, role_id) DO UPDATE SET max_active = 2"
        ),
    )
    .await;
    let rows: &[&[&str]] = &[
        &["proktor.1", "Proktor 1", "proktor", "sandi-proktor-1"],
        &["proktor.2", "Proktor 2", "proktor", "sandi-proktor-2"],
        &["guru.c", "Guru C", "guru", "sandi-guru-c"],
    ];
    let (_, report) = import(&env, &admin, rows).await;
    assert_eq!(counts(&report), [2, 0, 1]);
    assert_eq!(
        errors(&report),
        [(
            3,
            "peran",
            "constraint_violation",
            Some("cardinality_max_active")
        )]
    );
    // Baris yang ditolak tidak meninggalkan akun.
    let query = format!(
        "SELECT count(*)::text FROM users WHERE tenant_id = '{A}' AND username = 'proktor.2'"
    );
    assert_eq!(text(&env, &query).await, "0");

    let key = Uuid::new_v4().to_string();
    let first = upload(&env, &admin, &key, &rows[2..]).await;
    let again = upload(&env, &admin, &key, &rows[2..]).await;
    assert_eq!(first.status, StatusCode::ACCEPTED, "{}", first.body);
    assert_eq!(first.body, again.body);
    let other = upload(&env, &admin, &key, &rows[..1]).await;
    assert_eq!(other.status, StatusCode::CONFLICT, "{}", other.body);
    assert_eq!(other.body["code"], json!("idempotency_conflict"));
}
