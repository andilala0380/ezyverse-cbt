//! Konsol platform (role `ezcbt_platform`, BE §5.5; F0-18): registri tenant, pengguna dan sesi
//! platform, impersonasi, serta provisioning tenant baru (lewat `ezcbt_app`). Implementasi di
//! `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;
use std::time::Duration;

use domain::identity::UserId;
use domain::platform::{
    ImpersonationId, PlatformRole, PlatformSessionId, PlatformUserId, PlatformUserStatus,
};
use domain::tenant::{
    EducationLevel, Npsn, OrganizationId, PlanId, TenantId, TenantSlug, TenantStatus,
    TenantTimezone,
};
use time::OffsetDateTime;

use crate::ports::audit::PlatformAuditEntry;

/// Data tenant baru. `default_host` adalah subdomain bawaan (`{slug}.<domain induk>`, PRD 4.3),
/// disusun pemanggil dari konfigurasi domain platform.
#[derive(Debug, Clone)]
pub struct NewTenant {
    pub id: TenantId,
    pub slug: TenantSlug,
    pub npsn: Npsn,
    pub name: String,
    pub timezone: TenantTimezone,
    pub education_level: EducationLevel,
    pub plan_id: PlanId,
    pub organization_id: Option<OrganizationId>,
    /// DEK tenant yang sudah dibungkus KEK (BE §8.6, Q-023).
    pub dek_wrapped: Vec<u8>,
    pub dek_kek_version: i32,
    pub default_host: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tenant {
    pub id: TenantId,
    pub slug: TenantSlug,
    pub npsn: Npsn,
    pub name: String,
    pub status: TenantStatus,
    pub timezone: TenantTimezone,
    pub education_level: EducationLevel,
    pub plan_id: PlanId,
    pub organization_id: Option<OrganizationId>,
    pub authz_epoch: i64,
    /// Subdomain bawaan (`tenant_domains.kind = 'subdomain'`), bila ada.
    pub default_host: Option<String>,
    pub created_at: OffsetDateTime,
}

/// Paket (PRD 4.5). `None` pada batas berarti "sesuai kontrak".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub id: PlanId,
    pub code: String,
    pub name: String,
    pub concurrent_participant_pct: Option<i16>,
    pub storage_bytes: Option<i64>,
    pub ai_platform_quota_monthly: Option<i32>,
    pub custom_domain_allowed: bool,
    pub dedicated_db_allowed: bool,
}

/// Nilai yang harus unik secara global.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UniqueField {
    Npsn,
    Slug,
    Host,
}

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("nilai {0:?} sudah dipakai")]
    Duplicate(UniqueField),
    #[error("galat penyimpanan registri tenant")]
    Internal(#[source] Box<dyn StdError + Send + Sync>),
}

/// Kolom yang diubah `PATCH /platform/tenants/:id` (Q-104); `None` = tidak diubah. `slug` dan
/// `npsn` tidak dapat diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TenantChanges {
    pub name: Option<String>,
    pub timezone: Option<TenantTimezone>,
    pub education_level: Option<EducationLevel>,
    pub plan_id: Option<PlanId>,
    pub status: Option<TenantStatus>,
}

impl TenantChanges {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Hasil [`TenantRegistry::update_tenant`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateTenantOutcome {
    /// Tenant setelah diubah, beserta semua host-nya (untuk membersihkan cache `host:{host}`).
    Updated {
        tenant: Tenant,
        hosts: Vec<String>,
    },
    NotFound,
    /// Transisi status tidak sah (Q-104); tidak ada yang ditulis.
    InvalidTransition {
        from: TenantStatus,
        to: TenantStatus,
    },
}

/// Posisi cursor daftar tenant: terbaru dulu, lalu ID menurun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TenantKey {
    pub created_at: OffsetDateTime,
    pub id: TenantId,
}

pub trait TenantRegistry: Send + Sync {
    /// Membuat tenant beserta subdomain bawaannya dalam satu transaksi. Data di dalam tenant dibuat
    /// [`TenantProvisioner`], bukan di sini.
    fn create_tenant(
        &self,
        new: NewTenant,
    ) -> impl Future<Output = Result<Tenant, RegistryError>> + Send;

