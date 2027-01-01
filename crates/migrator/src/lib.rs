//! Migrasi, sinkronisasi katalog, ETL v1.6 (BE §2.1).

pub mod catalog;
pub mod dev_deks;
pub mod dev_users;
pub mod platform_users;
pub mod policy_shadow;

use sqlx::PgPool;
use sqlx::migrate::{MigrateError, Migrator};

/// Migrasi berversi dari folder `migrations/` (BE §10.1), disematkan saat kompilasi.
pub static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

/// Skrip bootstrap role database (BE §5.1, Q-018). Dijalankan sekali oleh superuser, bukan oleh
/// binary ini; disediakan di sini agar tes memakai isi yang sama persis dengan file operator.
pub const BOOTSTRAP_SQL: &str = include_str!("../sql/bootstrap.sql");

/// Menerapkan migrasi yang belum ada. Pool harus terhubung sebagai `ezcbt_migrator` langsung ke
/// PostgreSQL (tanpa PgBouncer); sesi role itu berjalan sebagai `ezcbt_owner` (lihat bootstrap),
/// sehingga semua objek dimiliki `ezcbt_owner`.
pub async fn run_migrations(pool: &PgPool) -> Result<(), MigrateError> {
    MIGRATOR.run(pool).await
}
