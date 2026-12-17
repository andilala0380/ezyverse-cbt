//! Port baca API Kontrol Akses (BE §9.2–9.5, §9.7; PRD 3.2–3.4, 3.8; Q-093 s.d. Q-098).
//! Implementasi di `infrastructure::cedar::access`.

use std::future::Future;

use domain::authz::constraints::{AssignmentScope, ConstraintCode, SodKind};
use domain::authz::policy::PolicyMode;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::UserId;
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use super::authz::AuthzPortError;
use super::review::{RoleRef, UserSummary};

/// Satu peran tenant beserta izinnya (Q-095).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleDetail {
    pub id: RoleId,
    pub key: String,
    pub name: String,
    pub is_system: bool,
    pub is_locked: bool,
    /// Peran yang diwarisi langsung (junior di `role_hierarchy`), urut key.
    pub parents: Vec<RoleRef>,
    /// Izin langsung, urut key.
    pub permissions: Vec<String>,
    /// Izin dari semua junior yang tidak dimiliki langsung, urut key.
    pub inherited_permissions: Vec<String>,
}

/// Filter `GET /admin/access/assignments` (Q-096).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AssignmentFilter {
    pub user: Option<UserId>,
    pub role: Option<RoleId>,
}

/// Pengguna ringkas pemberi penugasan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grantor {
    pub id: UserId,
    pub username: String,
}

/// Satu penugasan yang belum kedaluwarsa (Q-096).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentRow {
    pub id: RoleAssignmentId,
    pub user: UserSummary,
    pub role: RoleRef,
    /// Jumlah junior peran di `role_closure` (urutan prioritas, Q-072).
    pub role_juniors: u32,
    pub scope: AssignmentScope,
    pub valid_from: OffsetDateTime,
    pub valid_until: Option<OffsetDateTime>,
    /// `None` = sistem (Q-056).
    pub granted_by: Option<Grantor>,
    pub created_at: OffsetDateTime,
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

/// Kunci urut [`AssignmentRow`]: `username`, prioritas peran (junior terbanyak dulu, lalu key),
/// ID penugasan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignmentKey {
    pub username: String,
    pub role_juniors: u32,
    pub role_key: String,
    #[serde(with = "uuid_bits")]
    pub id: Uuid,
}

impl AssignmentKey {
    pub fn of(row: &AssignmentRow) -> Self {
        Self {
            username: row.user.username.clone(),
            role_juniors: row.role_juniors,
            role_key: row.role.key.clone(),
            id: row.id.as_uuid(),
        }
    }
}

/// Satu baris `sod_constraints` (Q-097).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SodConstraint {
    pub id: Uuid,
    pub kind: SodKind,
    /// Urut key.
    pub roles: Vec<RoleRef>,
    pub max_count: u32,
    pub enabled: bool,
    pub is_system: bool,
    /// Nama batasan Q-061.
    pub constraint: ConstraintCode,
}

/// Satu baris `role_cardinality` beserta jumlah pemegang aktif menurut Q-062.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cardinality {
    pub role: RoleRef,
    pub min_active: u32,
    pub max_active: Option<u32>,
    pub active_count: u64,
}

/// Batasan tenant (Q-097).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraints {
    /// Urut jenis, lalu key peran pertama, lalu ID.
    pub sod: Vec<SodConstraint>,
    /// Urut key peran.
    pub cardinality: Vec<Cardinality>,
}

/// Mode sebuah kebijakan di tenant (Q-098).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyState {
    pub id: String,
    pub mode: PolicyMode,
    pub default_mode: PolicyMode,
    /// BASE dan ABAC-01 s.d. 04: mode tidak dapat diubah (BE §9.7).
    pub locked: bool,
    /// `authz_policies.params`; objek kosong bila tidak ada baris.
    pub params: Map<String, Value>,
}

/// Query API Kontrol Akses. Semua hanya membaca.
pub trait AccessCatalog: Send + Sync {
    /// Semua peran tenant, urut prioritas (Q-072).
    fn roles(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<RoleDetail>, AuthzPortError>> + Send;

    /// Penugasan yang belum kedaluwarsa, urut [`AssignmentKey`], setelah `after`, paling banyak
    /// `limit` baris.
    fn assignments(
        &self,
        tenant: TenantId,
        filter: AssignmentFilter,
        after: Option<&AssignmentKey>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<AssignmentRow>, AuthzPortError>> + Send;

    /// Satu penugasan, termasuk yang sudah kedaluwarsa; `None` bila tidak ada.
    fn assignment(
        &self,
        tenant: TenantId,
        id: RoleAssignmentId,
    ) -> impl Future<Output = Result<Option<AssignmentRow>, AuthzPortError>> + Send;

    fn constraints(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Constraints, AuthzPortError>> + Send;

    /// Semua kebijakan yang dimuat, termasuk BASE, urut ID.
    fn policies(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<PolicyState>, AuthzPortError>> + Send;
}
