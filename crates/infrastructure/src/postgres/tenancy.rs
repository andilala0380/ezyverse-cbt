//! Direktori tenant untuk `TenantResolver` dan `GET /bootstrap` (BE §5.2), lewat role `ezcbt_app`.
//!
//! `tenant_domains` dan `tenants` adalah tabel platform tanpa RLS yang boleh dibaca `ezcbt_app`
//! (BE §5.1); `tenant_settings` adalah data tenant sehingga dibaca lewat [`TenantTx`].

use application::ports::tenancy::{DirectoryError, HostTenant, TenantDirectory, TenantProfile};
use domain::tenant::{TenantId, TenantStatus, TenantTimezone};
use sqlx::PgPool;

use super::{PgTenantUnitOfWork, TenantTx};

/// Implementasi [`TenantDirectory`]. Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgTenantDirectory {
    pool: PgPool,
    uow: PgTenantUnitOfWork,
}

impl PgTenantDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool.clone()),
            pool,
        }
    }

    async fn begin(&self, tenant: TenantId) -> Result<TenantTx<'static>, DirectoryError> {
        self.uow.begin(tenant).await.map_err(internal)
    }
}

fn internal(err: impl std::error::Error + Send + Sync + 'static) -> DirectoryError {
    DirectoryError(Box::new(err))
}

/// Baris `tenant_settings` dibuat provisioning (F0-18); ketiadaannya adalah galat data.
#[derive(Debug, thiserror::Error)]
#[error("tenant_settings tidak ada untuk tenant {0}")]
struct MissingSettings(TenantId);

impl TenantDirectory for PgTenantDirectory {
    async fn find_by_host(&self, host: &str) -> Result<Option<HostTenant>, DirectoryError> {
        let row = sqlx::query!(
            r#"SELECT t.id, t.status, t.timezone
               FROM tenant_domains d
               JOIN tenants t ON t.id = d.tenant_id
               WHERE d.host = $1 AND (d.kind = 'subdomain' OR d.verified_at IS NOT NULL)"#,
            host
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(HostTenant {
            tenant_id: TenantId::from_uuid(row.id),
            status: TenantStatus::parse(&row.status).map_err(internal)?,
            timezone: TenantTimezone::parse(&row.timezone).map_err(internal)?,
        }))
    }

    async fn settings_version(&self, tenant: TenantId) -> Result<u64, DirectoryError> {
        let mut tx = self.begin(tenant).await?;
        let version = sqlx::query_scalar!(
            "SELECT version FROM tenant_settings WHERE tenant_id = $1",
            tenant.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(internal)?
        .ok_or(MissingSettings(tenant))
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        u64::try_from(version).map_err(internal)
    }

    async fn profile(&self, tenant: TenantId) -> Result<TenantProfile, DirectoryError> {
        let mut tx = self.begin(tenant).await?;
        let row = sqlx::query!(
            r#"SELECT t.name, s.ui_language, s.accent_color
               FROM tenant_settings s
               JOIN tenants t ON t.id = s.tenant_id
               WHERE s.tenant_id = $1"#,
            tenant.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(internal)?
        .ok_or(MissingSettings(tenant))
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(TenantProfile {
            name: row.name,
            default_language: row.ui_language,
            accent_color: row.accent_color,
        })
    }
}

/// Semua tenant yang belum dihentikan, untuk job lintas tenant.
pub(super) async fn live_tenants(pool: &PgPool) -> sqlx::Result<Vec<TenantId>> {
    let ids =
        sqlx::query_scalar!("SELECT id FROM tenants WHERE status <> 'terminated' ORDER BY id")
            .fetch_all(pool)
            .await?;
    Ok(ids.into_iter().map(TenantId::from_uuid).collect())
}
