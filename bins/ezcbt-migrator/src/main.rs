//! Migrasi skema, sinkronisasi katalog izin, ETL v1.6. Main tipis: hanya merakit dependensi (BE §2.1).
//!
//! - `ezcbt-migrator`: menerapkan migrasi.
//! - `ezcbt-migrator dev-deks`: mengganti DEK tiruan seed dev (Q-027), hanya di development.

use anyhow::{Context, bail};
use infrastructure::crypto::KeyRing;
use shared::config::{KekConfig, MigratorConfig};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let dev_deks_command = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("dev-deks") => true,
        Some(other) => bail!("perintah tidak dikenal: {other} (pilihan: dev-deks)"),
    };
    let config = MigratorConfig::from_env()?;
    let pool = connect(&config).await?;
    if dev_deks_command {
        dev_deks(&pool, &config).await
    } else {
        migrate(&pool).await
    }
}

async fn connect(config: &MigratorConfig) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(1)
        .connect(config.database_url.expose())
        .await
        .context("gagal terhubung ke PostgreSQL sebagai ezcbt_migrator")
}

async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    migrator::run_migrations(pool)
        .await
        .context("migrasi gagal")?;
    println!(
        "migrasi selesai: {} migrasi tersedia, semua sudah diterapkan",
        migrator::MIGRATOR.iter().count()
    );
    Ok(())
}

async fn dev_deks(pool: &PgPool, config: &MigratorConfig) -> anyhow::Result<()> {
    let ring = KeyRing::from_config(&KekConfig::from_env()?);
    let replaced = migrator::dev_deks::replace_placeholder_deks(pool, config.env, &ring).await?;
    println!(
        "dev-deks selesai: {replaced} DEK tiruan diganti (KEK versi {})",
        ring.current_version()
    );
    Ok(())
}
