//! Migrasi skema, sinkronisasi katalog izin, ETL v1.6. Main tipis: hanya merakit dependensi (BE §2.1).
//!
//! - `ezcbt-migrator`: memvalidasi kebijakan Cedar (BE §9.6), menerapkan migrasi, lalu
//!   menyinkronkan katalog izin ke `permissions`.
//! - `ezcbt-migrator seed-system-roles`: seed peran sistem ke setiap tenant lewat `DATABASE_URL`
//!   (role `ezcbt_app`, Q-057). Idempoten.
//! - `ezcbt-migrator dev-deks`: mengganti DEK tiruan seed dev (Q-027), hanya di development.
//! - `ezcbt-migrator dev-password-hash`: mencetak hash argon2id `DEV_USER_PASSWORD` untuk akun
//!   E2E `dev/e2e/users.sql` (F0-24), hanya di development.
//! - `ezcbt-migrator platform-user add|set-role|deactivate`: mengelola pengguna platform lewat
//!   `DATABASE_PLATFORM_URL` (Q-103); password `add` dari stdin.
//! - `ezcbt-migrator policy-shadow <tenant_id> <policy_id>`: mengembalikan satu kebijakan satu
//!   sekolah ke `shadow` lewat `DATABASE_URL` (ADR-0037).
//! - `ezcbt-migrator cedar-schema`: mencetak skema Cedar dari katalog izin (`cargo xtask
//!   gen-cedar-schema`). Tanpa konfigurasi.
//! - `ezcbt-migrator check-policies <dir>`: memeriksa berkas `policies/` (`cargo xtask
//!   check-cedar`). Tanpa konfigurasi.

use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, bail};
use infrastructure::cedar::{PolicyLibrary, library, schema};
use infrastructure::crypto::KeyRing;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::connect_pool;
use shared::config::{KekConfig, MigratorConfig, PasswordHashConfig, PlatformUserConfig};
use sqlx::PgPool;

enum Command {
    Migrate,
    SeedSystemRoles,
    PolicyShadow(migrator::policy_shadow::Target),
    DevDeks,
    DevPasswordHash,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let command = match std::env::args().nth(1).as_deref() {
        None => Command::Migrate,
        Some("seed-system-roles") => Command::SeedSystemRoles,
        Some("policy-shadow") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            Command::PolicyShadow(migrator::policy_shadow::parse(&args)?)
        }
        Some("dev-deks") => Command::DevDeks,
        Some("dev-password-hash") => Command::DevPasswordHash,
        Some("cedar-schema") => {
            print!("{}", schema::schema_text());
            return Ok(());
        }
        Some("platform-user") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            return platform_user(migrator::platform_users::parse(&args)?).await;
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
                "perintah tidak dikenal: {other} (pilihan: seed-system-roles, policy-shadow, dev-deks, dev-password-hash, platform-user, cedar-schema, check-policies)"
            )
        }
    };
    let config = MigratorConfig::from_env()?;
    match command {
        Command::Migrate => migrate(&connect(&config).await?).await,
        Command::SeedSystemRoles => seed_system_roles(&config).await,
        Command::PolicyShadow(target) => policy_shadow(&config, target).await,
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

async fn connect_app(config: &MigratorConfig) -> anyhow::Result<PgPool> {
    let url = config
        .app_database_url
        .as_ref()
        .context("DATABASE_URL wajib diisi untuk perintah ini")?;
    connect_pool(url.expose(), 1, 0)
        .await
        .context("gagal terhubung ke PostgreSQL sebagai ezcbt_app")
}

async fn policy_shadow(
    config: &MigratorConfig,
    target: migrator::policy_shadow::Target,
) -> anyhow::Result<()> {
    let library = PolicyLibrary::embedded().context("kebijakan Cedar tidak sah")?;
    let pool = connect_app(config).await?;
    println!(
        "{}",
        migrator::policy_shadow::run(pool, Arc::new(library), target).await?
    );
    Ok(())
}

async fn seed_system_roles(config: &MigratorConfig) -> anyhow::Result<()> {
    let pool = connect_app(config).await?;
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

async fn platform_user(command: migrator::platform_users::Command) -> anyhow::Result<()> {
    let config = PlatformUserConfig::from_env()?;
    let pool = connect_pool(config.database_url.expose(), 1, 0)
        .await
        .context("gagal terhubung ke PostgreSQL sebagai ezcbt_platform")?;
    let hasher = PasswordHasher::new(&config.password_hash)
        .await
        .context("PASSWORD_HASH_* tidak valid")?;
    let summary = migrator::platform_users::run(pool, hasher, command, || {
        let mut input = String::new();
        std::io::stdin()
            .read_to_string(&mut input)
            .map_err(|error| migrator::platform_users::PlatformUserError::Internal(error.into()))?;
        migrator::platform_users::password_from_stdin(&input)
    })
    .await?;
    println!("{summary}");
    Ok(())
}
