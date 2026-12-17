//! Audit log tenant (`audit_logs`) dan platform (`platform_audit_logs`) (PRD AUD-02, PLT-04;
//! Q-050..Q-052). Implementasi di `infrastructure`. Tabelnya append-only.
//!
//! Aksi yang mengubah data sebaiknya menulis entri auditnya dalam transaksi yang sama, di adapter
//! use case itu (lihat `infrastructure::postgres::audit`); port ini untuk aksi tanpa transaksi
//! sendiri, misalnya dekripsi yang hanya membaca.

use std::error::Error as StdError;
use std::future::Future;
use std::net::IpAddr;

use domain::audit::{Actor, AuditAction};
use domain::platform::ImpersonationId;
use domain::tenant::TenantId;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
#[error("galat audit log")]
pub struct AuditLogError(#[source] pub Box<dyn StdError + Send + Sync>);

impl AuditLogError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu entri `audit_logs`. Jangan memasukkan password, token, atau isi jawaban ke `details`
/// (AGENT.md §8).
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub actor: Actor,
    pub action: AuditAction,
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
    /// Objek JSON, misalnya jumlah siswa dan kelas untuk dekripsi (BE §8.6).
    pub details: serde_json::Map<String, serde_json::Value>,
    pub ip: Option<IpAddr>,
    /// Sesi impersonasi tempat aksi terjadi (PLT-04, F0-18).
    pub impersonation: Option<ImpersonationId>,
}

impl AuditEntry {
    /// Entri tanpa sumber daya dan detail.
    pub fn new(actor: Actor, action: AuditAction, ip: Option<IpAddr>) -> Self {
        Self {
            actor,
            action,
            resource_type: None,
            resource_id: None,
            details: serde_json::Map::new(),
            ip,
            impersonation: None,
        }
    }
}

pub trait AuditLog: Send + Sync {
    fn record(
        &self,
        tenant: TenantId,
        entry: &AuditEntry,
    ) -> impl Future<Output = Result<(), AuditLogError>> + Send;
}

/// Satu entri `platform_audit_logs`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlatformAuditEntry {
    /// `None` = sistem.
    pub actor_platform_user_id: Option<Uuid>,
    /// Tenant yang terdampak, bila ada.
    pub tenant_id: Option<TenantId>,
    pub impersonation_session_id: Option<Uuid>,
    pub action: AuditAction,
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
    pub details: serde_json::Map<String, serde_json::Value>,
    pub ip: Option<IpAddr>,
}

pub trait PlatformAuditLog: Send + Sync {
    fn record(
        &self,
        entry: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<(), AuditLogError>> + Send;
}
