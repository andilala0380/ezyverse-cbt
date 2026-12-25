//! Seed peran sistem, hierarki peran, penugasan, dan batasan (BE §9.2, §9.3, §9.5; PRD 3.2, 3.4;
//! Q-055..Q-062). Rute API Kontrol Akses ada di F0-28 ([`crate::access`]).

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::num::NonZeroU32;

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::SYSTEM_ROLES;
use domain::authz::constraints::{AssignmentScope, ConstraintCode};
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::UserId;
use domain::tenant::TenantId;
use serde_json::{Value, json};
use shared::error::{AppError, ConflictCode, DenyReason};
use uuid::Uuid;

use crate::ports::audit::AuditEntry;
use crate::ports::rbac::{
    AddParentOutcome, AssignOutcome, AssignmentValidity, NewAssignment, RbacPortError, RbacStore,
    RevokeOutcome, SeedOutcome, SetMaxOutcome, SetPermissionsOutcome,
};
use crate::ports::realtime::{EventPublisher, publish_authz_changed};

impl From<RbacPortError> for AppError {
    fn from(err: RbacPortError) -> Self {
        AppError::internal(err)
    }
}

/// `constraint_violation` dengan `details.constraint` (Q-061) dan detail tambahan.
pub(crate) fn violation(code: ConstraintCode, extra: Option<(&str, Value)>) -> AppError {
    let mut details = serde_json::Map::new();
    details.insert("constraint".to_owned(), json!(code.as_str()));
    if let Some((key, value)) = extra {
        details.insert(key.to_owned(), value);
    }
    AppError::Conflict {
        code: ConflictCode::ConstraintViolation,
        details: Value::Object(details),
    }
}

/// Peran Support milik platform: tidak dapat ditugaskan, diubah izinnya, atau masuk hierarki peran
/// tenant (PRD 3.4 SSD peran platform ↔ peran tenant, Q-101).
fn platform_role<T>() -> Result<T, AppError> {
    Err(violation(ConstraintCode::SsdPlatformTenant, None))
}

fn staff_audit(actor: UserId, ip: Option<IpAddr>, resource_type: &str, id: String) -> AuditEntry {
    let mut audit = AuditEntry::new(Actor::User(actor), AuditAction::AccessManage, ip);
    audit.resource_type = Some(resource_type.to_owned());
    audit.resource_id = Some(id);
    audit
}

/// Seed peran sistem [`SYSTEM_ROLES`] dan batasan sistem ke satu tenant, idempoten (Q-057,
/// Q-059). Dipanggil `ezcbt-migrator seed-system-roles` dan provisioning tenant (F0-18). Pelakunya
/// sistem.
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
pub struct AddRoleParent<S, P> {
    store: S,
    publisher: P,
}

impl<S: RbacStore, P: EventPublisher> AddRoleParent<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    pub async fn execute(&self, cmd: AddRoleParentCmd) -> Result<(), AppError> {
        let cycle = || violation(ConstraintCode::RoleHierarchyCycle, None);
        if cmd.senior == cmd.parent {
            return Err(cycle());
        }
        let mut audit = staff_audit(cmd.actor, cmd.ip, "role", cmd.senior.to_string());
        audit
            .details
            .insert("parent_id".to_owned(), json!(cmd.parent.to_string()));
        match self
            .store
            .add_role_parent(cmd.tenant, cmd.senior, cmd.parent, &audit)
            .await?
        {
            AddParentOutcome::Added => {
                publish_authz_changed(&self.publisher, cmd.tenant).await;
                Ok(())
            }
            AddParentOutcome::AlreadyExists => Ok(()),
            AddParentOutcome::Cycle => Err(cycle()),
            AddParentOutcome::RoleNotFound => Err(AppError::not_found("role")),
            AddParentOutcome::PlatformRole => platform_role(),
        }
    }
}

/// Permintaan [`AssignRole`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignRoleCmd {
    pub tenant: TenantId,
    pub actor: UserId,
    pub user_id: UserId,
    pub role_id: RoleId,
    pub scope: AssignmentScope,
    pub validity: AssignmentValidity,
    pub ip: Option<IpAddr>,
}

/// Menugaskan peran ke pengguna dengan pemeriksaan batasan PRD 3.4 (BE §9.5): SSD, `max_active`,
/// prasyarat akun staf aktif, prasyarat ruang/sesi yang dipakai ujian, dan SSD konflik kepentingan
/// (Q-129). Pelanggaran menjadi `constraint_violation` (Q-061).
#[derive(Clone)]
pub struct AssignRole<S, P> {
    store: S,
    publisher: P,
}

