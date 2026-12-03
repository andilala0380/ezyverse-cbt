//! Registri tenant di sisi platform (role `ezcbt_platform`, BE §5.5).

use std::error::Error as StdError;
use std::future::Future;

use domain::tenant::{
    EducationLevel, Npsn, OrganizationId, PlanId, TenantId, TenantSlug, TenantStatus,
    TenantTimezone,
};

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

pub trait TenantRegistry: Send + Sync {
    /// Membuat tenant beserta subdomain bawaannya dalam satu transaksi. Baris `tenant_settings`
    /// dibuat provisioning dalam konteks tenant (F0-18), bukan di sini.
    fn create_tenant(
        &self,
        new: NewTenant,
    ) -> impl Future<Output = Result<Tenant, RegistryError>> + Send;

    fn get_tenant(
        &self,
        id: TenantId,
    ) -> impl Future<Output = Result<Option<Tenant>, RegistryError>> + Send;

    fn list_plans(&self) -> impl Future<Output = Result<Vec<Plan>, RegistryError>> + Send;
}
