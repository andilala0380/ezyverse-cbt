//! F0-10: `LocalPasswordProvider` dan `PgLoginAttempts` dengan PostgreSQL 18 asli (peran `ezcbt_app`
//! dengan RLS) lewat testcontainers. Tenant dari seed dev; pengguna, password, dan hash sintetis.
//! Alur login/refresh/logout lengkap diuji di `bins/ezcbt-api/tests/e2e/auth.rs`.

use application::ports::identity::IdentityProvider;
use domain::identity::{UserRole, UserStatus};
use domain::tenant::TenantId;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{LocalPasswordProvider, PgLoginAttempts, connect_pool};
use shared::config::PasswordHashConfig;
use sqlx::{Connection, PgConnection, PgPool};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001));

struct Db {
    _container: ContainerAsync<GenericImage>,
    base: String,
}

impl Db {
    fn url(&self, user: &str) -> String {
        format!("postgres://{user}:uji-{user}@{}/ezcbt", self.base)
    }

    async fn superuser(&self) -> PgConnection {
        PgConnection::connect(&self.url("postgres"))
            .await
            .expect("superuser")
    }

    async fn app(&self) -> PgPool {
        connect_pool(&self.url("ezcbt_app"), 2, 0)
            .await
            .expect("pool app")
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut self.superuser().await)
            .await
            .expect("sql");
    }

    /// Nilai teks baris pertama; `None` bila tidak ada baris atau nilainya NULL.
    async fn text(&self, sql: &'static str) -> Option<String> {
        sqlx::query_scalar::<_, Option<String>>(sql)
            .fetch_optional(&mut self.superuser().await)
            .await
            .expect("query")
            .flatten()
    }
}

async fn postgres() -> Db {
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
    let db = Db {
        _container: container,
        base: format!("{host}:{port}"),
    };
    db.exec(BOOTSTRAP_SQL).await;
    db.exec(
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
    )
    .await;
    let migrator = connect_pool(&db.url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    db.exec(SEED_TENANTS).await;
    db
}

async fn hasher() -> PasswordHasher {
    PasswordHasher::new(&PasswordHashConfig {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
        max_concurrent: 2,
    })
    .await
    .expect("hasher")
}

#[tokio::test]
async fn bcrypt_v16_dihash_ulang_ke_argon2id_saat_login_berhasil() {
    let db = postgres().await;
    // Hash bcrypt sintetis berbiaya rendah, berawalan $2y$ seperti keluaran PHP v1.6.
    let bcrypt = bcrypt::hash_with_salt("rahasia-uji", 4, *b"garam-sintetis-1")
        .expect("bcrypt")
        .format_for_version(bcrypt::Version::TwoY);
    db.exec(&format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
           ('{A}', gen_random_uuid(), 'siswa-lama', '{bcrypt}', 'siswa'),
           ('{A}', gen_random_uuid(), 'tanpa-password', NULL, 'siswa');"
    ))
    .await;
    let provider = LocalPasswordProvider::new(db.app().await, hasher().await);
    let stored = || db.text("SELECT password_hash FROM users WHERE username = 'siswa-lama'");

    // Password salah dan pengguna di tenant lain: tidak cocok, hash tidak berubah.
    for (tenant, password) in [(A, "salah"), (B, "rahasia-uji")] {
        let found = provider
            .verify(tenant, "siswa-lama", password)
            .await
            .expect("verify");
        assert_eq!(found, None);
    }
    assert_eq!(stored().await.as_deref(), Some(bcrypt.as_str()));
    for username in ["tanpa-password", "tidak-ada"] {
        let found = provider
            .verify(A, username, "apa-saja")
            .await
            .expect("verify");
        assert_eq!(found, None, "{username}");
    }

    let account = provider
        .verify(A, "siswa-lama", "rahasia-uji")
        .await
        .expect("verify")
        .expect("cocok");
    assert_eq!(account.username, "siswa-lama");
    assert_eq!(account.role, UserRole::Siswa);
    assert_eq!(account.status, UserStatus::Active);
    let rehashed = stored().await.expect("hash");
    assert!(rehashed.starts_with("$argon2id$"), "{rehashed}");

    // Login berikutnya memakai hash argon2id dan tidak mengubahnya lagi.
    provider
        .verify(A, "siswa-lama", "rahasia-uji")
        .await
        .expect("verify")
        .expect("cocok");
    assert_eq!(stored().await, Some(rehashed));
}

#[tokio::test]
async fn login_attempts_mengunci_pada_kegagalan_kelima_dalam_jendela() {
    let db = postgres().await;
    let attempts = PgLoginAttempts::new(db.app().await);
    let failures = || {
        db.text(
            "SELECT failures::text || '|' || (locked_until IS NOT NULL)::text
             FROM login_attempts WHERE tenant_id = '0193a000-0000-7000-8000-00000000a001'
               AND username = 'siswa-a'",
        )
    };

    for _ in 0..4 {
        attempts.record_failure(A, "siswa-a").await.expect("gagal");
    }
    assert_eq!(failures().await.as_deref(), Some("4|false"));
    assert!(!attempts.is_locked(A, "siswa-a").await.expect("cek"));

    // Kegagalan pertama sudah lewat 15 menit: hitungan mulai lagi dari 1.
    db.exec("UPDATE login_attempts SET first_failed_at = now() - interval '16 minutes'")
        .await;
    attempts.record_failure(A, "siswa-a").await.expect("gagal");
    assert_eq!(failures().await.as_deref(), Some("1|false"));

    for _ in 0..4 {
        attempts.record_failure(A, "siswa-a").await.expect("gagal");
    }
    assert_eq!(failures().await.as_deref(), Some("5|true"));
    assert!(attempts.is_locked(A, "siswa-a").await.expect("cek"));
    assert!(
        !attempts.is_locked(B, "siswa-a").await.expect("cek"),
        "per tenant"
    );

    // Kunci berakhir setelah 15 menit.
    db.exec("UPDATE login_attempts SET locked_until = now() - interval '1 second'")
        .await;
    assert!(!attempts.is_locked(A, "siswa-a").await.expect("cek"));

    attempts.clear(A, "siswa-a").await.expect("hapus");
    assert_eq!(failures().await, None);
}