impl<S: RbacStore, P: EventPublisher> AssignRole<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    pub async fn execute(&self, cmd: AssignRoleCmd) -> Result<RoleAssignmentId, AppError> {
        let id = RoleAssignmentId::from_uuid(Uuid::now_v7());
        let assignment = NewAssignment {
            id,
            user_id: cmd.user_id,
            role_id: cmd.role_id,
            scope: cmd.scope,
            validity: cmd.validity,
            granted_by: Some(cmd.actor),
        };
        let mut audit = staff_audit(cmd.actor, cmd.ip, "user_role_assignment", id.to_string());
        audit.details.extend([
            ("user_id".to_owned(), json!(cmd.user_id.to_string())),
            ("role_id".to_owned(), json!(cmd.role_id.to_string())),
            (
                "scope_type".to_owned(),
                json!(cmd.scope.scope_type().as_str()),
            ),
        ]);
        assigned(
            self.store
                .assign_role(cmd.tenant, &assignment, &audit)
                .await?,
        )?;
        publish_authz_changed(&self.publisher, cmd.tenant).await;
        Ok(id)
    }
}

/// Penugasan yang ditolak menjadi galat; dipakai juga untuk peran awal akun staf (F1-03.1).
pub(crate) fn assigned(outcome: AssignOutcome) -> Result<(), AppError> {
    match outcome {
        AssignOutcome::Assigned => Ok(()),
        AssignOutcome::UserNotFound => Err(AppError::not_found("user")),
        AssignOutcome::RoleNotFound => Err(AppError::not_found("role")),
        AssignOutcome::NotActiveStaff => {
            Err(violation(ConstraintCode::PrerequisiteActiveStaff, None))
        }
        // SSD peran yang dihitung adalah SSD sistem Siswa ↔ staf (Q-060); SSD konflik
        // kepentingan punya hasilnya sendiri (Q-129).
        AssignOutcome::Ssd { constraint_id } => Err(violation(
            ConstraintCode::SsdStudentStaff,
            Some(("constraint_id", json!(constraint_id.to_string()))),
        )),
        AssignOutcome::MaxActive => Err(violation(ConstraintCode::CardinalityMaxActive, None)),
        AssignOutcome::PlatformRole => platform_role(),
        AssignOutcome::ExamNotFound => Err(AppError::not_found("exam")),
        AssignOutcome::ClassNotFound => Err(AppError::not_found("class")),
        AssignOutcome::SubjectNotFound => Err(AppError::not_found("subject")),
        AssignOutcome::PrerequisiteScope => Err(violation(ConstraintCode::PrerequisiteScope, None)),
        AssignOutcome::ConflictOfInterest { constraint_id } => Err(violation(
            ConstraintCode::SsdPackageAuthorProctor,
            Some(("constraint_id", json!(constraint_id.to_string()))),
        )),
    }
}

/// Permintaan [`RevokeRole`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevokeRoleCmd {
    pub tenant: TenantId,
    pub actor: UserId,
    pub assignment: RoleAssignmentId,
    pub ip: Option<IpAddr>,
}

/// Mencabut (menghapus) penugasan; ditolak bila jumlah aktif peran turun di bawah `min_active`
/// (`cardinality_min_active`). Riwayatnya ada di `audit_logs`.
#[derive(Clone)]
pub struct RevokeRole<S, P> {
    store: S,
    publisher: P,
}

impl<S: RbacStore, P: EventPublisher> RevokeRole<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    pub async fn execute(&self, cmd: RevokeRoleCmd) -> Result<(), AppError> {
        let mut audit = staff_audit(
            cmd.actor,
            cmd.ip,
            "user_role_assignment",
            cmd.assignment.to_string(),
        );
        audit
            .details
            .insert("operation".to_owned(), json!("revoke"));
        match self
            .store
            .revoke_role(cmd.tenant, cmd.assignment, &audit)
            .await?
        {
            RevokeOutcome::Revoked => {
                publish_authz_changed(&self.publisher, cmd.tenant).await;
                Ok(())
            }
            RevokeOutcome::NotFound => Err(AppError::not_found("user_role_assignment")),
            RevokeOutcome::MinActive => Err(violation(ConstraintCode::CardinalityMinActive, None)),
        }
    }
}

/// Permintaan [`SetRolePermissions`]: daftar lengkap izin langsung peran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetRolePermissionsCmd {
    pub tenant: TenantId,
    pub actor: UserId,
    pub role: RoleId,
    pub permissions: BTreeSet<&'static str>,
    pub ip: Option<IpAddr>,
}

