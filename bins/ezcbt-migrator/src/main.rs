//! Migrasi skema, sinkronisasi katalog izin, ETL v1.6. Main tipis: hanya merakit dependensi (BE §2.1).
//!
//! - `ezcbt-migrator`: memvalidasi kebijakan Cedar (BE §9.6), menerapkan migrasi, lalu
//!   menyinkronkan katalog izin ke `permissions`.
//! - `ezcbt-migrator seed-system-roles`: seed peran sistem ke setiap tenant lewat `DATABASE_URL`
//!   (role `ezcbt_app`, Q-057). Idempoten.
//! - `ezcbt-migrator dev-deks`: mengganti DEK tiruan seed dev (Q-027), hanya di development.
//! - `ezcbt-migrator dev-password-hash`: mencetak hash argon2id `DEV_USER_PASSWORD` untuk akun
//!   E2E `dev/e2e/users.sql` (F0-24), hanya di development.
//! - `ezcbt-migrator cedar-schema`: mencetak skema Cedar dari katalog izin (`cargo xtask
//!   gen-cedar-schema`). Tanpa konfigurasi.
//! - `ezcbt-migrator check-policies <dir>`: memeriksa berkas `policies/` (`cargo xtask
//!   check-cedar`). Tanpa konfigurasi.

use std::path::Path;

use anyhow::{Context, bail};
use infrastructure::cedar::{PolicyLibrary, library, schema};
use infrastructure::crypto::KeyRing;
use infrastructure::postgres::connect_pool;
use shared::config::{KekConfig, MigratorConfig, PasswordHashConfig};
use sqlx::PgPool;

enum Command {
    Migrate,
    SeedSystemRoles,
    DevDeks,
    DevPasswordHash,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let command = match std::env::args().nth(1).as_deref() {
        None => Command::Migrate,
        Some("seed-system-roles") => Command::SeedSystemRoles,
        Some("dev-deks") => Command::DevDeks,
        Some("dev-password-hash") => Command::DevPasswordHash,
        Some("cedar-schema") => {
            print!("{}", schema::schema_text());
            return Ok(());
        }
        Some("check-policies") => {
            let dir = std::env::args()
                .nth(2)
                .context("penggunaan: ezcbt-migrator check-policies <dir>")?;
            let count = library::check_directory(Path::new(&dir))?;
            println!("check-policies: OK ({count} berkas kebijakan)");
            return Ok(());
        }
        Some(other) => {
            bail!(
                "perintah tidak dikenal: {other} (pilihan: seed-system-roles, dev-deks, dev-password-hash, cedar-schema, check-policies)"
            )
        }
    };
    let config = MigratorConfig::from_env()?;
    match command {
        Command::Migrate => migrate(&connect(&config).await?).await,
        Command::SeedSystemRoles => seed_system_roles(&config).await,
        Command::DevDeks => dev_deks(&connect(&config).await?, &config).await,
        Command::DevPasswordHash => dev_password_hash(&config).await,
    }
}

async fn connect(config: &MigratorConfig) -> anyhow::Result<PgPool> {
    connect_pool(config.database_url.expose(), 1, 0)
        .await
        .context("gagal terhubung ke PostgreSQL sebagai ezcbt_migrator")
}

async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    PolicyLibrary::embedded().context("kebijakan Cedar tidak sah")?;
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

/// Hash dicetak ke stdout untuk diteruskan ke psql oleh `dev/e2e-users.sh`; password tidak dicetak.
async fn dev_password_hash(config: &MigratorConfig) -> anyhow::Result<()> {
    let hash = migrator::dev_users::dev_password_hash(
        config.env,
        std::env::var("DEV_USER_PASSWORD").ok(),
        &PasswordHashConfig::from_env()?,
    )
    .await?;
    println!("{hash}");
    Ok(())
}
