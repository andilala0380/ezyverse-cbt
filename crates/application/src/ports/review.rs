//! Port tinjauan akses simetris dan simulasi (BE §9.10; PRD 3.7; Q-080 s.d. Q-083). Implementasi di
//! `infrastructure::cedar::review`.

use std::future::Future;

use domain::authz::constraints::AssignmentScope;
use domain::authz::policy::PolicyMode;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::{UserId, UserRole, UserStatus};
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::authz::{Action, AuthzPortError, Principal, Resource};

/// Peran ringkas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRef {
    pub id: RoleId,
    pub key: String,
    pub name: String,
}

/// Pengguna ringkas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSummary {
    pub id: UserId,
    pub username: String,
    pub role: UserRole,
}

/// Satu penugasan yang sedang berlaku dan memberi sebuah izin ("siapa bisa X", Q-080). Bila izin
/// datang lewat beberapa peran, `source_role` adalah yang terdekat (kedalaman `role_closure`
/// terkecil, lalu key), dan `path` jalur terpendek dari `assigned_role` ke `source_role`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub assignment: RoleAssignmentId,
    pub user: UserSummary,
    pub assigned_role: RoleRef,
    pub source_role: RoleRef,
    /// Key peran dari `assigned_role` turun ke `source_role`.
    pub path: Vec<String>,
    pub scope: AssignmentScope,
    pub valid_from: OffsetDateTime,
    pub valid_until: Option<OffsetDateTime>,
}

/// UUID dalam kunci cursor, sebagai bilangan 128-bit.
mod uuid_bits {
    use serde::{Deserialize, Deserializer, Serializer};
    use uuid::Uuid;

    pub fn serialize<S: Serializer>(id: &Uuid, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u128(id.as_u128())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Uuid, D::Error> {
        u128::deserialize(deserializer).map(Uuid::from_u128)
    }
}

/// Kunci urut [`Holder`]: `username`, key peran yang ditugaskan, ID penugasan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolderKey {
    pub username: String,
    pub role_key: String,
    #[serde(with = "uuid_bits")]
    pub assignment: Uuid,
}

impl HolderKey {
    pub fn of(holder: &Holder) -> Self {
        Self {
            username: holder.user.username.clone(),
            role_key: holder.assigned_role.key.clone(),
            assignment: holder.assignment.as_uuid(),
        }
    }
}

/// Kebijakan `forbid` yang dapat membatasi sebuah izin, dengan modenya di tenant (Q-080).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestrictingPolicy {
    pub id: String,
    pub mode: PolicyMode,
}

/// Satu izin dari sebuah penugasan beserta asalnya ("Y bisa apa", Q-081); aturan peran asal dan
/// jalur sama dengan [`Holder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionSource {
    pub key: String,
    pub source_role: RoleRef,
    pub path: Vec<String>,
}

/// Satu penugasan yang sedang berlaku beserta izin yang diberikannya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentAccess {
    pub id: RoleAssignmentId,
    pub role: RoleRef,
    pub scope: AssignmentScope,
    pub valid_from: OffsetDateTime,
    pub valid_until: Option<OffsetDateTime>,
    /// Urut key izin.
    pub permissions: Vec<PermissionSource>,
}

/// Akses seorang pengguna dari semua penugasannya yang sedang berlaku (Q-081).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAccess {
    pub user: UserSummary,
    pub status: UserStatus,
    /// Urut key peran, lalu ID penugasan.
    pub assignments: Vec<AssignmentAccess>,
}

/// Hasil evaluasi PolicySet enforce untuk sebuah simulasi (Q-082).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simulation {
    pub allowed: bool,
    pub rbac_granted: bool,
    /// `@id` kebijakan penentu, terurut; kosong bila ditolak tanpa `permit` yang berlaku.
    pub policy_ids: Vec<String>,
}

/// Filter `GET /admin/access/divergences` (Q-083).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DivergenceFilter {
    /// Inklusif.
    pub from: Option<OffsetDateTime>,
    /// Eksklusif.
    pub to: Option<OffsetDateTime>,
    pub policy_id: Option<String>,
}

/// Satu baris `authz_divergences`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
    pub id: Uuid,
    pub created_at: OffsetDateTime,
    pub user_id: UserId,
    pub username: String,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub enforce_allowed: bool,
    pub shadow_allowed: bool,
    pub policy_ids: Vec<String>,
}

/// Kunci urut [`Divergence`] (terbaru dulu): `created_at` dalam mikrodetik Unix, lalu ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergenceKey {
    pub created_at_micros: i64,
    #[serde(with = "uuid_bits")]
    pub id: Uuid,
}

impl DivergenceKey {
    pub fn of(row: &Divergence) -> Self {
        let micros = row.created_at.unix_timestamp_nanos() / 1_000;
        Self {
            created_at_micros: i64::try_from(micros).unwrap_or(i64::MAX),
            id: row.id,
        }
    }

    /// `None` bila di luar rentang waktu yang dapat dinyatakan.
    pub fn created_at(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::from_unix_timestamp_nanos(i128::from(self.created_at_micros) * 1_000).ok()
    }
}

/// Query tinjauan akses. Semua hanya membaca; tidak ada yang menulis `authz_decision_logs`.
pub trait AccessReview: Send + Sync {
    /// Penugasan yang sedang berlaku dan memberi `permission`, urut [`HolderKey`], setelah `after`,
    /// paling banyak `limit` baris.
    fn holders(
        &self,
        tenant: TenantId,
        permission: &str,
        after: Option<&HolderKey>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<Holder>, AuthzPortError>> + Send;

    /// Kebijakan `forbid` yang scope action-nya mencakup `action`, dengan mode di tenant; urut ID.
    fn restricting(
        &self,
        tenant: TenantId,
        action: Action,
    ) -> impl Future<Output = Result<Vec<RestrictingPolicy>, AuthzPortError>> + Send;

    /// `None` bila pengguna tidak ada di tenant.
    fn user_access(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<Option<UserAccess>, AuthzPortError>> + Send;

    fn user_exists(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<bool, AuthzPortError>> + Send;

    /// Keputusan PolicySet enforce untuk `who` (sesi sintetis), tanpa cache izin dan tanpa log
    /// keputusan (BE §9.10).
    fn simulate(
        &self,
        who: &Principal,
        action: Action,
        resource: &Resource,
    ) -> impl Future<Output = Result<Simulation, AuthzPortError>> + Send;

    /// Divergensi terbaru dulu, setelah `after`, paling banyak `limit` baris.
    fn divergences(
        &self,
        tenant: TenantId,
        filter: &DivergenceFilter,
        after: Option<&DivergenceKey>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<Divergence>, AuthzPortError>> + Send;
}
