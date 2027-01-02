//! Kunci login akun (PRD AUTH-02; Q-038, Q-181). Implementasi di `infrastructure`.

use std::collections::{HashMap, HashSet};
use std::future::Future;

use domain::identity::UserId;
use domain::master::ClassId;
use domain::tenant::TenantId;

use crate::ports::audit::AuditEntry;
use crate::ports::identity::PortError;

/// Akun siswa atau staf yang belum dihapus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnlockableAccount {
    /// Kelas siswa; `None` untuk staf.
    pub class_id: Option<ClassId>,
    /// Memegang peran `is_locked` (Q-142).
    pub locked_role: bool,
}

/// Buka kunci login.
pub trait AccountStore: Send + Sync {
    /// Akun di antara `ids` yang ada di tenant dan belum dihapus.
    fn find(
        &self,
        tenant: TenantId,
        ids: &[UserId],
    ) -> impl Future<Output = Result<HashMap<UserId, UnlockableAccount>, PortError>> + Send;

    /// Menghapus hitungan kegagalan akun yang sedang terkunci di penghitung utama atau cadangannya,
    /// dan menulis entri auditnya. Mengembalikan akun yang dibuka; akun yang tidak terkunci tidak
    /// diubah dan tidak diaudit. Permintaan bersamaan atas akun yang sama berurutan, sehingga hanya
    /// satu yang membukanya.
    fn unlock(
        &self,
        tenant: TenantId,
        accounts: &[(UserId, AuditEntry)],
    ) -> impl Future<Output = Result<HashSet<UserId>, PortError>> + Send;
}

/// Keadaan kunci login saat ini, sama dengan yang dipakai login.
pub trait LoginLocks: Send + Sync {
    /// Username yang terkunci di antara `usernames`.
    fn locked(
        &self,
        tenant: TenantId,
        usernames: &[String],
    ) -> impl Future<Output = Result<HashSet<String>, PortError>> + Send;

    /// Username semua akun tenant yang terkunci.
    fn all_locked(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<HashSet<String>, PortError>> + Send;
}
