//! Migrasi skema, sinkronisasi katalog izin, ETL v1.6. Main tipis: hanya merakit dependensi (BE §2.1).

use anyhow::Context;
use sqlx::postgres::PgPoolOptions;

// Dibaca langsung sampai `shared::config` tersedia (F0-09).
const URL_VAR: &str = "DATABASE_MIGRATOR_URL";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let url = std::env::var(URL_VAR)
        .ok()
        .filter(|v| !v.is_empty())
        .with_context(|| {
            format!("{URL_VAR} wajib diisi: role ezcbt_migrator, koneksi langsung ke PostgreSQL tanpa PgBouncer (BE §4)")
        })?;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .context("gagal terhubung ke PostgreSQL sebagai ezcbt_migrator")?;
    migrator::run_migrations(&pool)
        .await
        .context("migrasi gagal")?;
    println!(
        "migrasi selesai: {} migrasi tersedia, semua sudah diterapkan",
        migrator::MIGRATOR.iter().count()
    );
    Ok(())
}
