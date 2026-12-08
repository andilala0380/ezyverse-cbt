//! Seed peran sistem dan hierarki peran (BE §9.2; PRD 3.2; Q-055..Q-058). Rute API Kontrol Akses
//! menyusul di F0-28.

use std::net::IpAddr;

use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::catalog::SYSTEM_ROLES;
use domain::identity::UserId;
use domain::tenant::TenantId;
use serde_json::json;
use shared::error::{AppError, ConflictCode};

use crate::ports::audit::AuditEntry;
use crate::ports::rbac::{AddParentOutcome, RbacPortError, RbacStore, SeedOutcome};

impl From<RbacPortError> for AppError {
    fn from(err: RbacPortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama batasan untuk penambahan sisi hierarki yang membentuk siklus (BE §9.2).
pub const ROLE_HIERARCHY_CYCLE: &str = "role_hierarchy_cycle";

/// Seed peran sistem [`SYSTEM_ROLES`] ke satu tenant, idempoten (Q-057). Dipanggil
/// `ezcbt-migrator seed-system-roles` dan provisioning tenant (F0-18). Pelakunya sistem.
#[derive(Clone)]
pub struct SeedSystemRoles<S> {
    store: S,
}

impl<S: RbacStore> SeedSystemRoles<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub async fn execute(&self, tenant: TenantId) -> Result<SeedOutcome, AppError> {
        Ok(self
            .store
            .seed_system_roles(tenant, SYSTEM_ROLES, Actor::System)
            .await?)
    }
}

/// Permintaan [`AddRoleParent`]: `senior` mewarisi izin `parent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddRoleParentCmd {
    pub tenant: TenantId,
    pub actor: UserId,
    pub senior: RoleId,
    pub parent: RoleId,
    pub ip: Option<IpAddr>,
}

/// Menambah sisi hierarki peran; sisi yang membentuk siklus ditolak dengan
/// `constraint_violation` (`details.constraint = "role_hierarchy_cycle"`).
#[derive(Clone)]
pub struct AddRoleParent<S> {
    store: S,
}

impl<S: RbacStore> AddRoleParent<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub async fn execute(&self, cmd: AddRoleParentCmd) -> Result<(), AppError> {
        if cmd.senior == cmd.parent {
            return Err(cycle());
        }
        let mut audit = AuditEntry::new(Actor::User(cmd.actor), AuditAction::AccessManage, cmd.ip);
        audit.resource_type = Some("role".to_owned());
        audit.resource_id = Some(cmd.senior.to_string());
        audit
            .details
            .insert("parent_id".to_owned(), json!(cmd.parent.to_string()));
        match self
            .store
            .add_role_parent(cmd.tenant, cmd.senior, cmd.parent, &audit)
            .await?
        {
            AddParentOutcome::Added | AddParentOutcome::AlreadyExists => Ok(()),
            AddParentOutcome::Cycle => Err(cycle()),
            AddParentOutcome::RoleNotFound => Err(AppError::not_found("role")),
        }
    }
}

