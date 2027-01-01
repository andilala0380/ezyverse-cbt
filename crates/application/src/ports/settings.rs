//! Pengaturan tenant yang diubah sekolah (PRD SET-02, 9; Q-172). Implementasi di `infrastructure`.

use std::future::Future;

use domain::authz::policy::ProctorScope;
use domain::tenant::TenantId;

use super::audit::AuditEntry;
use super::identity::PortError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TenantSettings {
    /// Kumpulkan otomatis saat waktu habis (PRC-10).
    pub auto_submit_expired: bool,
    /// Ujian yang diawasi penugasan bercakupan sekolah (PRD 3.3, ADR-0037).
    pub proctor_scope: ProctorScope,
}

/// Yang `None` tidak diubah.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsChange {
    pub auto_submit_expired: Option<bool>,
    pub proctor_scope: Option<ProctorScope>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedSettings {
    pub settings: TenantSettings,
    /// Semua host tenant, yang cache `host:{host}`-nya memuat versi pengaturan lama (Q-032). Kosong
    /// bila tidak ada yang berubah.
    pub hosts: Vec<String>,
    /// Perubahannya ikut menentukan izin, sehingga `authz_epoch` dinaikkan (BE §9.8).
    pub authz_changed: bool,
}

pub trait SettingsStore: Send + Sync {
    fn get(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<TenantSettings, PortError>> + Send;

    /// Menyimpan `change` dan menaikkan versi pengaturan, serta `authz_epoch` bila `proctor_scope`
    /// berubah. Setiap field yang nilainya berubah ditulis
    /// ke `audit` sebagai `{from, to}` dalam transaksi yang sama; tanpa perubahan tidak ada audit.
    fn update(
        &self,
        tenant: TenantId,
        change: SettingsChange,
        audit: AuditEntry,
    ) -> impl Future<Output = Result<SavedSettings, PortError>> + Send;
}
