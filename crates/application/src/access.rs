//! API Kontrol Akses (BE §9.2–9.5, §9.7; PRD 3.2–3.4, 3.8, 9; Q-093 s.d. Q-098) untuk pemegang
//! `access:manage`. Izin itu dicek lewat [`Authorizer`] atas sumber daya tenant (ABAC-03 dan ABAC-04
//! ikut berlaku) sebelum masukan diperiksa; perubahan memakai use case [`crate::rbac`] dan
//! [`crate::authz`], sehingga batasan, audit, `authz_epoch`, dan `authz_changed` tetap di satu
//! tempat.

use std::collections::BTreeSet;

use domain::audit::Actor;
use domain::authz::catalog::{PERMISSIONS, PermissionDef, perm, permission};
use domain::authz::constraints::AssignmentScope;
use domain::authz::policy::PolicyMode;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::UserId;
use shared::error::AppError;
use shared::pagination::Page;
use time::OffsetDateTime;

use crate::authz::{SetPolicyMode, SetPolicyModeCmd};
use crate::ports::access::{
    AccessCatalog, AssignmentFilter, AssignmentKey, AssignmentRow, Constraints, PolicyState,
    RoleDetail,
};
use crate::ports::authz::{Authorizer, PolicyModeStore, Principal, Resource};
use crate::ports::rbac::{AssignmentValidity, RbacStore};
use crate::ports::realtime::EventPublisher;
use crate::rbac::{
    AssignRole, AssignRoleCmd, RevokeRole, RevokeRoleCmd, SetRolePermissions, SetRolePermissionsCmd,
};
use crate::review::{invalid, paging};

/// Penugasan baru dari `POST /admin/access/assignments` (Q-096).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignInput {
    pub user: UserId,
    pub role: RoleId,
    /// Cakupan dan rujukannya; keberadaan rujukan dan prasyarat PRD 3.4 diperiksa store (Q-129,
    /// Q-140).
    pub scope: AssignmentScope,
    /// Bawaan: sekarang.
    pub valid_from: Option<OffsetDateTime>,
    pub valid_until: Option<OffsetDateTime>,
}

/// API Kontrol Akses untuk pemegang `access:manage`.
#[derive(Clone)]
pub struct ManageAccess<C, S, M, P, A> {
    catalog: C,
    store: S,
    modes: M,
    publisher: P,
    authorizer: A,
}

