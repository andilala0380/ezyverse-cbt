//! Pengisian tenant baru lewat role `ezcbt_app` (Q-102): satu transaksi tenant berisi
//! `tenant_settings` bawaan, admin pertama, peran sistem (termasuk Support), penugasan peran akun,
//! dan batasan sistem. Pelakunya sistem.

use application::ports::platform::{FirstAdmin, PlatformPortError, TenantProvisioner};
use domain::audit::Actor;
use domain::authz::catalog::SYSTEM_ROLES;
use domain::identity::UserRole;
use domain::tenant::TenantId;
use sqlx::PgPool;

use super::PgTenantUnitOfWork;
use super::rbac::seed_in;

/// Implementasi [`TenantProvisioner`]. Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgTenantProvisioner {
    uow: PgTenantUnitOfWork,
}

impl PgTenantProvisioner {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

fn port(error: impl std::error::Error + Send + Sync + 'static) -> PlatformPortError {
    PlatformPortError::new(error)
}

impl TenantProvisioner for PgTenantProvisioner {
    async fn provision(
        &self,
        tenant: TenantId,
        admin: &FirstAdmin,
    ) -> Result<(), PlatformPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        sqlx::query!(
            "INSERT INTO tenant_settings (tenant_id) VALUES ($1)",
            tenant.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        sqlx::query!(
            r#"INSERT INTO users (tenant_id, id, username, password_hash, role)
               VALUES ($1, $2, $3, $4, $5)"#,
            tenant.as_uuid(),
            admin.id.as_uuid(),
            admin.username,
            admin.password_hash,
            UserRole::AdminSekolah.as_str(),
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        // Penugasan `admin_sekolah` untuk admin pertama dibuat dari `users.role` oleh seed.
        seed_in(&mut tx, SYSTEM_ROLES, Actor::System)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)
    }
}
