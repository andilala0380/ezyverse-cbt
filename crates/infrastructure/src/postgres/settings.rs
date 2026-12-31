//! `tenant_settings` yang diubah sekolah (PRD SET-02, AUD-02; Q-032, Q-172) lewat
//! [`TenantTx`](super::TenantTx).

use application::ports::audit::AuditEntry;
use application::ports::identity::PortError;
use application::ports::settings::{SavedSettings, SettingsChange, SettingsStore, TenantSettings};
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;

use super::PgTenantUnitOfWork;
use super::audit::insert_audit_entry;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PortError {
    PortError::new(err)
}

/// Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgSettings {
    uow: PgTenantUnitOfWork,
}

impl PgSettings {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl SettingsStore for PgSettings {
    async fn get(&self, tenant: TenantId) -> Result<TenantSettings, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let settings = sqlx::query_as!(
            TenantSettings,
            "SELECT auto_submit_expired FROM tenant_settings WHERE tenant_id = $1",
            tenant.as_uuid(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(settings)
    }

    async fn update(
        &self,
        tenant: TenantId,
        change: SettingsChange,
        mut audit: AuditEntry,
    ) -> Result<SavedSettings, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let before = sqlx::query_as!(
            TenantSettings,
            "SELECT auto_submit_expired FROM tenant_settings WHERE tenant_id = $1 FOR UPDATE",
            tenant.as_uuid(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        let settings = TenantSettings {
            auto_submit_expired: change
                .auto_submit_expired
                .unwrap_or(before.auto_submit_expired),
        };
        if settings == before {
            return Ok(SavedSettings {
                settings,
                hosts: Vec::new(),
            });
        }
        audit.details.insert(
            "auto_submit_expired".to_owned(),
            json!({ "from": before.auto_submit_expired, "to": settings.auto_submit_expired }),
        );
        sqlx::query!(
            "UPDATE tenant_settings
                SET auto_submit_expired = $2, version = version + 1, updated_at = now()
              WHERE tenant_id = $1",
            tenant.as_uuid(),
            settings.auto_submit_expired,
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, &audit).await.map_err(port)?;
        let hosts = sqlx::query_scalar!(
            "SELECT host FROM tenant_domains WHERE tenant_id = $1 ORDER BY host",
            tenant.as_uuid(),
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(SavedSettings { settings, hosts })
    }
}