/// Mengganti izin langsung sebuah peran (Q-055, Q-094). Izin terkunci tidak dapat dicabut atau
/// ditambahkan (`forbidden`, `details.permission`). Perubahan menaikkan `authz_epoch`, diaudit
/// dengan izin yang ditambahkan dan dicabut, lalu `authz_changed` di-publish; daftar yang sama
/// tidak menulis apa pun.
#[derive(Clone)]
pub struct SetRolePermissions<S, P> {
    store: S,
    publisher: P,
}

impl<S: RbacStore, P: EventPublisher> SetRolePermissions<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    pub async fn execute(&self, cmd: SetRolePermissionsCmd) -> Result<(), AppError> {
        let audit = staff_audit(cmd.actor, cmd.ip, "role", cmd.role.to_string());
        match self
            .store
            .set_role_permissions(cmd.tenant, cmd.role, &cmd.permissions, &audit)
            .await?
        {
            SetPermissionsOutcome::Updated { .. } => {
                publish_authz_changed(&self.publisher, cmd.tenant).await;
                Ok(())
            }
            SetPermissionsOutcome::Unchanged => Ok(()),
            SetPermissionsOutcome::RoleNotFound => Err(AppError::not_found("role")),
            SetPermissionsOutcome::LockedChanged { permission } => Err(AppError::Forbidden {
                reason: DenyReason::Forbidden,
                details: json!({ "permission": permission }),
            }),
            SetPermissionsOutcome::PlatformRole => platform_role(),
        }
    }
}

/// Permintaan [`SetRoleMaxActive`]. `max_active = None` menghapus batas atas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetRoleMaxActiveCmd {
    pub tenant: TenantId,
    pub actor: UserId,
    pub role: RoleId,
    pub max_active: Option<NonZeroU32>,
    pub ip: Option<IpAddr>,
}

/// Mengatur batas atas jumlah pemegang aktif sebuah peran (PRD 3.4: "Batas atas jumlah Admin dapat
/// diatur").
#[derive(Clone)]
pub struct SetRoleMaxActive<S, P> {
    store: S,
    publisher: P,
}