fn cycle() -> AppError {
    AppError::Conflict {
        code: ConflictCode::ConstraintViolation,
        details: json!({ "constraint": ROLE_HIERARCHY_CYCLE }),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::authz::catalog::SystemRoleDef;
    use shared::error::ErrorCode;
    use uuid::Uuid;

    use super::*;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));

    fn role(n: u128) -> RoleId {
        RoleId::from_uuid(Uuid::from_u128(n))
    }

    #[derive(Default)]
    struct FakeStore {
        outcome: Option<AddParentOutcome>,
        calls: Mutex<Vec<(RoleId, RoleId, AuditEntry)>>,
        seeded: Mutex<Vec<(usize, Actor)>>,
    }

    impl RbacStore for &FakeStore {
        async fn seed_system_roles(
            &self,
            _tenant: TenantId,
            roles: &'static [SystemRoleDef],
            actor: Actor,
        ) -> Result<SeedOutcome, RbacPortError> {
            self.seeded
                .lock()
                .map_err(|_| RbacPortError::new("lock"))?
                .push((roles.len(), actor));
            Ok(SeedOutcome::default())
        }

        async fn add_role_parent(
            &self,
            _tenant: TenantId,
            senior: RoleId,
            junior: RoleId,
            audit: &AuditEntry,
        ) -> Result<AddParentOutcome, RbacPortError> {
            self.calls
                .lock()
                .map_err(|_| RbacPortError::new("lock"))?
                .push((senior, junior, audit.clone()));
            self.outcome.ok_or_else(|| RbacPortError::new("galat uji"))
        }
    }

    fn cmd(senior: u128, parent: u128) -> AddRoleParentCmd {
        AddRoleParentCmd {
            tenant: TENANT,
            actor: ADMIN,
            senior: role(senior),
            parent: role(parent),
            ip: None,
        }
    }

    fn store(outcome: AddParentOutcome) -> FakeStore {
        FakeStore {
            outcome: Some(outcome),
            ..FakeStore::default()
        }
    }

    #[tokio::test]
    async fn siklus_ditolak_dengan_constraint_violation() {
        let fake = store(AddParentOutcome::Cycle);
        let err = AddRoleParent::new(&fake).execute(cmd(10, 11)).await;
        let err = err.err().map(|e| (e.code(), e.public_details()));
        assert_eq!(
            err,
            Some((
                ErrorCode::ConstraintViolation,
                json!({ "constraint": "role_hierarchy_cycle" })
            ))
        );
    }

    #[tokio::test]
    async fn sisi_ke_diri_sendiri_ditolak_tanpa_menyentuh_store() {
        let fake = store(AddParentOutcome::Added);
        let err = AddRoleParent::new(&fake).execute(cmd(10, 10)).await;
        assert_eq!(
            err.err().map(|e| e.code()),
            Some(ErrorCode::ConstraintViolation)
        );
        assert!(fake.calls.lock().map(|c| c.is_empty()).unwrap_or(false));
    }

    #[tokio::test]
    async fn sisi_baru_membawa_entri_audit_dengan_pelaku() {
        let fake = store(AddParentOutcome::Added);
        assert!(AddRoleParent::new(&fake).execute(cmd(10, 11)).await.is_ok());
        let calls = fake.calls.lock().map(|c| c.clone()).unwrap_or_default();
        let [(senior, junior, audit)] = calls.as_slice() else {
            panic!("satu panggilan diharapkan: {calls:?}");
        };
        assert_eq!((*senior, *junior), (role(10), role(11)));
        assert_eq!(audit.actor, Actor::User(ADMIN));
        assert_eq!(audit.action, AuditAction::AccessManage);
        assert_eq!(audit.resource_id, Some(role(10).to_string()));
        assert_eq!(
            audit.details.get("parent_id"),
            Some(&json!(role(11).to_string()))
        );
    }

    #[tokio::test]
    async fn peran_tidak_ada_menjadi_not_found() {
        let fake = store(AddParentOutcome::RoleNotFound);
        let err = AddRoleParent::new(&fake).execute(cmd(10, 11)).await;
        assert_eq!(err.err().map(|e| e.code()), Some(ErrorCode::NotFound));
        let fake = store(AddParentOutcome::AlreadyExists);
        assert!(AddRoleParent::new(&fake).execute(cmd(10, 11)).await.is_ok());
    }

    #[tokio::test]
    async fn seed_memakai_katalog_dan_pelaku_sistem() {
        let fake = FakeStore::default();
        assert!(SeedSystemRoles::new(&fake).execute(TENANT).await.is_ok());
        let seeded = fake.seeded.lock().map(|s| s.clone()).unwrap_or_default();
        assert_eq!(seeded, [(SYSTEM_ROLES.len(), Actor::System)]);
    }
}
