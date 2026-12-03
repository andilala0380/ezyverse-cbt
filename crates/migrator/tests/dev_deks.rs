//! F0-09 / Q-027: `dev-deks` mengganti DEK tiruan seed dev dengan DEK asli, aman diulang, dan
//! ditolak di luar development. PostgreSQL asli lewat testcontainers; password dan KEK sintetis.

use infrastructure::crypto::{KeyRing, PLACEHOLDER_KEK_VERSION, WRAPPED_DEK_LEN, WrappedDek};
use migrator::dev_deks::{DevDeksError, replace_placeholder_deks};
use shared::config::{Environment, KekConfig, Secret};
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Connection, PgConnection};
use std::collections::BTreeMap;
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");

struct Db {
    _container: ContainerAsync<GenericImage>,
    pool: PgPool,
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
    sqlx::raw_sql(SEED_TENANTS)
        .execute(&mut su)
        .await
        .expect("seed tenant");
    Db {
        _container: container,
        pool,
    }
}

fn ring() -> KeyRing {
    KeyRing::from_config(&KekConfig {
        current_version: 1,
        current: Secret::new([7; 32]),
        previous: BTreeMap::new(),
    })
}

async fn deks(pool: &PgPool) -> Vec<(Uuid, WrappedDek)> {
    sqlx::query_as::<_, (Uuid, Vec<u8>, i32)>(
        "SELECT id, dek_wrapped, dek_kek_version FROM tenants ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .expect("baca tenant")
    .into_iter()
    .map(|(id, bytes, kek_version)| (id, WrappedDek { bytes, kek_version }))
    .collect()
}

#[tokio::test]
async fn dek_tiruan_diganti_dan_aman_diulang() {
    let db = setup().await;
    let ring = ring();
    let before = deks(&db.pool).await;
    assert_eq!(before.len(), 2);
    assert!(
        before
            .iter()
            .all(|(_, w)| w.kek_version == PLACEHOLDER_KEK_VERSION)
    );

    let replaced = replace_placeholder_deks(&db.pool, Environment::Development, &ring)
        .await
        .expect("dev-deks");
    assert_eq!(replaced, 2);
    let after = deks(&db.pool).await;
    for (id, wrapped) in &after {
        assert_eq!(wrapped.kek_version, 1);
        assert_eq!(wrapped.bytes.len(), WRAPPED_DEK_LEN);
        ring.unwrap_dek(*id, wrapped).expect("DEK bisa dibuka");
    }
    assert_ne!(after[0].1.bytes, after[1].1.bytes, "DEK per tenant berbeda");

    // Jalankan ulang: tidak ada yang berubah.
    let again = replace_placeholder_deks(&db.pool, Environment::Development, &ring)
        .await
        .expect("dev-deks ulang");
    assert_eq!(again, 0);
    assert_eq!(deks(&db.pool).await, after);
}

#[tokio::test]
async fn ditolak_di_luar_development() {
    let db = setup().await;
    let before = deks(&db.pool).await;
    for env in [Environment::Staging, Environment::Production] {
        let result = replace_placeholder_deks(&db.pool, env, &ring()).await;
        assert!(
            matches!(result, Err(DevDeksError::NotDevelopment)),
            "{env:?}"
        );
    }
    assert_eq!(deks(&db.pool).await, before);
}
