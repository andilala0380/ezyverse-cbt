//! F0-24: `dev-password-hash` hanya di development, dan `dev/e2e/users.sql` membuat akun E2E yang
//! aman dijalankan ulang. F1-13.3: begitu juga data ujian `dev/e2e/exam.sql`. PostgreSQL asli lewat
//! testcontainers; password sintetis.

use infrastructure::password::{PasswordHasher, Verification};
use migrator::dev_users::{DevUsersError, dev_password_hash};
use shared::config::{Environment, PasswordHashConfig};
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};

const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
const E2E_USERS: &str = include_str!("../../../dev/e2e/users.sql");
const E2E_EXAM: &str = include_str!("../../../dev/e2e/exam.sql");
const PASSWORD: &str = "uji-password-dev";

fn config() -> PasswordHashConfig {
    PasswordHashConfig {
        memory_kib: 1024,
        iterations: 1,
        parallelism: 1,
        max_concurrent: 1,
    }
}

#[tokio::test]
async fn hash_ditolak_di_luar_development() {
    for env in [Environment::Staging, Environment::Production] {
        let result = dev_password_hash(env, Some(PASSWORD.to_owned()), &config()).await;
        assert!(matches!(result, Err(DevUsersError::NotDevelopment)));
    }
}

#[tokio::test]
async fn hash_butuh_password() {
    for password in [None, Some(String::new())] {
        let result = dev_password_hash(Environment::Development, password, &config()).await;
        assert!(matches!(result, Err(DevUsersError::MissingPassword)));
    }
}

#[tokio::test]
async fn hash_cocok_dengan_password() {
    let hash = dev_password_hash(
        Environment::Development,
        Some(PASSWORD.to_owned()),
        &config(),
    )
    .await
    .expect("hash");
    assert!(hash.starts_with("$argon2id$"));
    assert!(!hash.contains(PASSWORD));
    let hasher = PasswordHasher::new(&config()).await.expect("hasher");
    let verdict = hasher
        .verify(PASSWORD.to_owned(), Some(hash))
        .await
        .expect("verifikasi");
    assert!(matches!(verdict, Verification::Match));
}

async fn database() -> (ContainerAsync<GenericImage>, PgConnection) {
    let container = GenericImage::new("postgres", "18.7")
        .with_exposed_port(5432.tcp())
        .with_wait_for(WaitFor::message_on_stderr(
            "database system is ready to accept connections",
        ))
        .with_wait_for(WaitFor::message_on_stdout(
            "database system is ready to accept connections",
        ))
        .with_env_var("POSTGRES_PASSWORD", "uji-postgres")
        .with_env_var("POSTGRES_DB", "ezcbt")
        .start()
        .await
        .expect("kontainer postgres");
    let host = container.get_host().await.expect("host");
    let port = container.get_host_port_ipv4(5432).await.expect("port");
    let base = format!("{host}:{port}");
    let mut su = PgConnection::connect(&format!("postgres://postgres:uji-postgres@{base}/ezcbt"))
        .await
        .expect("koneksi superuser");
    sqlx::raw_sql(migrator::BOOTSTRAP_SQL)
        .execute(&mut su)
        .await
        .expect("bootstrap");
    sqlx::raw_sql("ALTER ROLE ezcbt_migrator PASSWORD 'uji-migrator'")
        .execute(&mut su)
        .await
        .expect("password");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&format!(
            "postgres://ezcbt_migrator:uji-migrator@{base}/ezcbt"
        ))
        .await
        .expect("pool migrator");
    migrator::run_migrations(&pool).await.expect("migrasi");
    migrator::catalog::sync_permissions(&pool)
        .await
        .expect("katalog izin");
    sqlx::raw_sql(SEED_TENANTS)
        .execute(&mut su)
        .await
        .expect("seed tenant");
    (container, su)
}

/// Isi `dev/e2e/users.sql` dengan variabel psql `:'hash'` diganti literal, seperti psql `-v hash=…`.
fn users_sql(hash: &str) -> String {
    E2E_USERS.replace(":'hash'", &format!("'{hash}'"))
}

#[tokio::test]
async fn akun_e2e_dibuat_dan_aman_diulang() {
    let (_container, mut su) = database().await;
    let first = dev_password_hash(
        Environment::Development,
        Some(PASSWORD.to_owned()),
        &config(),
    )
    .await
    .expect("hash");
    let second = dev_password_hash(Environment::Development, Some("lain".to_owned()), &config())
        .await
        .expect("hash");
    for hash in [&first, &second] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(users_sql(hash)))
            .execute(&mut su)
            .await
            .expect("akun e2e");
        sqlx::raw_sql(E2E_EXAM)
            .execute(&mut su)
            .await
            .expect("data ujian e2e");
    }

    let users: Vec<(String, String, String)> =
        sqlx::query_as("SELECT username, role, password_hash FROM users ORDER BY username")
            .fetch_all(&mut su)
            .await
            .expect("baca pengguna");
    let names: Vec<_> = users
        .iter()
        .map(|(u, r, _)| (u.as_str(), r.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("e2e-admin", "admin_sekolah"),
            ("e2e-guru", "guru"),
            ("e2e-pengawas", "pengawas"),
            ("e2e-siswa", "siswa"),
            ("e2e-siswa-b", "siswa"),
            ("e2e-staf", "guru")
        ]
    );
    // Menjalankan ulang memperbarui password.
    assert!(users.iter().all(|(_, _, hash)| hash == &second));

    let assignments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_role_assignments a JOIN users u
             ON u.tenant_id = a.tenant_id AND u.id = a.user_id
         WHERE u.username = 'e2e-staf'",
    )
    .fetch_one(&mut su)
    .await
    .expect("baca penugasan");
    assert_eq!(assignments, 2);
    let dsd: Vec<(i64, i32)> = sqlx::query_as(
        "SELECT cardinality(role_ids)::bigint, max_count FROM sod_constraints WHERE kind = 'dsd'",
    )
    .fetch_all(&mut su)
    .await
    .expect("baca DSD");
    assert_eq!(dsd, [(2, 1)]);

    // Satu siswa berkelas untuk `e2e-siswa`, dan dua paket milik `e2e-admin` yang setiap soalnya
    // berisi empat pilihan: 10 soal berkunci, serta dua soal yang salah satunya tanpa kunci.
    let student: (String, String) = sqlx::query_as(
        "SELECT u.username, c.class_code FROM students s
             JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
             JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id",
    )
    .fetch_one(&mut su)
    .await
    .expect("baca siswa");
    assert_eq!(student, ("e2e-siswa".to_owned(), "XII-E2E".to_owned()));
    let questions: Vec<(String, String, i64, i64)> = sqlx::query_as(
        "SELECT u.username, p.code, count(o.id), count(o.id) FILTER (WHERE o.is_correct)
         FROM questions q
             JOIN question_packages p ON p.tenant_id = q.tenant_id AND p.id = q.package_id
             JOIN users u ON u.tenant_id = p.tenant_id AND u.id = p.owner_id
             JOIN question_options o ON o.tenant_id = q.tenant_id AND o.question_id = q.id
         GROUP BY q.id, q.sort_order, u.username, p.code
         ORDER BY p.code DESC, q.sort_order",
    )
    .fetch_all(&mut su)
    .await
    .expect("baca soal");
    let owned = |code: &str, keys| ("e2e-admin".to_owned(), code.to_owned(), 4, keys);
    let mut expected = vec![owned("E2E-XII-E2E-001", 1); 10];
    expected.extend([owned("E2E-XI-E2E-001", 1), owned("E2E-XI-E2E-001", 0)]);
    assert_eq!(questions, expected);
}
