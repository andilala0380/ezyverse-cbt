//! Peran, hierarki, izin peran, penugasan, dan batasan (BE §9.2, §9.3, §9.5). Implementasi di
//! `infrastructure`.

use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::future::Future;
use std::num::NonZeroU32;

use domain::audit::Actor;
use domain::authz::catalog::SystemRoleDef;
use domain::authz::constraints::AssignmentScope;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::UserId;
use domain::tenant::TenantId;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::ports::audit::AuditEntry;

/// Galat adapter RBAC; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter RBAC")]
pub struct RbacPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl RbacPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Hasil [`RbacStore::seed_system_roles`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SeedOutcome {
    pub roles_created: usize,
    pub assignments_created: usize,
    /// Baris `sod_constraints` dan `role_cardinality` sistem yang baru.
    pub constraints_created: usize,
}

/// Hasil [`RbacStore::add_role_parent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddParentOutcome {
    Added,
    /// Sisi sudah ada; tidak ada yang berubah dan tidak ada entri audit.
    AlreadyExists,
    /// Junior sama dengan senior atau sudah mewarisi senior.
    Cycle,
    /// Salah satu peran tidak ada di tenant.
    RoleNotFound,
    /// Salah satu peran adalah peran Support (Q-101): tidak ikut hierarki peran tenant.
    PlatformRole,
}

/// Masa berlaku penugasan; `valid_until` selalu setelah `valid_from` (BE §9.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignmentValidity {
    valid_from: OffsetDateTime,
    valid_until: Option<OffsetDateTime>,
}

impl AssignmentValidity {
    /// `None` bila `valid_until` tidak setelah `valid_from`.
    pub fn new(valid_from: OffsetDateTime, valid_until: Option<OffsetDateTime>) -> Option<Self> {
        match valid_until {
            Some(until) if until <= valid_from => None,
            _ => Some(Self {
                valid_from,
                valid_until,
            }),
        }
    }

    pub const fn valid_from(&self) -> OffsetDateTime {
        self.valid_from
    }

    pub const fn valid_until(&self) -> Option<OffsetDateTime> {
        self.valid_until
    }
}

/// Penugasan baru untuk [`RbacStore::assign_role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewAssignment {
    pub id: RoleAssignmentId,
    pub user_id: UserId,
    pub role_id: RoleId,
    pub scope: AssignmentScope,
    pub validity: AssignmentValidity,
    /// `None` = sistem (Q-056).
    pub granted_by: Option<UserId>,
}

/// Hasil [`RbacStore::assign_role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOutcome {
    Assigned,
    UserNotFound,
    RoleNotFound,
    /// Cakupan ruang/sesi untuk akun yang bukan staf aktif.
    NotActiveStaff,
    /// SSD dilanggar; ID baris `sod_constraints`.
    Ssd {
        constraint_id: Uuid,
    },
    /// Melebihi `role_cardinality.max_active`.
    MaxActive,
    /// Peran Support tidak dapat ditugaskan ke pengguna tenant (PRD 3.4, Q-101).
    PlatformRole,
    /// Cakupan `exam`/`exam_session`/`exam_room` merujuk ujian yang tidak ada atau sudah dihapus.
    ExamNotFound,
    /// Cakupan `class` merujuk kelas yang tidak ada atau sudah dihapus (Q-140).
    ClassNotFound,
    /// Cakupan `subject` merujuk mapel yang tidak ada atau sudah dihapus (Q-140).
    SubjectNotFound,
    /// Sesi atau ruang tidak dipakai ujian itu (PRD 3.4; Q-129).
    PrerequisiteScope,
    /// SSD konflik kepentingan menyala dan pengguna pemilik paket ujian itu (Q-129); ID baris
    /// `sod_constraints`.
    ConflictOfInterest {
        constraint_id: Uuid,
    },
}

/// Hasil [`RbacStore::revoke_role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeOutcome {
    Revoked,
    NotFound,
    /// Jumlah aktif turun di bawah `role_cardinality.min_active`.
    MinActive,
}

/// Hasil [`RbacStore::set_role_max_active`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetMaxOutcome {
    Updated,
    RoleNotFound,
    /// Batas baru di bawah jumlah aktif saat ini.
    BelowCurrent,
    /// Batas baru di bawah `min_active`.
    BelowMinimum,
}

