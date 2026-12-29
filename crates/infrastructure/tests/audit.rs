//! F0-22: `audit_logs`, `login_logs`, dan `platform_audit_logs` dengan PostgreSQL 18 asli lewat
//! testcontainers (peran `ezcbt_app` dengan RLS, `ezcbt_platform`). Tenant dari seed dev; pengguna
//! dan alamat IP sintetis (RFC 5737).

use std::net::IpAddr;
use std::time::Duration;

use application::ports::audit::{AuditEntry, AuditLog, PlatformAuditEntry, PlatformAuditLog};
use application::ports::identity::{
    ClientInfo, LoginLogs, LoginRecord, NewSession, PortError, SessionAdmission, SessionStore,
};
use domain::audit::{Actor, AuditAction, LoginOutcome};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use infrastructure::postgres::{PgAuditLog, PgPlatformAuditLog, PgSessionStore, connect_pool};
use sqlx::{Connection, PgConnection, PgPool};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const IP: &str = "203.0.113.7";

struct Db {
    _container: ContainerAsync<GenericImage>,
    base: String,
}

impl Db {
    fn url(&self, user: &str) -> String {
        format!("postgres://{user}:uji-{user}@{}/ezcbt", self.base)
    }

    async fn connect(&self, user: &str) -> PgConnection {
        PgConnection::connect(&self.url(user))
            .await
            .expect("koneksi")
    }

    async fn pool(&self, user: &str) -> PgPool {
        connect_pool(&self.url(user), 2, 0).await.expect("pool")
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut self.connect("postgres").await)
            .await
            .expect("sql");
    }

    /// Baris kueri superuser sebagai teks, satu string per baris.
    async fn rows(&self, sql: &'static str) -> Vec<String> {
        sqlx::query_scalar::<_, String>(sql)
            .fetch_all(&mut self.connect("postgres").await)
            .await
            .expect("query")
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
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';
         ALTER ROLE ezcbt_platform PASSWORD 'uji-ezcbt_platform';",
    )
    .await;
    let migrator = connect_pool(&db.url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    db.exec(SEED_TENANTS).await;
    db
}

/// Pengguna sintetis tanpa password; mengembalikan ID-nya.
async fn add_user(db: &Db, username: &str, role: &str) -> UserId {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ($1, gen_random_uuid(), $2, NULL, $3) RETURNING id",
    )
    .bind(A.as_uuid())
    .bind(username)
    .bind(role)
    .fetch_one(&mut db.connect("postgres").await)
    .await
    .expect("tambah pengguna");
    UserId::from_uuid(id)
}

fn ip() -> Option<IpAddr> {
    IP.parse().ok()
}

fn client() -> ClientInfo {
    ClientInfo {
        ip: ip(),
        user_agent: Some("UA-uji".to_owned()),
    }
}

fn new_session(user: UserId, audit: Option<AuditEntry>) -> NewSession {
    NewSession {
        id: SessionId::from_uuid(Uuid::now_v7()),
        user_id: user,
        refresh_hash: "hash-sintetis".to_owned(),
        device_id: Some("perangkat-uji".to_owned()),
        device_label: Some("Chrome · Android".to_owned()),
        ttl: Duration::from_secs(60),
        client: client(),
        audit,
    }
}

const LOGIN_LOGS: &str = "SELECT concat_ws('|', tableoid::regclass, user_id, session_id, outcome,
                                  host(ip), user_agent, device_id, device_label)
                          FROM login_logs ORDER BY created_at, id";
const AUDIT_LOGS: &str = "SELECT concat_ws('|', tableoid::regclass, actor_kind, actor_id, action,
                                  resource_type, resource_id, details, host(ip))
                          FROM audit_logs ORDER BY created_at, id";

/// Partisi bulan berjalan dari tabel `parent`, misalnya `login_logs_p202612`.
async fn current_partition(db: &Db, parent: &str) -> String {
    sqlx::query_scalar("SELECT $1 || '_p' || to_char(now() AT TIME ZONE 'UTC', 'YYYYMM')")
        .bind(parent)
        .fetch_one(&mut db.connect("postgres").await)
        .await
        .expect("nama partisi")
}

#[tokio::test]
async fn login_berhasil_dicatat_bersama_sesi_di_partisi_bulan_berjalan() {
    let db = postgres().await;
    let store = PgSessionStore::new(db.pool("ezcbt_app").await);
    let staff = add_user(&db, "operator-a", "operator").await;
    let student = add_user(&db, "siswa-a", "siswa").await;

    let audit = AuditEntry::new(Actor::User(staff), AuditAction::AuthLogin, ip());
    let staff_session = new_session(staff, Some(audit));
    store.create(A, &staff_session).await.expect("sesi staf");
    let student_session = new_session(student, None);
    store
        .create_exclusive(A, &student_session, |_| async {
            Ok::<_, PortError>((SessionAdmission::Enter { used: None }, ()))
        })
        .await
        .expect("sesi siswa");

    let logs = current_partition(&db, "login_logs").await;
    assert_eq!(
        db.rows(LOGIN_LOGS).await,
        vec![
            format!(
                "{logs}|{staff}|{}|success|{IP}|UA-uji|perangkat-uji|Chrome · Android",
                staff_session.id
            ),
            format!(
                "{logs}|{student}|{}|success|{IP}|UA-uji|perangkat-uji|Chrome · Android",
                student_session.id
            ),
        ]
    );
    let audits = current_partition(&db, "audit_logs").await;
    assert_eq!(
        db.rows(AUDIT_LOGS).await,
        vec![format!("{audits}|user|{staff}|auth:login|{{}}|{IP}")]
    );
}

