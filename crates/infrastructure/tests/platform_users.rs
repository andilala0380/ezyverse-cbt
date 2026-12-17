//! F0-18: `PgPlatformUsers` (migrasi 0011) dengan PostgreSQL 18 asli lewat testcontainers (butuh
//! Docker): minimal 2 Super Admin aktif (Q-103, Q-059), penguncian login (Q-099), dan rotasi sesi
//! platform. Data dan password sintetis.

use std::time::Duration;

use application::platform::PlatformUsers;
use application::ports::audit::PlatformAuditEntry;
use application::ports::platform::{
    ChangeUserOutcome, LoginLimits, PlatformUserStore, RotateOutcome,
};
use domain::audit::AuditAction;
use domain::platform::{PlatformRole, PlatformSessionId, PlatformUserId, PlatformUserStatus};
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::PgPlatformUsers;
use shared::config::PasswordHashConfig;
use shared::error::AppError;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
const LOGIN_ROLES: [&str; 2] = ["ezcbt_migrator", "ezcbt_platform"];
const PASSWORD: &str = "kata-sandi-uji-platform";
const LIMITS: LoginLimits = LoginLimits {
    max_failures: 5,
    window: Duration::from_secs(900),
    lock: Duration::from_secs(900),
};
const TTL: Duration = Duration::from_secs(3_600);

struct Db {
    _container: ContainerAsync<GenericImage>,
    base: String,
}

impl Db {
    fn url(&self, user: &str) -> String {
        format!("postgres://{user}:uji-{user}@{}/ezcbt", self.base)
    }

    async fn su(&self) -> PgConnection {
        PgConnection::connect(&self.url("postgres"))
            .await
            .expect("superuser")
    }

    async fn pool(&self, user: &str) -> PgPool {
        PgPoolOptions::new()
            .max_connections(2)
            .connect(&self.url(user))
            .await
            .expect("pool")
    }

    async fn count(&self, sql: &'static str, bind: &str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(bind)
            .fetch_one(&mut self.su().await)
            .await
            .expect("hitung")
    }
}

async fn setup() -> Db {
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
    let mut su = db.su().await;
    sqlx::raw_sql(BOOTSTRAP_SQL)
        .execute(&mut su)
        .await
        .expect("bootstrap");
    for role in LOGIN_ROLES {
        // Nama role konstanta di atas, password sintetis: aman dirangkai.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER ROLE {role} PASSWORD 'uji-{role}'"
        )))
        .execute(&mut su)
        .await
        .expect("password");
    }
    MIGRATOR
        .run(&db.pool("ezcbt_migrator").await)
        .await
        .expect("migrasi");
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

fn audit(action: AuditAction) -> PlatformAuditEntry {
    PlatformAuditEntry {
        actor_platform_user_id: None,
        tenant_id: None,
        impersonation_session_id: None,
        action,
        resource_type: None,
        resource_id: None,
        details: serde_json::Map::new(),
        ip: None,
    }
}

fn constraint(error: &AppError) -> Option<&str> {
    match error {
        AppError::Conflict { details, .. } => details["constraint"].as_str(),
        _ => None,
    }
}

