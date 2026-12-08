//! Migrasi skema, sinkronisasi katalog izin, ETL v1.6. Main tipis: hanya merakit dependensi (BE §2.1).
//!
//! - `ezcbt-migrator`: menerapkan migrasi lalu menyinkronkan katalog izin ke `permissions`.
//! - `ezcbt-migrator seed-system-roles`: seed peran sistem ke setiap tenant lewat `DATABASE_URL`
//!   (role `ezcbt_app`, Q-057). Idempoten.
//! - `ezcbt-migrator dev-deks`: mengganti DEK tiruan seed dev (Q-027), hanya di development.

use anyhow::{Context, bail};
use infrastructure::crypto::KeyRing;
use infrastructure::postgres::connect_pool;
use shared::config::{KekConfig, MigratorConfig};
use sqlx::PgPool;

enum Command {
    Migrate,
    SeedSystemRoles,
    DevDeks,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let command = match std::env::args().nth(1).as_deref() {
        None => Command::Migrate,
        Some("seed-system-roles") => Command::SeedSystemRoles,
        Some("dev-deks") => Command::DevDeks,
        Some(other) => {
            bail!("perintah tidak dikenal: {other} (pilihan: seed-system-roles, dev-deks)")
        }
    };
    let config = MigratorConfig::from_env()?;
    match command {
        Command::Migrate => migrate(&connect(&config).await?).await,
        Command::SeedSystemRoles => seed_system_roles(&config).await,
        Command::DevDeks => dev_deks(&connect(&config).await?, &config).await,
    }
}

async fn connect(config: &MigratorConfig) -> anyhow::Result<PgPool> {
    connect_pool(config.database_url.expose(), 1, 0)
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
    let report = migrator::catalog::sync_permissions(pool)
        .await
        .context("sinkronisasi katalog izin gagal")?;
    println!(
        "katalog izin disinkronkan: {} izin ditambah/diubah, {} dihapus",
        report.upserted, report.deleted
    );
    Ok(())
}

async fn seed_system_roles(config: &MigratorConfig) -> anyhow::Result<()> {
    let url = config
        .app_database_url
        .as_ref()
        .context("DATABASE_URL wajib diisi untuk seed-system-roles")?;
    let pool = connect_pool(url.expose(), 1, 0)
        .await
        .context("gagal terhubung ke PostgreSQL sebagai ezcbt_app")?;
    let results = migrator::catalog::seed_system_roles_all(&pool)
        .await
        .context("seed peran sistem gagal")?;
    for (tenant, outcome) in &results {
        println!(
            "seed peran sistem tenant {tenant}: {} peran, {} penugasan, {} batasan baru",
            outcome.roles_created, outcome.assignments_created, outcome.constraints_created
        );
    }
    println!("seed-system-roles selesai: {} tenant", results.len());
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