/// Hasil [`RbacStore::set_role_permissions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetPermissionsOutcome {
    /// Izin berubah; kunci yang ditambahkan dan dicabut, masing-masing urut.
    Updated {
        added: Vec<String>,
        removed: Vec<String>,
    },
    /// Daftar sama dengan izin langsung saat ini; tidak ada yang ditulis.
    Unchanged,
    RoleNotFound,
    /// Izin terkunci `permission` akan dicabut atau ditambahkan (Q-055, Q-094); tidak ada yang
    /// ditulis.
    LockedChanged {
        permission: String,
    },
    /// Izin peran Support tidak dapat diubah (Q-101); tidak ada yang ditulis.
    PlatformRole,
}

pub trait RbacStore: Send + Sync {
    /// Seed peran sistem dalam satu transaksi tenant, idempoten (Q-055..Q-057):
    ///
    /// - peran yang belum ada dibuat bersama izin bawaan dan sisi ke juniornya; peran yang sudah
    ///   ada tidak diubah, sehingga izin yang dicabut tenant tidak kembali;
    /// - setiap pengguna mendapat penugasan bercakupan `tenant` tanpa masa berlaku dan
    ///   `granted_by` NULL untuk peran `users.role`-nya, bila belum punya penugasan peran itu;
    /// - setiap peran dan penugasan baru dicatat di `audit_logs` dengan pelaku `actor` dan aksi
    ///   `access:manage`;
    /// - batasan sistem (SSD Siswa ↔ staf, kardinalitas Admin Sekolah; Q-059, Q-060) yang belum ada
    ///   ditambahkan dan diaudit.
    ///
    /// `roles` berurutan junior sebelum senior.
    fn seed_system_roles(
        &self,
        tenant: TenantId,
        roles: &'static [SystemRoleDef],
        actor: Actor,
    ) -> impl Future<Output = Result<SeedOutcome, RbacPortError>> + Send;

    /// Menambah sisi `senior` → `junior` dan memperbarui `role_closure` dalam satu transaksi.
    /// Perubahan hierarki tenant diserialkan, sehingga dua penambahan bersamaan tidak dapat
    /// bersama-sama membentuk siklus. `audit` ditulis hanya bila sisi ditambahkan.
    fn add_role_parent(
        &self,
        tenant: TenantId,
        senior: RoleId,
        junior: RoleId,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<AddParentOutcome, RbacPortError>> + Send;

    /// Menulis penugasan setelah memeriksa, dalam satu transaksi yang diserialkan per tenant:
    /// prasyarat akun staf aktif, SSD (`sod_constraints` aktif), dan `max_active` (Q-062).
    /// `audit` ditulis hanya bila penugasan dibuat.
    fn assign_role(
        &self,
        tenant: TenantId,
        assignment: &NewAssignment,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<AssignOutcome, RbacPortError>> + Send;

    /// Menghapus penugasan bila `min_active` perannya tetap terpenuhi (Q-062). Adapter menambah
    /// cuplikan penugasan (pengguna, peran, cakupan) ke `details` entri `audit`.
    fn revoke_role(
        &self,
        tenant: TenantId,
        assignment: RoleAssignmentId,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<RevokeOutcome, RbacPortError>> + Send;

    /// Mengganti izin langsung peran `role` dengan `permissions` (kunci katalog) dalam satu
    /// transaksi yang diserialkan per tenant. Perubahan pada izin terkunci ditolak
    /// ([`domain::authz::catalog::locked_change`]). Bila ada perubahan: `authz_epoch` dinaikkan dan
    /// `audit` ditulis dengan `details.added` dan `details.removed` dari adapter.
    fn set_role_permissions(
        &self,
        tenant: TenantId,
        role: RoleId,
        permissions: &BTreeSet<&'static str>,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<SetPermissionsOutcome, RbacPortError>> + Send;

    /// Mengubah `role_cardinality.max_active` sebuah peran (`None` = tanpa batas atas).
    fn set_role_max_active(
        &self,
        tenant: TenantId,
        role: RoleId,
        max_active: Option<NonZeroU32>,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<SetMaxOutcome, RbacPortError>> + Send;
}