impl<S: RbacStore, P: EventPublisher> SetRoleMaxActive<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    pub async fn execute(&self, cmd: SetRoleMaxActiveCmd) -> Result<(), AppError> {
        let mut audit = staff_audit(cmd.actor, cmd.ip, "role_cardinality", cmd.role.to_string());
        audit.details.insert(
            "max_active".to_owned(),
            json!(cmd.max_active.map(NonZeroU32::get)),
        );
        match self
            .store
            .set_role_max_active(cmd.tenant, cmd.role, cmd.max_active, &audit)
            .await?
        {
            SetMaxOutcome::Updated => {
                publish_authz_changed(&self.publisher, cmd.tenant).await;
                Ok(())
            }
            SetMaxOutcome::RoleNotFound => Err(AppError::not_found("role")),
            SetMaxOutcome::BelowCurrent => {
                Err(violation(ConstraintCode::CardinalityMaxActive, None))
            }
            SetMaxOutcome::BelowMinimum => {
                Err(violation(ConstraintCode::CardinalityMinActive, None))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::authz::catalog::SystemRoleDef;
    use shared::error::ErrorCode;
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::realtime::{AuthzAudience, Event};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const USER: UserId = UserId::from_uuid(Uuid::from_u128(3));

    fn role(n: u128) -> RoleId {
        RoleId::from_uuid(Uuid::from_u128(n))
    }

    /// Store palsu: hasil tiap metode diatur tes, setiap entri audit dicatat.
    #[derive(Default)]
    struct FakeStore {
        parent: Option<AddParentOutcome>,
        assign: Option<AssignOutcome>,
        revoke: Option<RevokeOutcome>,
        set_max: Option<SetMaxOutcome>,
        set_permissions: Option<SetPermissionsOutcome>,
        audits: Mutex<Vec<AuditEntry>>,
        parent_calls: Mutex<Vec<(RoleId, RoleId)>>,
        assignments: Mutex<Vec<NewAssignment>>,
        seeded: Mutex<Vec<(usize, Actor)>>,
        events: Events,
    }

    /// Publisher palsu yang mencatat event.
    #[derive(Default)]
    struct Events(Mutex<Vec<Event>>);

    impl EventPublisher for &Events {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            assert_eq!(tenant, TENANT);
            if let Ok(mut list) = self.0.lock() {
                list.push(event.clone());
            }
        }
    }

    fn authz_changed() -> Vec<Event> {
        vec![
            Event::AuthzChanged(AuthzAudience::Staff),
            Event::AuthzChanged(AuthzAudience::Internal),
        ]
    }

    fn push<T>(list: &Mutex<Vec<T>>, item: T) -> Result<(), RbacPortError> {
        list.lock()
            .map_err(|_| RbacPortError::new("lock"))?
            .push(item);
        Ok(())
    }

    fn taken<T: Clone>(list: &Mutex<Vec<T>>) -> Vec<T> {
        list.lock().map(|l| l.clone()).unwrap_or_default()
    }

    fn configured<T>(outcome: Option<T>) -> Result<T, RbacPortError> {
        outcome.ok_or_else(|| RbacPortError::new("hasil tidak diatur"))
    }

    impl RbacStore for &FakeStore {
        async fn seed_system_roles(
            &self,
            _tenant: TenantId,
            roles: &'static [SystemRoleDef],
            actor: Actor,
        ) -> Result<SeedOutcome, RbacPortError> {
            push(&self.seeded, (roles.len(), actor))?;
            Ok(SeedOutcome::default())
        }

        async fn add_role_parent(
            &self,
            _tenant: TenantId,
            senior: RoleId,
            junior: RoleId,
            audit: &AuditEntry,
        ) -> Result<AddParentOutcome, RbacPortError> {
            push(&self.parent_calls, (senior, junior))?;
            push(&self.audits, audit.clone())?;
            configured(self.parent)
        }

        async fn assign_role(
            &self,
            _tenant: TenantId,
            assignment: &NewAssignment,
            audit: &AuditEntry,
        ) -> Result<AssignOutcome, RbacPortError> {
            push(&self.assignments, *assignment)?;
            push(&self.audits, audit.clone())?;
            configured(self.assign)
        }

        async fn revoke_role(
            &self,
            _tenant: TenantId,
            _assignment: RoleAssignmentId,
            audit: &AuditEntry,
        ) -> Result<RevokeOutcome, RbacPortError> {
            push(&self.audits, audit.clone())?;
            configured(self.revoke)
        }

        async fn set_role_max_active(
            &self,
            _tenant: TenantId,
            _role: RoleId,
            _max_active: Option<NonZeroU32>,
            audit: &AuditEntry,
        ) -> Result<SetMaxOutcome, RbacPortError> {
            push(&self.audits, audit.clone())?;
            configured(self.set_max)
        }

        async fn set_role_permissions(
            &self,
            _tenant: TenantId,
            _role: RoleId,
            _permissions: &BTreeSet<&'static str>,
            audit: &AuditEntry,
        ) -> Result<SetPermissionsOutcome, RbacPortError> {
            push(&self.audits, audit.clone())?;
            configured(self.set_permissions.clone())
        }
    }

    fn error(result: Result<impl std::fmt::Debug, AppError>) -> Option<(ErrorCode, Value)> {
        result.err().map(|e| (e.code(), e.public_details()))
    }

    fn constraint(code: &str) -> Option<(ErrorCode, Value)> {
        Some((
            ErrorCode::ConstraintViolation,
            json!({ "constraint": code }),
        ))
    }

    fn parent_cmd(senior: u128, parent: u128) -> AddRoleParentCmd {
        AddRoleParentCmd {
            tenant: TENANT,
            actor: ADMIN,
            senior: role(senior),
            parent: role(parent),
            ip: None,
        }
    }

    fn assign_cmd() -> AssignRoleCmd {
        AssignRoleCmd {
            tenant: TENANT,
            actor: ADMIN,
            user_id: USER,
            role_id: role(10),
            scope: AssignmentScope::Tenant,
            validity: AssignmentValidity::new(OffsetDateTime::UNIX_EPOCH, None)
                .unwrap_or_else(|| unreachable!()),
            ip: None,
        }
    }

    #[tokio::test]
    async fn siklus_ditolak_dengan_constraint_violation() {
        let fake = FakeStore {
            parent: Some(AddParentOutcome::Cycle),
            ..FakeStore::default()
        };
        let result = AddRoleParent::new(&fake, &fake.events)
            .execute(parent_cmd(10, 11))
            .await;
        assert_eq!(error(result), constraint("role_hierarchy_cycle"));
    }

    #[tokio::test]
    async fn sisi_ke_diri_sendiri_ditolak_tanpa_menyentuh_store() {
        let fake = FakeStore {
            parent: Some(AddParentOutcome::Added),
            ..FakeStore::default()
        };
        let result = AddRoleParent::new(&fake, &fake.events)
            .execute(parent_cmd(10, 10))
            .await;
        assert_eq!(error(result), constraint("role_hierarchy_cycle"));
        assert!(taken(&fake.parent_calls).is_empty());
    }

    #[tokio::test]
    async fn sisi_baru_membawa_entri_audit_dengan_pelaku() {
        let fake = FakeStore {
            parent: Some(AddParentOutcome::Added),
            ..FakeStore::default()
        };
        assert!(
            AddRoleParent::new(&fake, &fake.events)
                .execute(parent_cmd(10, 11))
                .await
                .is_ok()
        );
        assert_eq!(taken(&fake.parent_calls), [(role(10), role(11))]);
        let audits = taken(&fake.audits);
        let [audit] = audits.as_slice() else {
            panic!("satu entri audit diharapkan: {audits:?}");
        };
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
        let fake = FakeStore {
            parent: Some(AddParentOutcome::RoleNotFound),
            ..FakeStore::default()
        };
        let result = AddRoleParent::new(&fake, &fake.events)
            .execute(parent_cmd(10, 11))
            .await;
        assert_eq!(result.err().map(|e| e.code()), Some(ErrorCode::NotFound));
        let fake = FakeStore {
            parent: Some(AddParentOutcome::AlreadyExists),
            ..FakeStore::default()
        };
        assert!(
            AddRoleParent::new(&fake, &fake.events)
                .execute(parent_cmd(10, 11))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn seed_memakai_katalog_dan_pelaku_sistem() {
        let fake = FakeStore::default();
        assert!(SeedSystemRoles::new(&fake).execute(TENANT).await.is_ok());
        assert_eq!(taken(&fake.seeded), [(SYSTEM_ROLES.len(), Actor::System)]);
    }

    #[tokio::test]
    async fn penugasan_membawa_pemberi_dan_entri_audit() {
        let fake = FakeStore {
            assign: Some(AssignOutcome::Assigned),
            ..FakeStore::default()
        };
        let id = AssignRole::new(&fake, &fake.events)
            .execute(assign_cmd())
            .await;
        let assignments = taken(&fake.assignments);
        let [assignment] = assignments.as_slice() else {
            panic!("satu penugasan diharapkan: {assignments:?}");
        };
        assert_eq!(id.ok(), Some(assignment.id));
        assert_eq!(assignment.granted_by, Some(ADMIN));
        let audits = taken(&fake.audits);
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].actor, Actor::User(ADMIN));
        assert_eq!(audits[0].resource_id, Some(assignment.id.to_string()));
        assert_eq!(audits[0].details.get("scope_type"), Some(&json!("tenant")));
        assert_eq!(taken(&fake.events.0), authz_changed());
    }

    #[tokio::test]
    async fn pelanggaran_penugasan_menjadi_kode_q_061() {
        let constraint_id = Uuid::from_u128(99);
        let cases = [
            (
                AssignOutcome::Ssd { constraint_id },
                Some((
                    ErrorCode::ConstraintViolation,
                    json!({ "constraint": "ssd_student_staff",
                            "constraint_id": constraint_id.to_string() }),
                )),
            ),
            (
                AssignOutcome::MaxActive,
                constraint("cardinality_max_active"),
            ),
            (
                AssignOutcome::NotActiveStaff,
                constraint("prerequisite_active_staff"),
            ),
            (
                AssignOutcome::PrerequisiteScope,
                constraint("prerequisite_scope"),
            ),
            (
                AssignOutcome::ConflictOfInterest { constraint_id },
                Some((
                    ErrorCode::ConstraintViolation,
                    json!({ "constraint": "ssd_package_author_proctor",
                            "constraint_id": constraint_id.to_string() }),
                )),
            ),
        ];
        for (outcome, expected) in cases {
            let fake = FakeStore {
                assign: Some(outcome),
                ..FakeStore::default()
            };
            let result = AssignRole::new(&fake, &fake.events)
                .execute(assign_cmd())
                .await;
            assert_eq!(error(result), expected, "{outcome:?}");
            assert!(taken(&fake.events.0).is_empty(), "{outcome:?}");
        }
        for (outcome, resource) in [
            (AssignOutcome::UserNotFound, "user"),
            (AssignOutcome::RoleNotFound, "role"),
            (AssignOutcome::ExamNotFound, "exam"),
            (AssignOutcome::ClassNotFound, "class"),
            (AssignOutcome::SubjectNotFound, "subject"),
        ] {
            let fake = FakeStore {
                assign: Some(outcome),
                ..FakeStore::default()
            };
            let result = AssignRole::new(&fake, &fake.events)
                .execute(assign_cmd())
                .await;
            assert_eq!(
                error(result),
                Some((ErrorCode::NotFound, json!({ "entity": resource }))),
                "{outcome:?}"
            );
        }
    }

    #[tokio::test]
    async fn pencabutan_dan_batas_atas_dipetakan_dan_diaudit() {
        let revoke = |outcome| async move {
            let fake = FakeStore {
                revoke: Some(outcome),
                ..FakeStore::default()
            };
            let cmd = RevokeRoleCmd {
                tenant: TENANT,
                actor: ADMIN,
                assignment: RoleAssignmentId::from_uuid(Uuid::from_u128(5)),
                ip: None,
            };
            let result = RevokeRole::new(&fake, &fake.events).execute(cmd).await;
            (error(result), taken(&fake.audits))
        };
        let (err, audits) = revoke(RevokeOutcome::MinActive).await;
        assert_eq!(err, constraint("cardinality_min_active"));
        assert_eq!(audits[0].actor, Actor::User(ADMIN));
        let (err, _) = revoke(RevokeOutcome::Revoked).await;
        assert_eq!(err, None);

        let set_max = |outcome| async move {
            let fake = FakeStore {
                set_max: Some(outcome),
                ..FakeStore::default()
            };
            let cmd = SetRoleMaxActiveCmd {
                tenant: TENANT,
                actor: ADMIN,
                role: role(10),
                max_active: NonZeroU32::new(2),
                ip: None,
            };
            let result = SetRoleMaxActive::new(&fake, &fake.events)
                .execute(cmd)
                .await;
            (error(result), taken(&fake.audits))
        };
        let (err, audits) = set_max(SetMaxOutcome::BelowCurrent).await;
        assert_eq!(err, constraint("cardinality_max_active"));
        assert_eq!(audits[0].details.get("max_active"), Some(&json!(2)));
        let (err, _) = set_max(SetMaxOutcome::BelowMinimum).await;
        assert_eq!(err, constraint("cardinality_min_active"));
        let (err, _) = set_max(SetMaxOutcome::Updated).await;
        assert_eq!(err, None);
    }

    #[tokio::test]
    async fn izin_peran_dipetakan_dan_hanya_perubahan_yang_dipublish() {
        let run = |outcome| async move {
            let fake = FakeStore {
                set_permissions: Some(outcome),
                ..FakeStore::default()
            };
            let cmd = SetRolePermissionsCmd {
                tenant: TENANT,
                actor: ADMIN,
                role: role(10),
                permissions: BTreeSet::from(["exams:view"]),
                ip: None,
            };
            let result = SetRolePermissions::new(&fake, &fake.events)
                .execute(cmd)
                .await;
            (error(result), taken(&fake.audits), taken(&fake.events.0))
        };
        let (err, audits, events) = run(SetPermissionsOutcome::Updated {
            added: vec!["exams:view".to_owned()],
            removed: Vec::new(),
        })
        .await;
        assert_eq!(err, None);
        assert_eq!(audits[0].actor, Actor::User(ADMIN));
        assert_eq!(audits[0].resource_type.as_deref(), Some("role"));
        assert_eq!(events, authz_changed());

        let (err, _, events) = run(SetPermissionsOutcome::Unchanged).await;
        assert_eq!(err, None);
        assert!(events.is_empty());

        let (err, _, events) = run(SetPermissionsOutcome::LockedChanged {
            permission: "access:manage".to_owned(),
        })
        .await;
        assert_eq!(
            err,
            Some((
                ErrorCode::Forbidden,
                json!({ "permission": "access:manage" })
            ))
        );
        assert!(events.is_empty());

        let (err, _, _) = run(SetPermissionsOutcome::RoleNotFound).await;
        assert_eq!(err.map(|(code, _)| code), Some(ErrorCode::NotFound));
    }

    #[test]
    fn masa_berlaku_harus_berakhir_setelah_mulai() {
        let start = OffsetDateTime::UNIX_EPOCH;
        assert!(AssignmentValidity::new(start, Some(start)).is_none());
        assert!(AssignmentValidity::new(start, Some(start + time::Duration::SECOND)).is_some());
        assert!(AssignmentValidity::new(start, None).is_some());
    }
}
