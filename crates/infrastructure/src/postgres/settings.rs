//! `tenant_settings` yang diubah sekolah (PRD SET-02, AUD-02; Q-032, Q-172, ADR-0037) lewat
//! [`TenantTx`](super::TenantTx).

use application::ports::audit::AuditEntry;
use application::ports::identity::PortError;
use application::ports::settings::{SavedSettings, SettingsChange, SettingsStore, TenantSettings};
use domain::authz::policy::ProctorScope;
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;

use super::PgTenantUnitOfWork;
use super::audit::insert_audit_entry;
use super::authz::bump_epoch;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PortError {
    PortError::new(err)
}

/// Baris `tenant_settings`.
struct Row {
    auto_submit_expired: bool,
    proctor_scope: String,
}

impl TryFrom<Row> for TenantSettings {
    type Error = PortError;

    fn try_from(row: Row) -> Result<Self, PortError> {
        Ok(Self {
            auto_submit_expired: row.auto_submit_expired,
            proctor_scope: ProctorScope::parse(&row.proctor_scope).map_err(port)?,
        })
    }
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
        let row = sqlx::query_as!(
            Row,
            "SELECT auto_submit_expired, proctor_scope FROM tenant_settings WHERE tenant_id = $1",
            tenant.as_uuid(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        row.try_into()
    }

    async fn update(
        &self,
        tenant: TenantId,
        change: SettingsChange,
        mut audit: AuditEntry,
    ) -> Result<SavedSettings, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let before: TenantSettings = sqlx::query_as!(
            Row,
            "SELECT auto_submit_expired, proctor_scope FROM tenant_settings
              WHERE tenant_id = $1 FOR UPDATE",
            tenant.as_uuid(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?
        .try_into()?;
        let settings = TenantSettings {
            auto_submit_expired: change
                .auto_submit_expired
                .unwrap_or(before.auto_submit_expired),
            proctor_scope: change.proctor_scope.unwrap_or(before.proctor_scope),
        };
        if settings == before {
            return Ok(SavedSettings {
                settings,
                hosts: Vec::new(),
                authz_changed: false,
            });
        }
        if settings.auto_submit_expired != before.auto_submit_expired {
            audit.details.insert(
                "auto_submit_expired".to_owned(),
                json!({ "from": before.auto_submit_expired, "to": settings.auto_submit_expired }),
            );
        }
        let authz_changed = settings.proctor_scope != before.proctor_scope;
        if authz_changed {
            audit.details.insert(
                "proctor_scope".to_owned(),
                json!({
                    "from": before.proctor_scope.as_str(),
                    "to": settings.proctor_scope.as_str(),
                }),
            );
        }
        sqlx::query!(
            "UPDATE tenant_settings
                SET auto_submit_expired = $2, proctor_scope = $3, version = version + 1,
                    updated_at = now()
              WHERE tenant_id = $1",
            tenant.as_uuid(),
            settings.auto_submit_expired,
            settings.proctor_scope.as_str(),
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if authz_changed {
            bump_epoch(&mut tx).await.map_err(port)?;
        }
        insert_audit_entry(&mut tx, &audit).await.map_err(port)?;
        let hosts = sqlx::query_scalar!(
            "SELECT host FROM tenant_domains WHERE tenant_id = $1 ORDER BY host",
            tenant.as_uuid(),
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(SavedSettings {
            settings,
            hosts,
            authz_changed,
        })
    }
}