impl<C, S, M, P, A> ManageAccess<C, S, M, P, A>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    pub fn new(catalog: C, store: S, modes: M, publisher: P, authorizer: A) -> Self {
        Self {
            catalog,
            store,
            modes,
            publisher,
            authorizer,
        }
    }

    async fn permit(&self, who: &Principal) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, perm::ACCESS_MANAGE, &Resource::tenant(who.tenant))
            .await
    }

    /// Katalog izin (Q-095), urut kunci.
    pub async fn permissions(&self, who: &Principal) -> Result<Vec<PermissionDef>, AppError> {
        self.permit(who).await?;
        let mut all = PERMISSIONS.to_vec();
        all.sort_by_key(|def| def.key);
        Ok(all)
    }

    /// Semua peran tenant, urut prioritas (Q-095).
    pub async fn roles(&self, who: &Principal) -> Result<Vec<RoleDetail>, AppError> {
        self.permit(who).await?;
        Ok(self.catalog.roles(who.tenant).await?)
    }

    /// Mengganti izin langsung peran `role` (Q-094) dan mengembalikan peran itu.
    pub async fn set_role_permissions(
        &self,
        who: &Principal,
        role: RoleId,
        keys: &[String],
    ) -> Result<RoleDetail, AppError> {
        self.permit(who).await?;
        let mut permissions = BTreeSet::new();
        for key in keys {
            let def = permission(key).ok_or_else(|| invalid(&["permission_keys"]))?;
            if !permissions.insert(def.key) {
                return Err(invalid(&["permission_keys"]));
            }
        }
        SetRolePermissions::new(self.store.clone(), self.publisher.clone())
            .execute(SetRolePermissionsCmd {
                tenant: who.tenant,
                actor: who.user,
                role,
                permissions,
                ip: Some(who.client_ip),
            })
            .await?;
        self.catalog
            .roles(who.tenant)
            .await?
            .into_iter()
            .find(|detail| detail.id == role)
            .ok_or_else(|| AppError::not_found("role"))
    }

    /// Penugasan yang belum kedaluwarsa (Q-096).
    pub async fn assignments(
        &self,
        who: &Principal,
        filter: AssignmentFilter,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<AssignmentRow>, AppError> {
        self.permit(who).await?;
        let (after, limit) = paging::<AssignmentKey>(cursor, limit)?;
        let rows = self
            .catalog
            .assignments(who.tenant, filter, after.as_ref(), limit.saturating_add(1))
            .await?;
        Ok(Page::from_rows(rows, limit, AssignmentKey::of))
    }

    /// Menugaskan peran dengan cakupan apa pun (PRD 3.3; Q-140). Rujukan cakupan dan prasyarat
    /// `exam_room`/`exam_session` diperiksa store dalam transaksi penugasan (Q-129).
    pub async fn assign(
        &self,
        who: &Principal,
        input: AssignInput,
    ) -> Result<AssignmentRow, AppError> {
        self.permit(who).await?;
        let valid_from = input.valid_from.unwrap_or_else(OffsetDateTime::now_utc);
        let validity = AssignmentValidity::new(valid_from, input.valid_until)
            .ok_or_else(|| invalid(&["valid_until"]))?;
        let id = AssignRole::new(self.store.clone(), self.publisher.clone())
            .execute(AssignRoleCmd {
                tenant: who.tenant,
                actor: who.user,
                user_id: input.user,
                role_id: input.role,
                scope: input.scope,
                validity,
                ip: Some(who.client_ip),
            })
            .await?;
        self.catalog
            .assignment(who.tenant, id)
            .await?
            .ok_or_else(|| AppError::internal("penugasan baru tidak ditemukan"))
    }

    /// Mencabut penugasan.
    pub async fn revoke(&self, who: &Principal, id: RoleAssignmentId) -> Result<(), AppError> {
        self.permit(who).await?;
        RevokeRole::new(self.store.clone(), self.publisher.clone())
            .execute(RevokeRoleCmd {
                tenant: who.tenant,
                actor: who.user,
                assignment: id,
                ip: Some(who.client_ip),
            })
            .await
    }

    /// Batasan tenant (Q-097).
    pub async fn constraints(&self, who: &Principal) -> Result<Constraints, AppError> {
        self.permit(who).await?;
        Ok(self.catalog.constraints(who.tenant).await?)
    }

    /// Mode semua kebijakan (Q-098).
    pub async fn policies(&self, who: &Principal) -> Result<Vec<PolicyState>, AppError> {
        self.permit(who).await?;
        Ok(self.catalog.policies(who.tenant).await?)
    }

    /// Mengubah mode satu kebijakan (Q-098) dan mengembalikan kebijakan itu.
    pub async fn set_policy_mode(
        &self,
        who: &Principal,
        policy_id: &str,
        mode: PolicyMode,
    ) -> Result<PolicyState, AppError> {
        self.permit(who).await?;
        SetPolicyMode::new(self.modes.clone(), self.publisher.clone())
            .execute(SetPolicyModeCmd {
                tenant: who.tenant,
                actor: Actor::User(who.user),
                policy_id: policy_id.to_owned(),
                mode,
                ip: Some(who.client_ip),
            })
            .await?;
        self.catalog
            .policies(who.tenant)
            .await?
            .into_iter()
            .find(|policy| policy.id == policy_id)
            .ok_or_else(|| AppError::not_found("policy"))
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::num::NonZeroU32;
    use std::sync::Mutex;

    use domain::authz::catalog::SystemRoleDef;
    use domain::identity::{SessionId, UserRole};
    use domain::tenant::TenantId;
    use serde_json::{Map, json};
    use shared::error::{DenyReason, ErrorCode};
    use shared::pagination::encode_cursor;
    use uuid::Uuid;

    use super::*;
    use crate::ports::audit::AuditEntry;
    use crate::ports::authz::{Action, AuthzPortError, EffectivePermissions, SetModeOutcome};
    use crate::ports::rbac::{
        AddParentOutcome, AssignOutcome, NewAssignment, RbacPortError, RevokeOutcome, SeedOutcome,
        SetMaxOutcome, SetPermissionsOutcome,
    };
    use crate::ports::realtime::Event;
    use crate::ports::review::{RoleRef, UserSummary};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const GURU: UserId = UserId::from_uuid(Uuid::from_u128(3));
    const ROLE: RoleId = RoleId::from_uuid(Uuid::from_u128(10));
    const IP: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 9));

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: ADMIN,
            session: SessionId::from_uuid(Uuid::from_u128(4)),
            impersonating: false,
            client_ip: IP,
        }
    }

    fn row(n: u128, username: &str) -> AssignmentRow {
        AssignmentRow {
            id: RoleAssignmentId::from_uuid(Uuid::from_u128(n)),
            user: UserSummary {
                id: GURU,
                username: username.to_owned(),
                role: UserRole::Guru,
            },
            role: RoleRef {
                id: ROLE,
                key: "pengawas".to_owned(),
                name: "Pengawas".to_owned(),
            },
            role_juniors: 0,
            scope: AssignmentScope::Tenant,
            valid_from: OffsetDateTime::UNIX_EPOCH,
            valid_until: None,
            granted_by: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    /// Satu fake untuk semua port; `allow` mengatur keputusan `access:manage`.
    #[derive(Default)]
    struct Fake {
        allow: bool,
        authorized: Mutex<Vec<&'static str>>,
        store_calls: Mutex<Vec<String>>,
        assignments_after: Mutex<Vec<(Option<AssignmentKey>, u32)>>,
        assigned: Mutex<Vec<NewAssignment>>,
        permissions: Mutex<Vec<BTreeSet<&'static str>>>,
        events: Mutex<Vec<Event>>,
    }

    fn calls<T: Clone>(list: &Mutex<Vec<T>>) -> Vec<T> {
        list.lock().unwrap().clone()
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            _: &Resource,
        ) -> Result<(), AppError> {
            self.authorized.lock().unwrap().push(action.key);
            if self.allow {
                Ok(())
            } else {
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({ "permission": action.key }),
                })
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            Err(AppError::internal("tidak dipakai"))
        }
    }

    impl AccessCatalog for &Fake {
        async fn roles(&self, _: TenantId) -> Result<Vec<RoleDetail>, AuthzPortError> {
            Ok(vec![RoleDetail {
                id: ROLE,
                key: "pengawas".to_owned(),
                name: "Pengawas".to_owned(),
                is_system: true,
                is_locked: false,
                parents: Vec::new(),
                permissions: vec!["exams:view".to_owned()],
                inherited_permissions: Vec::new(),
            }])
        }

        async fn assignments(
            &self,
            _: TenantId,
            _: AssignmentFilter,
            after: Option<&AssignmentKey>,
            limit: u32,
        ) -> Result<Vec<AssignmentRow>, AuthzPortError> {
            self.assignments_after
                .lock()
                .unwrap()
                .push((after.cloned(), limit));
            Ok(vec![row(1, "a"), row(2, "b"), row(3, "c")])
        }

        async fn assignment(
            &self,
            _: TenantId,
            id: RoleAssignmentId,
        ) -> Result<Option<AssignmentRow>, AuthzPortError> {
            let mut found = row(1, "guru");
            found.id = id;
            Ok(Some(found))
        }

        async fn constraints(&self, _: TenantId) -> Result<Constraints, AuthzPortError> {
            Ok(Constraints::default())
        }

        async fn policies(&self, _: TenantId) -> Result<Vec<PolicyState>, AuthzPortError> {
            Ok(vec![PolicyState {
                id: "UJI-01".to_owned(),
                mode: PolicyMode::Shadow,
                default_mode: PolicyMode::Off,
                locked: false,
                params: Map::new(),
            }])
        }
    }

    impl RbacStore for &Fake {
        async fn seed_system_roles(
            &self,
            _: TenantId,
            _: &'static [SystemRoleDef],
            _: Actor,
        ) -> Result<SeedOutcome, RbacPortError> {
            Err(RbacPortError::new("tidak dipakai"))
        }

        async fn add_role_parent(
            &self,
            _: TenantId,
            _: RoleId,
            _: RoleId,
            _: &AuditEntry,
        ) -> Result<AddParentOutcome, RbacPortError> {
            Err(RbacPortError::new("tidak dipakai"))
        }

        async fn assign_role(
            &self,
            _: TenantId,
            assignment: &NewAssignment,
            _: &AuditEntry,
        ) -> Result<AssignOutcome, RbacPortError> {
            self.store_calls.lock().unwrap().push("assign".to_owned());
            self.assigned.lock().unwrap().push(*assignment);
            Ok(AssignOutcome::Assigned)
        }

        async fn revoke_role(
            &self,
            _: TenantId,
            _: RoleAssignmentId,
            _: &AuditEntry,
        ) -> Result<RevokeOutcome, RbacPortError> {
            self.store_calls.lock().unwrap().push("revoke".to_owned());
            Ok(RevokeOutcome::Revoked)
        }

        async fn set_role_max_active(
            &self,
            _: TenantId,
            _: RoleId,
            _: Option<NonZeroU32>,
            _: &AuditEntry,
        ) -> Result<SetMaxOutcome, RbacPortError> {
            Err(RbacPortError::new("tidak dipakai"))
        }

        async fn set_role_permissions(
            &self,
            _: TenantId,
            _: RoleId,
            permissions: &BTreeSet<&'static str>,
            _: &AuditEntry,
        ) -> Result<SetPermissionsOutcome, RbacPortError> {
            self.store_calls
                .lock()
                .unwrap()
                .push("permissions".to_owned());
            self.permissions.lock().unwrap().push(permissions.clone());
            Ok(SetPermissionsOutcome::Unchanged)
        }
    }

    impl PolicyModeStore for &Fake {
        async fn set_mode(
            &self,
            _: TenantId,
            _: &str,
            _: PolicyMode,
            _: &AuditEntry,
        ) -> Result<SetModeOutcome, AuthzPortError> {
            self.store_calls.lock().unwrap().push("mode".to_owned());
            Ok(SetModeOutcome::Updated)
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, _: TenantId, event: &Event) {
            self.events.lock().unwrap().push(event.clone());
        }
    }

    type Manage<'a> = ManageAccess<&'a Fake, &'a Fake, &'a Fake, &'a Fake, &'a Fake>;

    fn manage(fake: &Fake) -> Manage<'_> {
        ManageAccess::new(fake, fake, fake, fake, fake)
    }

    fn allowed() -> Fake {
        Fake {
            allow: true,
            ..Fake::default()
        }
    }

    fn field_error(result: Result<impl std::fmt::Debug, AppError>, field: &str) {
        let error = result.err().unwrap();
        assert_eq!(error.code(), ErrorCode::ValidationFailed);
        assert_eq!(
            error.public_details()["fields"],
            json!([{ "field": field, "code": "invalid" }])
        );
    }

    fn input(scope: AssignmentScope) -> AssignInput {
        AssignInput {
            user: GURU,
            role: ROLE,
            scope,
            valid_from: None,
            valid_until: None,
        }
    }

    #[tokio::test]
    async fn tanpa_access_manage_ditolak_sebelum_masukan_diperiksa() {
        let fake = Fake::default();
        let who = principal();
        let manage = manage(&fake);
        let forbidden = |result: Result<_, AppError>| {
            assert_eq!(result.err().map(|e| e.code()), Some(ErrorCode::Forbidden));
        };
        forbidden(manage.permissions(&who).await.map(|_| ()));
        forbidden(manage.roles(&who).await.map(|_| ()));
        forbidden(
            manage
                .set_role_permissions(&who, ROLE, &["bukan:izin".to_owned()])
                .await
                .map(|_| ()),
        );
        forbidden(
            manage
                .assignments(&who, AssignmentFilter::default(), Some("rusak"), None)
                .await
                .map(|_| ()),
        );
        forbidden(
            manage
                .assign(&who, input(AssignmentScope::Tenant))
                .await
                .map(|_| ()),
        );
        forbidden(
            manage
                .revoke(&who, RoleAssignmentId::from_uuid(Uuid::nil()))
                .await,
        );
        forbidden(manage.constraints(&who).await.map(|_| ()));
        forbidden(manage.policies(&who).await.map(|_| ()));
        forbidden(
            manage
                .set_policy_mode(&who, "UJI-01", PolicyMode::Shadow)
                .await
                .map(|_| ()),
        );
        assert_eq!(calls(&fake.authorized), vec!["access:manage"; 9]);
        assert!(calls(&fake.store_calls).is_empty());
    }

    #[tokio::test]
    async fn izin_peran_harus_kunci_katalog_tanpa_duplikat() {
        let fake = allowed();
        let manage = manage(&fake);
        let keys = |keys: &[&str]| keys.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
        field_error(
            manage
                .set_role_permissions(&principal(), ROLE, &keys(&["exams:view", "bukan:izin"]))
                .await,
            "permission_keys",
        );
        field_error(
            manage
                .set_role_permissions(&principal(), ROLE, &keys(&["exams:view", "exams:view"]))
                .await,
            "permission_keys",
        );
        assert!(calls(&fake.store_calls).is_empty());

        let role = manage
            .set_role_permissions(&principal(), ROLE, &keys(&["exams:view", "audit:view"]))
            .await
            .unwrap();
        assert_eq!(role.id, ROLE);
        assert_eq!(
            calls(&fake.permissions),
            vec![BTreeSet::from(["audit:view", "exams:view"])]
        );
    }

    #[tokio::test]
    async fn penugasan_dengan_masa_berlaku_sah_meneruskan_cakupan() {
        let fake = allowed();
        let manage = manage(&fake);
        let mut backwards = input(AssignmentScope::Tenant);
        backwards.valid_from = Some(OffsetDateTime::UNIX_EPOCH + time::Duration::DAY);
        backwards.valid_until = Some(OffsetDateTime::UNIX_EPOCH);
        field_error(manage.assign(&principal(), backwards).await, "valid_until");
        assert!(calls(&fake.store_calls).is_empty());

        let before = OffsetDateTime::now_utc();
        let created = manage
            .assign(&principal(), input(AssignmentScope::Tenant))
            .await
            .unwrap();
        let assigned = calls(&fake.assigned);
        assert_eq!(assigned.len(), 1);
        assert_eq!(created.id, assigned[0].id);
        assert_eq!(assigned[0].granted_by, Some(ADMIN));
        assert!(assigned[0].validity.valid_from() >= before);

        // Cakupan bukan `tenant` diteruskan apa adanya ke store (Q-140).
        let room = AssignmentScope::ExamRoom {
            exam_id: Uuid::from_u128(7),
            room_id: Uuid::from_u128(8),
        };
        manage.assign(&principal(), input(room)).await.unwrap();
        assert_eq!(calls(&fake.assigned)[1].scope, room);
    }

    #[tokio::test]
    async fn daftar_penugasan_berhalaman_cursor() {
        let fake = allowed();
        let manage = manage(&fake);
        let page = manage
            .assignments(&principal(), AssignmentFilter::default(), None, Some(2))
            .await
            .unwrap();
        assert_eq!(page.items.len(), 2);
        let cursor = page.next_cursor.clone().unwrap();
        assert_eq!(cursor, encode_cursor(&AssignmentKey::of(&row(2, "b"))));
        manage
            .assignments(
                &principal(),
                AssignmentFilter::default(),
                Some(&cursor),
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            calls(&fake.assignments_after),
            vec![(None, 3), (Some(AssignmentKey::of(&row(2, "b"))), 51)]
        );
        field_error(
            manage
                .assignments(
                    &principal(),
                    AssignmentFilter::default(),
                    Some("rusak"),
                    None,
                )
                .await,
            "cursor",
        );
    }

    #[tokio::test]
    async fn mode_kebijakan_dan_pencabutan_memakai_use_case_yang_ada() {
        let fake = allowed();
        let manage = manage(&fake);
        let policy = manage
            .set_policy_mode(&principal(), "UJI-01", PolicyMode::Shadow)
            .await
            .unwrap();
        assert_eq!(policy.mode, PolicyMode::Shadow);
        // Kebijakan terkunci ditolak SetPolicyMode tanpa menyentuh store (Q-069).
        let locked = manage
            .set_policy_mode(&principal(), "ABAC-03", PolicyMode::Off)
            .await;
        assert_eq!(locked.err().map(|e| e.code()), Some(ErrorCode::Forbidden));
        manage
            .revoke(
                &principal(),
                RoleAssignmentId::from_uuid(Uuid::from_u128(9)),
            )
            .await
            .unwrap();
        assert_eq!(calls(&fake.store_calls), vec!["mode", "revoke"]);
        assert!(!calls(&fake.events).is_empty());
    }

    #[tokio::test]
    async fn katalog_izin_urut_kunci() {
        let fake = allowed();
        let keys: Vec<&str> = manage(&fake)
            .permissions(&principal())
            .await
            .unwrap()
            .iter()
            .map(|def| def.key)
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted);
        assert_eq!(keys.len(), PERMISSIONS.len());
    }
}
