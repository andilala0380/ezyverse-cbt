//! Sinkronisasi katalog izin ke tabel `permissions` (BE §9.1) dan seed peran sistem untuk tenant
//! yang sudah ada (Q-057).

use application::ports::rbac::SeedOutcome;
use application::rbac::SeedSystemRoles;
use domain::authz::catalog::PERMISSIONS;
use domain::tenant::TenantId;
use infrastructure::postgres::PgRbacStore;
use shared::error::AppError;
use sqlx::PgPool;

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    /// Izin yang dihapus dari katalog masih dipakai `role_permissions` (BE §9.1).
    #[error(
        "izin yang dihapus dari katalog masih dipakai role_permissions; tambahkan migrasi yang \
         membersihkannya"
    )]
    PermissionInUse(#[source] sqlx::Error),
    #[error("galat database: {0}")]
    Database(#[from] sqlx::Error),
}

/// Jumlah perubahan [`sync_permissions`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Izin baru atau yang sensitivitas/cakupannya berubah.
    pub upserted: u64,
    pub deleted: u64,
}

/// Menyamakan `permissions` dengan [`PERMISSIONS`] dalam satu transaksi: upsert semua izin
/// katalog, hapus izin di luar katalog. Idempoten. Pool sebagai `ezcbt_migrator`.
pub async fn sync_permissions(pool: &PgPool) -> Result<SyncReport, CatalogError> {
    let mut tx = pool.begin().await?;
    let mut report = SyncReport::default();
    for def in PERMISSIONS {
        let scopes: Vec<String> = def.scopes.iter().map(|s| s.as_str().to_owned()).collect();
        report.upserted += sqlx::query!(
            "INSERT INTO permissions (key, sensitivity, scopes) VALUES ($1, $2, $3)
             ON CONFLICT (key) DO UPDATE
                SET sensitivity = EXCLUDED.sensitivity, scopes = EXCLUDED.scopes
              WHERE (permissions.sensitivity, permissions.scopes)
                    IS DISTINCT FROM (EXCLUDED.sensitivity, EXCLUDED.scopes)",
            def.key,
            def.sensitivity.as_str(),
            &scopes
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    let keys: Vec<String> = PERMISSIONS.iter().map(|def| def.key.to_owned()).collect();
    report.deleted = sqlx::query!("DELETE FROM permissions WHERE NOT (key = ANY($1))", &keys)
        .execute(&mut *tx)
        .await
        .map_err(|err| match &err {
            sqlx::Error::Database(db) if db.is_foreign_key_violation() => {
                CatalogError::PermissionInUse(err)
            }
            _ => CatalogError::Database(err),
        })?
        .rows_affected();
    tx.commit().await?;
    Ok(report)
}

/// Seed peran sistem ke setiap tenant (Q-057). Pool sebagai `ezcbt_app` (`DATABASE_URL`).
/// Butuh `permissions` yang sudah disinkronkan.
pub async fn seed_system_roles_all(
    app_pool: &PgPool,
) -> Result<Vec<(TenantId, SeedOutcome)>, AppError> {
    let tenants = sqlx::query_scalar!("SELECT id FROM tenants ORDER BY id")
        .fetch_all(app_pool)
        .await
        .map_err(AppError::internal)?;
    let seed = SeedSystemRoles::new(PgRbacStore::new(app_pool.clone()));
    let mut results = Vec::with_capacity(tenants.len());
    for id in tenants {
        let tenant = TenantId::from_uuid(id);
        results.push((tenant, seed.execute(tenant).await?));
    }
    Ok(results)
}
