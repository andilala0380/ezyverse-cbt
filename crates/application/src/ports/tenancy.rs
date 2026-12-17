//! Resolusi host → tenant (BE §5.2, Q-032).

use std::error::Error as StdError;
use std::future::Future;

use domain::tenant::{TenantId, TenantStatus, TenantTimezone};

use crate::tenancy::TenantCtx;

/// Tenant pemilik sebuah host, dari tabel platform `tenant_domains` dan `tenants`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostTenant {
    pub tenant_id: TenantId,
    pub status: TenantStatus,
    pub timezone: TenantTimezone,
}

/// Profil publik tenant untuk `GET /bootstrap`; tanpa data pribadi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantProfile {
    pub name: String,
    /// `tenant_settings.ui_language` (`id` | `en`).
    pub default_language: String,
    /// `tenant_settings.accent_color` (`#rrggbb`); `None` = aksen bawaan.
    pub accent_color: Option<String>,
}

#[derive(Debug, thiserror::Error)]
#[error("galat direktori tenant")]
pub struct DirectoryError(#[source] pub Box<dyn StdError + Send + Sync>);

pub trait TenantDirectory: Send + Sync {
    /// Hanya subdomain bawaan dan domain kustom yang sudah diverifikasi (PRD 4.3, PLT-07).
    fn find_by_host(
        &self,
        host: &str,
    ) -> impl Future<Output = Result<Option<HostTenant>, DirectoryError>> + Send;

    /// `tenant_settings.version`. Data tenant: dibaca dalam konteks tenant (`TenantTx`).
    fn settings_version(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<u64, DirectoryError>> + Send;

    /// Data tenant: dibaca dalam konteks tenant (`TenantTx`).
    fn profile(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<TenantProfile, DirectoryError>> + Send;
}

/// Cache `host:{host}` di Dragonfly (Q-032). Bersifat upaya terbaik: kegagalan cache dicatat
/// adapter dan diperlakukan sebagai cache kosong, sehingga resolusi tetap berjalan lewat database.
pub trait TenantHostCache: Send + Sync {
    fn get(&self, host: &str) -> impl Future<Output = Option<TenantCtx>> + Send;

    fn put(&self, host: &str, ctx: &TenantCtx) -> impl Future<Output = ()> + Send;

    /// Menghapus `host:{host}` setelah tenant berubah (Q-104).
    fn evict(&self, host: &str) -> impl Future<Output = ()> + Send;
}