#[tokio::test]
async fn sesi_yang_ditolak_tidak_meninggalkan_catatan_berhasil() {
    let db = postgres().await;
    let store = PgSessionStore::new(db.pool("ezcbt_app").await);
    let student = add_user(&db, "siswa-a", "siswa").await;

    let rejected = store
        .create_exclusive(A, &new_session(student, None), |_| async {
            Err::<(SessionAdmission, ()), PortError>(PortError::new("ditolak"))
        })
        .await;
    assert!(rejected.is_err());
    assert!(db.rows(LOGIN_LOGS).await.is_empty());

    // Penolakan dicatat lewat LoginLogs, tanpa sesi; setiap kode perangkat diterima database.
    let outcomes = [
        LoginOutcome::AccountInUse,
        LoginOutcome::DeviceApprovalPending,
        LoginOutcome::LoginResetPending,
        LoginOutcome::LoginResetUnavailable,
        LoginOutcome::DeviceRequestRejected,
    ];
    for outcome in outcomes {
        let record = LoginRecord {
            user_id: student,
            session_id: None,
            outcome,
            client: client(),
            device_id: Some("perangkat-uji".to_owned()),
            device_label: None,
        };
        store.record_failure(A, &record).await;
    }
    let logs = current_partition(&db, "login_logs").await;
    assert_eq!(
        db.rows(LOGIN_LOGS).await,
        outcomes.map(|outcome| format!(
            "{logs}|{student}|{}|{IP}|UA-uji|perangkat-uji",
            outcome.as_str()
        ))
    );
}

#[tokio::test]
async fn audit_log_menyimpan_sumber_daya_dan_detail() {
    let db = postgres().await;
    let audit = PgAuditLog::new(db.pool("ezcbt_app").await);
    let staff = add_user(&db, "operator-a", "operator").await;

    let mut entry = AuditEntry::new(Actor::User(staff), AuditAction::AuthLogin, None);
    entry.resource_type = Some("session".to_owned());
    entry.resource_id = Some("s-1".to_owned());
    entry.details.insert("jumlah".to_owned(), 3.into());
    audit.record(A, &entry).await.expect("audit pengguna");
    audit
        .record(
            A,
            &AuditEntry::new(Actor::System, AuditAction::AuthLogin, None),
        )
        .await
        .expect("audit sistem");

    let audits = current_partition(&db, "audit_logs").await;
    assert_eq!(
        db.rows(AUDIT_LOGS).await,
        vec![
            format!("{audits}|user|{staff}|auth:login|session|s-1|{{\"jumlah\": 3}}"),
            format!("{audits}|system|auth:login|{{}}"),
        ]
    );
}

#[tokio::test]
async fn platform_audit_log_hanya_untuk_ezcbt_platform() {
    let db = postgres().await;
    let audit = PgPlatformAuditLog::new(db.pool("ezcbt_platform").await);
    let actor = Uuid::now_v7();
    // Pelaku harus pengguna platform yang ada (migrasi 0011).
    db.exec(&format!(
        "INSERT INTO platform_users (id, username, password_hash, role)
         VALUES ('{actor}', 'ops-audit', 'hash-sintetis', 'super_admin_platform')"
    ))
    .await;
    audit
        .record(&PlatformAuditEntry {
            actor_platform_user_id: Some(actor),
            tenant_id: Some(A),
            impersonation_session_id: None,
            action: AuditAction::AuthLogin,
            resource_type: None,
            resource_id: None,
            details: serde_json::Map::new(),
            ip: ip(),
        })
        .await
        .expect("audit platform");
    assert_eq!(
        db.rows(
            "SELECT concat_ws('|', actor_platform_user_id, tenant_id, action, details, host(ip))
             FROM platform_audit_logs"
        )
        .await,
        vec![format!("{actor}|{A}|auth:login|{{}}|{IP}")]
    );

    let denied = sqlx::query("SELECT count(*) FROM platform_audit_logs")
        .execute(&mut db.connect("ezcbt_app").await)
        .await;
    assert!(denied.is_err(), "ezcbt_app tidak membaca audit platform");
}

#[tokio::test]
async fn log_hanya_bisa_ditambah_dan_partisi_tidak_bisa_diakses_langsung() {
    let db = postgres().await;
    let store = PgSessionStore::new(db.pool("ezcbt_app").await);
    let staff = add_user(&db, "operator-a", "operator").await;
    let audit = AuditEntry::new(Actor::User(staff), AuditAction::AuthLogin, ip());
    store
        .create(A, &new_session(staff, Some(audit)))
        .await
        .expect("sesi");

    let logs = current_partition(&db, "login_logs").await;
    let audits = current_partition(&db, "audit_logs").await;
    let mut app = db.connect("ezcbt_app").await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "SELECT set_config('app.tenant_id', '{A}', false)"
    )))
    .execute(&mut app)
    .await
    .expect("konteks tenant");
    for sql in [
        "UPDATE audit_logs SET action = 'auth:x'".to_owned(),
        "DELETE FROM audit_logs".to_owned(),
        "UPDATE login_logs SET outcome = 'invalid_credentials'".to_owned(),
        "DELETE FROM login_logs".to_owned(),
        format!("SELECT count(*) FROM {logs}"),
        format!("SELECT count(*) FROM {audits}"),
    ] {
        let result = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(&mut app)
            .await;
        let denied = result
            .as_ref()
            .err()
            .and_then(|e| e.as_database_error())
            .and_then(|e| e.code())
            .is_some_and(|code| code == "42501");
        assert!(denied, "{sql}: {result:?}");
    }
    assert_eq!(db.rows(LOGIN_LOGS).await.len(), 1);
    assert_eq!(db.rows(AUDIT_LOGS).await.len(), 1);
}