#[tokio::test]
async fn super_admin_aktif_tidak_kurang_dari_dua() {
    let db = setup().await;
    let users = PlatformUsers::new(
        PgPlatformUsers::new(db.pool("ezcbt_platform").await),
        hasher().await,
    );
    for name in ["ops-1", "ops-2"] {
        users
            .add(name, PASSWORD.to_owned(), PlatformRole::SuperAdmin)
            .await
            .expect("tambah");
    }
    users
        .add("ops-support", PASSWORD.to_owned(), PlatformRole::Support)
        .await
        .expect("tambah support");

    let error = users.deactivate("ops-1").await.expect_err("tinggal satu");
    assert_eq!(
        constraint(&error),
        Some("cardinality_min_active"),
        "{error:?}"
    );
    let error = users
        .set_role("ops-2", PlatformRole::Support)
        .await
        .expect_err("tinggal satu");
    assert_eq!(
        constraint(&error),
        Some("cardinality_min_active"),
        "{error:?}"
    );

    // Support dinaikkan dulu; setelah itu salah satu Super Admin boleh dinonaktifkan.
    assert_eq!(
        users
            .set_role("ops-support", PlatformRole::SuperAdmin)
            .await
            .expect("naik"),
        ChangeUserOutcome::Changed
    );
    assert_eq!(
        users
            .set_role("ops-support", PlatformRole::SuperAdmin)
            .await
            .expect("sama"),
        ChangeUserOutcome::Unchanged
    );
    assert_eq!(
        users.deactivate("ops-1").await.expect("nonaktif"),
        ChangeUserOutcome::Changed
    );
    let error = users.deactivate("ops-2").await.expect_err("tinggal satu");
    assert_eq!(
        constraint(&error),
        Some("cardinality_min_active"),
        "{error:?}"
    );

    let error = users
        .add("ops-2", PASSWORD.to_owned(), PlatformRole::Support)
        .await
        .expect_err("ganda");
    assert!(matches!(error, AppError::Validation { .. }), "{error:?}");
    let error = users.deactivate("tidak-ada").await.expect_err("tidak ada");
    assert!(matches!(error, AppError::NotFound { .. }), "{error:?}");

    let audited = db
        .count(
            "SELECT count(*) FROM platform_audit_logs WHERE resource_type = $1",
            "platform_user",
        )
        .await;
    // 3 tambah, 1 naik peran, 1 nonaktif; penolakan dan perubahan kosong tidak dicatat.
    assert_eq!(audited, 5);
    let hashes = db
        .count(
            "SELECT count(*) FROM platform_users WHERE password_hash LIKE $1",
            "$argon2id$%",
        )
        .await;
    assert_eq!(hashes, 3);
}

#[tokio::test]
async fn login_gagal_mengunci_dan_sesi_berotasi() {
    let db = setup().await;
    let pool = db.pool("ezcbt_platform").await;
    let users = PlatformUsers::new(PgPlatformUsers::new(pool.clone()), hasher().await);
    let id = users
        .add("ops-1", PASSWORD.to_owned(), PlatformRole::SuperAdmin)
        .await
        .expect("tambah");
    users
        .add("ops-2", PASSWORD.to_owned(), PlatformRole::SuperAdmin)
        .await
        .expect("tambah");
    let store = PgPlatformUsers::new(pool);
    let locked = || async {
        sqlx::query_scalar::<_, bool>(
            "SELECT coalesce(locked_until > now(), false) FROM platform_users WHERE id = $1",
        )
        .bind(id.as_uuid())
        .fetch_one(&mut db.su().await)
        .await
        .expect("kunci")
    };
    for attempt in 1..=5 {
        assert!(!locked().await, "terkunci sebelum gagal ke-{attempt}");
        store
            .record_login_failure(id, LIMITS, &audit(AuditAction::AuthLoginFailed))
            .await
            .expect("gagal login");
    }
    assert!(locked().await);

    // Login berhasil membersihkan hitungan; refresh lama yang dipakai lagi mencabut sesi.
    let session = PlatformSessionId::from_uuid(Uuid::now_v7());
    store
        .create_session(session, id, "hash-1", TTL, &audit(AuditAction::AuthLogin))
        .await
        .expect("sesi");
    let owner = store
        .active_session(session)
        .await
        .expect("aktif")
        .expect("ada");
    assert_eq!((owner.id, owner.status), (id, PlatformUserStatus::Active));
    assert!(matches!(
        store
            .rotate_session(session, "hash-1", "hash-2", TTL)
            .await
            .expect("rotasi"),
        RotateOutcome::Rotated(_)
    ));
    assert_eq!(
        store
            .rotate_session(session, "hash-1", "hash-3", TTL)
            .await
            .expect("pakai ulang"),
        RotateOutcome::Revoked
    );
    assert_eq!(
        store
            .rotate_session(session, "hash-2", "hash-3", TTL)
            .await
            .expect("sudah dicabut"),
        RotateOutcome::Dead
    );
    assert!(
        store
            .active_session(session)
            .await
            .expect("dicabut")
            .is_none()
    );

    // Menonaktifkan akun mencabut sesinya.
    users
        .add("ops-3", PASSWORD.to_owned(), PlatformRole::SuperAdmin)
        .await
        .expect("tambah");
    let other = PlatformSessionId::from_uuid(Uuid::now_v7());
    store
        .create_session(other, id, "hash-9", TTL, &audit(AuditAction::AuthLogin))
        .await
        .expect("sesi");
    users.deactivate("ops-1").await.expect("nonaktif");
    assert!(store.active_session(other).await.expect("cek").is_none());
    assert!(
        store
            .user(PlatformUserId::from_uuid(Uuid::now_v7()))
            .await
            .expect("cari")
            .is_none()
    );
}
