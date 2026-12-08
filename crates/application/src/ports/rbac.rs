//! Peran, hierarki, izin peran, dan penugasan (BE §9.2, §9.3). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::audit::Actor;
use domain::authz::RoleId;
use domain::authz::catalog::SystemRoleDef;
use domain::tenant::TenantId;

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
}

pub trait RbacStore: Send + Sync {
    /// Seed peran sistem dalam satu transaksi tenant, idempoten (Q-055..Q-057):
    ///
    /// - peran yang belum ada dibuat bersama izin bawaan dan sisi ke juniornya; peran yang sudah
    ///   ada tidak diubah, sehingga izin yang dicabut tenant tidak kembali;
    /// - setiap pengguna mendapat penugasan bercakupan `tenant` tanpa masa berlaku dan
    ///   `granted_by` NULL untuk peran `users.role`-nya, bila belum punya penugasan peran itu;
    /// - setiap peran dan penugasan baru dicatat di `audit_logs` dengan pelaku `actor` dan aksi
    ///   `access:manage`.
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
}
