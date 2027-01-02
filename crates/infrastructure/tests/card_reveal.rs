//! F3-06.3: membuka password Kartu Login tidak meninggalkan password di log, pada tingkat log paling
//! rinci dan sebelum penyaringan `JsonLogLayer` (AGENT.md §8, BE §8.6), dengan PostgreSQL 18 asli.
//!
//! Harus menjadi satu-satunya tes di biner ini: subscriber log dipasang untuk seluruh proses.

use std::collections::BTreeMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex, PoisonError};

use application::ports::authz::{Action, Authorizer, EffectivePermissions, Principal, Resource};
use application::ports::students::CardCredentials as _;
use application::student_credentials::reveal::RevealCardPasswords;
use domain::identity::{SessionId, UserId};
use domain::student::{CardPassword, StudentId};
use domain::tenant::TenantId;
use infrastructure::crypto::KeyRing;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{PgCardCredentials, connect_pool};
use shared::config::{KekConfig, PasswordHashConfig, Secret};
use shared::error::AppError;
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{GenericImage, ImageExt};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const ANI: StudentId = StudentId::from_uuid(Uuid::from_u128(11));
/// Datanya rusak, agar jalur peringatannya ikut tercatat.
const BUDI: StudentId = StudentId::from_uuid(Uuid::from_u128(12));
const PASSWORD: &str = "KARTU-SINTETIS-7Q";

/// Semua keluaran log proses ini.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Izin diuji di tempat lain; di sini semuanya diizinkan.
struct AllowAll;

impl Authorizer for AllowAll {
    async fn authorize(&self, _: &Principal, _: Action, _: &Resource) -> Result<(), AppError> {
        Ok(())
    }

    async fn effective_permissions(&self, _: &Principal) -> Result<EffectivePermissions, AppError> {
        unreachable!("tidak dipakai")
    }
}

#[tokio::test]
async fn password_yang_dibuka_tidak_masuk_log() {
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
    let url = |user: &str| format!("postgres://{user}:uji-{user}@{host}:{port}/ezcbt");
    let mut admin = PgConnection::connect(&url("postgres"))
        .await
        .expect("superuser");
    for sql in [
        BOOTSTRAP_SQL,
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
    ] {
        sqlx::raw_sql(sql).execute(&mut admin).await.expect("peran");
    }
    let migrator = connect_pool(&url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    sqlx::raw_sql(SEED_TENANTS)
        .execute(&mut admin)
        .await
        .expect("tenant");

    let keys = KeyRing::from_config(&KekConfig {
        current_version: 1,
        current: Secret::new([7; 32]),
        previous: BTreeMap::new(),
    });
    let (_, wrapped) = keys.generate_dek(A.as_uuid()).expect("DEK");
    sqlx::query("UPDATE tenants SET dek_wrapped = $2, dek_kek_version = $3 WHERE id = $1")
        .bind(A.as_uuid())
        .bind(wrapped.bytes)
        .bind(wrapped.kek_version)
        .execute(&mut admin)
        .await
        .expect("DEK tenant");
    let hasher = PasswordHasher::new(&PasswordHashConfig {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
        max_concurrent: 2,
    })
    .await
    .expect("hasher");
    let pool = connect_pool(&url("ezcbt_app"), 2, 0).await.expect("pool");
    let vault = PgCardCredentials::new(pool, keys, hasher);
    let password = CardPassword::parse(PASSWORD).expect("password");
    let sealed = vault.seal(A, ANI, &password).await.expect("enkripsi");
    sqlx::query(
        "WITH kelas AS (
             INSERT INTO classes (tenant_id, id, class_code, grade_level)
             VALUES ($1, uuidv7(), 'X-1', 10) RETURNING id
         ), siswa AS (
             SELECT * FROM (VALUES ($2::uuid, 'siswa-ani', $4::bytea),
                                   ($3::uuid, 'siswa-budi', decode(repeat('01', 40), 'hex')))
                 AS s(id, username, sealed)
         ), akun AS (
             INSERT INTO users (tenant_id, id, username, role)
             SELECT $1, uuidv7(), username, 'siswa' FROM siswa RETURNING id, username
         )
         INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
         SELECT $1, s.id, a.id, 'Siswa Sintetis', k.id, s.sealed
           FROM siswa s JOIN akun a USING (username) CROSS JOIN kelas k",
    )
    .bind(A.as_uuid())
    .bind(ANI.as_uuid())
    .bind(BUDI.as_uuid())
    .bind(sealed)
    .execute(&mut admin)
    .await
    .expect("siswa");

    let log = Captured::default();
    let writer = log.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let who = Principal {
        tenant: A,
        user: UserId::from_uuid(Uuid::from_u128(2)),
        session: SessionId::from_uuid(Uuid::from_u128(3)),
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
    };
    let done = RevealCardPasswords::new(vault, AllowAll)
        .execute(&who, &[ANI, BUDI].map(|id| id.to_string()))
        .await
        .expect("dibuka");
    tracing::info!(?done, "hasil");

    assert_eq!(done.credentials, [(ANI, password)]);
    let bytes = log.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let text = String::from_utf8_lossy(&bytes);
    // Lognya benar-benar terekam: kueri, peringatan data rusak, dan hasilnya.
    for expected in [
        "INSERT INTO audit_logs",
        "password Kartu Login rusak",
        "hasil",
    ] {
        assert!(
            text.contains(expected),
            "{expected} tidak ada di log: {text}"
        );
    }
    assert!(!text.contains(PASSWORD), "password bocor ke log: {text}");
}
