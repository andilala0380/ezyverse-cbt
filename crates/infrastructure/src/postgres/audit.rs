//! `audit_logs`, `login_logs` (tabel tenant, lewat [`TenantTx`]) dan `platform_audit_logs` (role
//! `ezcbt_platform`) (PRD AUD-02, AUD-03; Q-050..Q-054). Ketiganya append-only.
//!
//! Adapter use case yang mengubah data menulis entri auditnya dengan [`insert_audit_entry`] di
//! transaksinya sendiri, agar aksi dan auditnya jatuh atau berhasil bersama.

use std::net::IpAddr;

use application::ports::audit::{
    AuditEntry, AuditLog, AuditLogError, PlatformAuditEntry, PlatformAuditLog,
};
use application::ports::identity::LoginRecord;
use domain::tenant::TenantId;
use sqlx::PgPool;
use uuid::Uuid;

use super::{PgTenantUnitOfWork, TenantTx};

fn ip_text(ip: Option<IpAddr>) -> Option<String> {
    ip.map(|ip| ip.to_string())
}

/// Menulis satu entri `audit_logs` di transaksi tenant `tx`.
pub(crate) async fn insert_audit_entry(
    tx: &mut TenantTx<'_>,
    entry: &AuditEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO audit_logs (tenant_id, id, actor_kind, actor_id, action, resource_type,
                                   resource_id, details, ip, impersonation_session_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::inet, $10)"#,
        tx.tenant_id().as_uuid(),
        Uuid::now_v7(),
        entry.actor.kind(),
        entry.actor.id(),
        entry.action.as_str(),
        entry.resource_type,
        entry.resource_id,
        serde_json::Value::Object(entry.details.clone()),
        ip_text(entry.ip),
        entry.impersonation.map(|id| id.as_uuid())
    )
    .execute(tx.conn())
    .await
    .map(|_| ())
}

/// Menulis satu baris `login_logs` di transaksi tenant `tx`.
pub(crate) async fn insert_login_record(
    tx: &mut TenantTx<'_>,
    record: &LoginRecord,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO login_logs (tenant_id, id, user_id, session_id, outcome, ip, user_agent,
                                   device_id, device_label)
           VALUES ($1, $2, $3, $4, $5, $6::text::inet, $7, $8, $9)"#,
        tx.tenant_id().as_uuid(),
        Uuid::now_v7(),
        record.user_id.as_uuid(),
        record.session_id.map(|id| id.as_uuid()),
        record.outcome.as_str(),
        ip_text(record.client.ip),
        record.client.user_agent,
        record.device_id,
        record.device_label
    )
    .execute(tx.conn())
    .await
    .map(|_| ())
}

/// [`AuditLog`] untuk aksi tanpa transaksi sendiri.
#[derive(Clone)]
pub struct PgAuditLog {
    uow: PgTenantUnitOfWork,
}

impl PgAuditLog {
    /// Pool harus terhubung sebagai `ezcbt_app`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl AuditLog for PgAuditLog {
    async fn record(&self, tenant: TenantId, entry: &AuditEntry) -> Result<(), AuditLogError> {
        let mut tx = self.uow.begin(tenant).await.map_err(AuditLogError::new)?;
        insert_audit_entry(&mut tx, entry)
            .await
            .map_err(AuditLogError::new)?;
        tx.commit().await.map_err(AuditLogError::new)
    }
}

/// [`PlatformAuditLog`]. Pool harus terhubung sebagai `ezcbt_platform`.
#[derive(Clone)]
pub struct PgPlatformAuditLog {
    pool: PgPool,
}

impl PgPlatformAuditLog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Menulis satu entri `platform_audit_logs` lewat `conn` (pool atau transaksi `ezcbt_platform`).
pub(crate) async fn insert_platform_audit_entry(
    conn: &mut sqlx::PgConnection,
    entry: &PlatformAuditEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO platform_audit_logs (id, actor_platform_user_id, tenant_id,
                                            impersonation_session_id, action, resource_type,
                                            resource_id, details, ip)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::inet)"#,
        Uuid::now_v7(),
        entry.actor_platform_user_id,
        entry.tenant_id.map(|id| id.as_uuid()),
        entry.impersonation_session_id,
        entry.action.as_str(),
        entry.resource_type,
        entry.resource_id,
        serde_json::Value::Object(entry.details.clone()),
        ip_text(entry.ip)
    )
    .execute(conn)
    .await
    .map(|_| ())
}

impl PlatformAuditLog for PgPlatformAuditLog {
    async fn record(&self, entry: &PlatformAuditEntry) -> Result<(), AuditLogError> {
        let mut conn = self.pool.acquire().await.map_err(AuditLogError::new)?;
        insert_platform_audit_entry(&mut conn, entry)
            .await
            .map_err(AuditLogError::new)
    }
}