    fn get_tenant(
        &self,
        id: TenantId,
    ) -> impl Future<Output = Result<Option<Tenant>, RegistryError>> + Send;

    fn list_plans(&self) -> impl Future<Output = Result<Vec<Plan>, RegistryError>> + Send;

    /// Paling banyak `limit` tenant setelah `after`, terbaru dulu; `status` menyaring bila ada.
    fn list_tenants(
        &self,
        status: Option<TenantStatus>,
        after: Option<TenantKey>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<Tenant>, RegistryError>> + Send;

    /// Mengubah tenant dalam satu transaksi yang mengunci barisnya. Transisi status diperiksa di
    /// dalam transaksi (status sama bukan transisi). `audit` ditulis bila berhasil; `details`-nya
    /// diisi pemanggil.
    fn update_tenant(
        &self,
        id: TenantId,
        changes: &TenantChanges,
        audit: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<UpdateTenantOutcome, RegistryError>> + Send;

    /// Menghapus tenant yang provisioning-nya gagal, beserta domainnya (Q-102). Hanya untuk tenant
    /// yang belum punya data di dalamnya.
    fn delete_tenant(&self, id: TenantId)
    -> impl Future<Output = Result<(), RegistryError>> + Send;
}

/// Galat adapter konsol platform; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter platform")]
pub struct PlatformPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl PlatformPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Admin pertama tenant baru (Q-102). Hanya hash password yang disimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstAdmin {
    pub id: UserId,
    pub username: String,
    pub password_hash: String,
}

/// Mengisi tenant baru dalam satu transaksi tenant (`ezcbt_app`, Q-102): `tenant_settings`
/// bawaan, peran sistem (termasuk `support`), batasan sistem, akun admin pertama, dan
/// penugasan `admin_sekolah`-nya. Pelakunya sistem.
pub trait TenantProvisioner: Send + Sync {
    fn provision(
        &self,
        tenant: TenantId,
        admin: &FirstAdmin,
    ) -> impl Future<Output = Result<(), PlatformPortError>> + Send;
}

/// DEK baru yang sudah dibungkus KEK aktif (BE §8.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedDek {
    pub bytes: Vec<u8>,
    pub kek_version: i32,
}

pub trait TenantKeys: Send + Sync {
    fn new_dek(&self, tenant: TenantId) -> Result<WrappedDek, PlatformPortError>;
}

/// Pembuatan dan hash password (BE §8.2).
pub trait Passwords: Send + Sync {
    /// Password acak untuk admin pertama (Q-102).
    fn generate(&self) -> String;

    /// Hash argon2id.
    fn hash(
        &self,
        password: String,
    ) -> impl Future<Output = Result<String, PlatformPortError>> + Send;
}

/// Pengguna platform (`platform_users`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformUser {
    pub id: PlatformUserId,
    pub username: String,
    pub role: PlatformRole,
    pub status: PlatformUserStatus,
}

/// Pengguna platform beserta status kunci loginnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformCredential {
    pub user: PlatformUser,
    pub locked_until: Option<OffsetDateTime>,
}

/// Hasil [`PlatformIdentity::verify`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformVerified {
    /// Username tidak dikenal (verifikasi pembanding tetap dijalankan).
    Unknown,
    Mismatch(PlatformCredential),
    Match(PlatformCredential),
}

/// Pemeriksaan kredensial pengguna platform (Q-099).
pub trait PlatformIdentity: Send + Sync {
    fn verify(
        &self,
        username: &str,
        password: String,
    ) -> impl Future<Output = Result<PlatformVerified, PlatformPortError>> + Send;
}

/// Batas login gagal (AUTH-02); nilainya dari `domain::identity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginLimits {
    pub max_failures: u32,
    pub window: Duration,
    pub lock: Duration,
}

