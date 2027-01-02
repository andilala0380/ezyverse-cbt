//! Guru dan staf (PRD MST-08, SET-05; Q-142). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::fmt;
use std::future::Future;
use std::net::IpAddr;

use domain::authz::RoleAssignmentId;
use domain::authz::constraints::ConstraintCode;
use domain::identity::{SessionId, UserId, UserRole, UserStatus};
use domain::staff::{StaffName, StaffUsername};
use domain::tenant::TenantId;
use time::OffsetDateTime;

use crate::ports::audit::AuditEntry;
use crate::ports::rbac::AssignOutcome;

/// Galat adapter staf; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter staf")]
pub struct StaffPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl StaffPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu akun staf yang belum dihapus, tanpa password dalam bentuk apa pun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staff {
    /// ID akun (`users.id`).
    pub id: UserId,
    pub username: String,
    /// `None` = akun tanpa `staff_profiles`.
    pub name: Option<String>,
    /// Peran akun saat dibuat (`users.role`, Q-037); penugasan sesudahnya ada di Kontrol Akses.
    pub role: UserRole,
    pub status: UserStatus,
    /// Admin utama tenant (SET-05).
    pub primary: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Posisi terakhir halaman: urut nama lalu username, akun tanpa nama di akhir (Q-142). Username
/// unik per tenant sehingga urutannya lengkap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffKey {
    pub name: Option<String>,
    pub username: String,
}

/// Saringan [`StaffStore::list`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffQuery {
    /// Potongan nama atau username.
    pub search: Option<String>,
    pub role: Option<UserRole>,
    pub active: Option<bool>,
    /// Hanya akun dengan username ini; `None` = semua.
    pub usernames: Option<Vec<String>>,
    pub after: Option<StaffKey>,
    /// Jumlah baris yang diambil (limit + 1).
    pub fetch: u32,
}

/// Akun staf baru beserta penugasan peran awalnya.
#[derive(Clone, PartialEq, Eq)]
pub struct NewStaff {
    pub id: UserId,
    pub username: StaffUsername,
    pub name: StaffName,
    pub role: UserRole,
    pub password_hash: String,
    /// ID penugasan peran `role` bercakupan `tenant`.
    pub assignment: RoleAssignmentId,
    pub created_by: UserId,
    pub ip: IpAddr,
}

impl fmt::Debug for NewStaff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewStaff")
            .field("id", &self.id)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

/// Perubahan akun staf; `None` = tidak diubah.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct StaffPatch {
    pub name: Option<StaffName>,
    pub active: Option<bool>,
    pub password_hash: Option<String>,
}

impl fmt::Debug for StaffPatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaffPatch")
            .field("name", &self.name)
            .field("active", &self.active)
            .field("password", &self.password_hash.is_some())
            .finish()
    }
}

/// Hasil [`StaffStore::create`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateStaffOutcome {
    Created(Box<Staff>),
    UsernameTaken,
    /// Penugasan peran awal ditolak; tidak ada yang tersimpan.
    NotAssigned(AssignOutcome),
}

/// Alasan akun staf tidak diubah atau dihapus; tidak ada yang tersimpan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaffRefusal {
    /// Akun tidak ada, sudah dihapus, atau akun siswa.
    NotFound,
    /// Akun memegang peran `is_locked` dan pemanggil tidak menyatakan boleh mengubahnya.
    LockedRole,
    /// Proteksi SET-05 atau kardinalitas.
    Constraint(ConstraintCode),
}

/// Pemilik sebuah username di antara semua akun tenant (Q-143).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaffUsernameOwner {
    Nobody,
    Student,
    /// Akun staf terhapus; username-nya tetap terpakai (Q-142).
    DeletedStaff,
    Staff {
        id: UserId,
        /// `users.role`.
        role: UserRole,
    },
}

/// Akun setelah diubah dan sesi yang dicabut dalam transaksi yang sama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatedStaff {
    pub staff: Staff,
    pub revoked: Vec<SessionId>,
}

/// Akun staf tenant. Setiap penulisan memegang kunci RBAC tenant, sehingga proteksi admin dan
/// kardinalitas tidak berpacu dengan perubahan penugasan, dan menulis entri auditnya.
///
/// `locked_allowed`: pemanggil boleh mengubah akun pemegang peran `is_locked`
/// (`access:manage`, Q-142); bila `false`, akun seperti itu dijawab
/// [`StaffRefusal::LockedRole`].
pub trait StaffStore: Send + Sync {
    fn list(
        &self,
        tenant: TenantId,
        query: &StaffQuery,
    ) -> impl Future<Output = Result<Vec<Staff>, StaffPortError>> + Send;

    /// Pemilik `username`, dicocokkan tanpa membedakan huruf besar/kecil.
    fn username_owner(
        &self,
        tenant: TenantId,
        username: &StaffUsername,
    ) -> impl Future<Output = Result<StaffUsernameOwner, StaffPortError>> + Send;

    /// Akun, profil, dan penugasan perannya dalam satu transaksi. Entri audit penugasan ditulis
    /// store; `audit` untuk akunnya.
    fn create(
        &self,
        tenant: TenantId,
        staff: &NewStaff,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<CreateStaffOutcome, StaffPortError>> + Send;

    /// Menonaktifkan akun atau mengganti passwordnya mencabut semua sesinya.
    fn update(
        &self,
        tenant: TenantId,
        id: UserId,
        patch: &StaffPatch,
        locked_allowed: bool,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<Result<UpdatedStaff, StaffRefusal>, StaffPortError>> + Send;

    /// Soft delete profil, akun `inactive`, dan semua sesinya dicabut. Mengembalikan sesi itu.
    fn delete(
        &self,
        tenant: TenantId,
        id: UserId,
        locked_allowed: bool,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<Result<Vec<SessionId>, StaffRefusal>, StaffPortError>> + Send;
}