/// Hasil [`PlatformUserStore::rotate_session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotateOutcome {
    Rotated(PlatformUser),
    /// Dicabut oleh rotasi ini: refresh token lama dipakai lagi atau akun tidak aktif.
    Revoked,
    /// Sudah dicabut, kedaluwarsa, atau tidak ada.
    Dead,
}

/// Pengguna platform baru (Q-103).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPlatformUser {
    pub id: PlatformUserId,
    pub username: String,
    pub password_hash: String,
    pub role: PlatformRole,
}

/// Hasil perubahan pengguna platform (Q-103).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeUserOutcome {
    Changed,
    /// Nilai sama dengan yang tersimpan; tidak ada yang ditulis.
    Unchanged,
    NotFound,
    /// Username sudah dipakai.
    Duplicate,
    /// Super Admin Platform aktif akan kurang dari minimal (PRD 3.4).
    MinSuperAdmins,
}

/// Sesi impersonasi baru (PLT-04, Q-101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewImpersonation {
    pub id: ImpersonationId,
    pub platform_user: PlatformUserId,
    pub tenant: TenantId,
    pub reason: String,
    pub started_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
    pub ip: Option<std::net::IpAddr>,
}

/// Pengguna, sesi login, dan sesi impersonasi platform (Q-099, Q-101, Q-103). Setiap perubahan
/// yang membawa `audit` menulisnya ke `platform_audit_logs` dalam transaksi yang sama.
pub trait PlatformUserStore: Send + Sync {
    fn user(
        &self,
        id: PlatformUserId,
    ) -> impl Future<Output = Result<Option<PlatformUser>, PlatformPortError>> + Send;

    /// Mencatat satu login gagal: hitungan mulai dari 1 bila kegagalan terakhir lebih lama dari
    /// `window` atau kunci sebelumnya sudah berakhir; mencapai `max_failures` mengunci akun selama
    /// `lock` (AUTH-02). `audit` ditulis dalam transaksi yang sama.
    fn record_login_failure(
        &self,
        id: PlatformUserId,
        limits: LoginLimits,
        audit: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<(), PlatformPortError>> + Send;

    /// Login berhasil: hitungan gagal dihapus, sesi dibuat, dan `audit` ditulis.
    fn create_session(
        &self,
        id: PlatformSessionId,
        user: PlatformUserId,
        refresh_hash: &str,
        ttl: Duration,
        audit: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<(), PlatformPortError>> + Send;

    /// Rotasi refresh token dalam transaksi yang mengunci sesi (BE §8.3): hash yang tidak cocok
    /// atau akun tidak aktif mencabut sesi.
    fn rotate_session(
        &self,
        id: PlatformSessionId,
        presented_hash: &str,
        next_hash: &str,
        ttl: Duration,
    ) -> impl Future<Output = Result<RotateOutcome, PlatformPortError>> + Send;

    fn revoke_session(
        &self,
        id: PlatformSessionId,
    ) -> impl Future<Output = Result<(), PlatformPortError>> + Send;

    /// Pemilik sesi bila sesi belum dicabut, belum kedaluwarsa, dan akunnya aktif. Peran dibaca
    /// di sini setiap request (Q-099).
    fn active_session(
        &self,
        id: PlatformSessionId,
    ) -> impl Future<Output = Result<Option<PlatformUser>, PlatformPortError>> + Send;

    fn add_user(
        &self,
        new: &NewPlatformUser,
        audit: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<ChangeUserOutcome, PlatformPortError>> + Send;

    /// Perubahan pengguna platform diserialkan, sehingga dua perubahan bersamaan tidak dapat
    /// bersama-sama membuat Super Admin aktif kurang dari minimal.
    fn set_role(
        &self,
        username: &str,
        role: PlatformRole,
        audit: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<ChangeUserOutcome, PlatformPortError>> + Send;

    fn deactivate(
        &self,
        username: &str,
        audit: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<ChangeUserOutcome, PlatformPortError>> + Send;

    fn start_impersonation(
        &self,
        session: &NewImpersonation,
        audit: &PlatformAuditEntry,
    ) -> impl Future<Output = Result<(), PlatformPortError>> + Send;
}
