//! Peran aktif sesi dan profil pengguna terautentikasi (BE §9.4; PRD 3.3, 9; FE §9;
//! Q-071 s.d. Q-077).

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::catalog::SUPPORT_ROLE_KEY;
use domain::authz::constraints::{AssignmentScope, ConstraintCode};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use serde_json::json;
use shared::error::{AppError, FieldError};

use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, Principal, SessionRoleStore, SessionRoles, SetRolesOutcome};
use crate::ports::identity::Account;
use crate::ports::realtime::{AuthzAudience, Event, EventPublisher};
use crate::rbac::violation;

/// Peran sesi impersonasi: peran Support saja, aktif (Q-101). Peran yang belum di-seed adalah galat
/// provisioning.
async fn support_roles<S: SessionRoleStore>(
    store: &S,
    tenant: TenantId,
) -> Result<SessionRoles, AppError> {
    let role = store
        .support_role(tenant)
        .await?
        .ok_or_else(|| AppError::internal("peran support belum di-seed"))?;
    Ok(SessionRoles {
        roles: vec![role],
        role_switch_required: false,
    })
}

fn field(code: &str) -> AppError {
    AppError::validation(vec![FieldError {
        field: "role_ids".to_owned(),
        code: code.to_owned(),
    }])
}

/// `GET /auth/session/roles` (Q-071).
#[derive(Clone)]
pub struct GetSessionRoles<S> {
    store: S,
}

impl<S: SessionRoleStore> GetSessionRoles<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    /// `GET /auth/session/roles`: saat impersonasi hanya peran Support yang aktif (Q-105).
    pub async fn current(&self, who: &Principal) -> Result<SessionRoles, AppError> {
        if who.impersonating {
            return support_roles(&self.store, who.tenant).await;
        }
        self.execute(who.tenant, who.user, who.session).await
    }

    /// Dipakai juga oleh login dan refresh untuk `role_switch_required`.
    pub async fn execute(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> Result<SessionRoles, AppError> {
        Ok(self.store.resolve(tenant, user, session).await?)
    }
}

/// `PUT /auth/session/roles` (BE §9.4, Q-071, Q-075). Daftar kosong → `validation_failed`
/// (`required`); peran yang tidak ditugaskan atau tidak berlaku → `validation_failed` (`invalid`);
/// kombinasi yang melanggar DSD → `constraint_violation` (`dsd`, `constraint_id`). Perubahan
/// diaudit `auth:switch_roles` dengan pelaku (Q-050). Setelah commit, `authz_changed` diterbitkan
/// ke kanal pengguna agar koneksi WebSocket-nya mengevaluasi ulang langganan (Q-086).
#[derive(Clone)]
pub struct SetSessionRoles<S, P> {
    store: S,
    publisher: P,
}

impl<S: SessionRoleStore, P: EventPublisher> SetSessionRoles<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    pub async fn execute(
        &self,
        who: &Principal,
        role_ids: &[RoleId],
        ip: Option<IpAddr>,
    ) -> Result<SessionRoles, AppError> {
        // Sesi impersonasi hanya boleh mengaktifkan peran Support (PRD 3.4 DSD, Q-105).
        if who.impersonating {
            return Err(violation(ConstraintCode::DsdImpersonation, None));
        }
        if role_ids.is_empty() {
            return Err(field("required"));
        }
        let roles: BTreeSet<RoleId> = role_ids.iter().copied().collect();
        let mut audit = AuditEntry::new(Actor::User(who.user), AuditAction::AuthSwitchRoles, ip);
        audit.resource_type = Some("session".to_owned());
        audit.resource_id = Some(who.session.to_string());
        match self
            .store
            .set(who.tenant, who.user, who.session, &roles, &audit)
            .await?
        {
            SetRolesOutcome::Updated(roles) => {
                self.publisher
                    .publish(
                        who.tenant,
                        &Event::AuthzChanged(AuthzAudience::User(who.user)),
                    )
                    .await;
                Ok(roles)
            }
            SetRolesOutcome::InvalidRole => Err(field("invalid")),
            SetRolesOutcome::Dsd { constraint_id } => Err(violation(
                ConstraintCode::Dsd,
                Some(("constraint_id", json!(constraint_id.to_string()))),
            )),
            SetRolesOutcome::SessionNotFound => Err(AppError::not_found("session")),
        }
    }
}

/// Izin efektif satu kunci dengan cakupan-cakupannya (Q-077).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionScopes {
    pub key: String,
    pub scopes: Vec<AssignmentScope>,
}

/// Pengguna di `GET /auth/me`: akun tenant, atau pengguna platform saat impersonasi (Q-105).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: uuid::Uuid,
    pub username: String,
    /// Kode `users.role`, atau `support` saat impersonasi.
    pub role: &'static str,
}

impl From<Account> for Profile {
    fn from(account: Account) -> Self {
        Self {
            id: account.id.as_uuid(),
            username: account.username,
            role: account.role.as_str(),
        }
    }
}

/// Isi `GET /auth/me` (FE §9, Q-077, Q-105).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Me {
    pub user: Profile,
    pub roles: SessionRoles,
    /// Hanya dari peran aktif, urut kunci; cakupan sama tidak diulang.
    pub permissions: Vec<PermissionScopes>,
    /// Akhir sesi impersonasi, untuk banner (PLT-04); `None` di luar impersonasi.
    pub impersonation_ends_at: Option<time::OffsetDateTime>,
}

/// `GET /auth/me`: profil, peran sesi, dan izin efektif peran aktif (Q-076, Q-077).
#[derive(Clone)]
pub struct CurrentUser<S, A> {
    store: S,
    authorizer: A,
}

impl<S: SessionRoleStore, A: Authorizer> CurrentUser<S, A> {
    pub fn new(store: S, authorizer: A) -> Self {
        Self { store, authorizer }
    }

    pub async fn execute(&self, who: &Principal) -> Result<Me, AppError> {
        let account = self
            .store
            .account(who.tenant, who.user)
            .await?
            .ok_or_else(|| AppError::not_found("user"))?;
        let roles = self
            .store
            .resolve(who.tenant, who.user, who.session)
            .await?;
        self.assemble(who, account.into(), roles, None).await
    }

    /// `GET /auth/me` saat impersonasi (Q-105): pengguna platform `username` dengan `role` =
    /// `support`, peran Support aktif, izin peran itu, dan akhir sesi untuk banner.
    pub async fn impersonated(
        &self,
        who: &Principal,
        username: String,
        ends_at: time::OffsetDateTime,
    ) -> Result<Me, AppError> {
        let roles = support_roles(&self.store, who.tenant).await?;
        let user = Profile {
            id: who.user.as_uuid(),
            username,
            role: SUPPORT_ROLE_KEY,
        };
        self.assemble(who, user, roles, Some(ends_at)).await
    }

    async fn assemble(
        &self,
        who: &Principal,
        user: Profile,
        roles: SessionRoles,
        impersonation_ends_at: Option<time::OffsetDateTime>,
    ) -> Result<Me, AppError> {
        let effective = self.authorizer.effective_permissions(who).await?;
        let mut merged: BTreeMap<String, Vec<AssignmentScope>> = BTreeMap::new();
        for grant in effective.grants {
            let scopes = merged.entry(grant.permission).or_default();
            if !scopes.contains(&grant.scope) {
                scopes.push(grant.scope);
            }
        }
        Ok(Me {
            user,
            roles,
            impersonation_ends_at,
            permissions: merged
                .into_iter()
                .map(|(key, scopes)| PermissionScopes { key, scopes })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::sync::Mutex;

    use domain::identity::{UserRole, UserStatus};
    use serde_json::Value;
    use shared::error::ErrorCode;
    use uuid::Uuid;

    use super::*;
    use crate::ports::authz::{
        Action, AuthzPortError, EffectivePermissions, Grant, Resource, SessionRole,
    };

    const IP: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7));

    fn principal() -> Principal {
        Principal {
            tenant: TenantId::from_uuid(Uuid::from_u128(1)),
            user: UserId::from_uuid(Uuid::from_u128(2)),
            session: SessionId::from_uuid(Uuid::from_u128(3)),
            impersonating: false,
            client_ip: IP,
        }
    }

    fn role(n: u128) -> RoleId {
        RoleId::from_uuid(Uuid::from_u128(n))
    }

    fn roles() -> SessionRoles {
        SessionRoles {
            roles: vec![SessionRole {
                id: role(10),
                key: "guru".to_owned(),
                name: "Guru".to_owned(),
                active: true,
            }],
            role_switch_required: false,
        }
    }

    struct Fake {
        outcome: SetRolesOutcome,
        calls: Mutex<Vec<(BTreeSet<RoleId>, AuditEntry)>>,
        events: Mutex<Vec<(TenantId, Event)>>,
    }

    impl Fake {
        fn new(outcome: SetRolesOutcome) -> Self {
            Self {
                outcome,
                calls: Mutex::new(Vec::new()),
                events: Mutex::new(Vec::new()),
            }
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            self.events.lock().unwrap().push((tenant, event.clone()));
        }
    }

    impl SessionRoleStore for &Fake {
        async fn resolve(
            &self,
            _: TenantId,
            _: UserId,
            _: SessionId,
        ) -> Result<SessionRoles, AuthzPortError> {
            Ok(roles())
        }

        async fn set(
            &self,
            _: TenantId,
            _: UserId,
            _: SessionId,
            roles: &BTreeSet<RoleId>,
            audit: &AuditEntry,
        ) -> Result<SetRolesOutcome, AuthzPortError> {
            self.calls
                .lock()
                .unwrap()
                .push((roles.clone(), audit.clone()));
            Ok(self.outcome.clone())
        }

        async fn account(
            &self,
            _: TenantId,
            user: UserId,
        ) -> Result<Option<Account>, AuthzPortError> {
            Ok(Some(Account {
                id: user,
                username: "guru-1".to_owned(),
                role: UserRole::Guru,
                status: UserStatus::Active,
            }))
        }

        async fn support_role(&self, _: TenantId) -> Result<Option<SessionRole>, AuthzPortError> {
            Ok(Some(SessionRole {
                id: role(99),
                key: SUPPORT_ROLE_KEY.to_owned(),
                name: "Support".to_owned(),
                active: true,
            }))
        }
    }

    fn details(err: AppError) -> (ErrorCode, Value) {
        let code = err.code();
        (code, err.public_details())
    }

    #[tokio::test]
    async fn daftar_kosong_dan_peran_tidak_sah_menjadi_validation_failed() {
        let fake = Fake::new(SetRolesOutcome::InvalidRole);
        let use_case = SetSessionRoles::new(&fake, &fake);
        let err = use_case.execute(&principal(), &[], None).await.unwrap_err();
        assert_eq!(
            details(err),
            (
                ErrorCode::ValidationFailed,
                json!({ "fields": [{ "field": "role_ids", "code": "required" }] })
            )
        );
        assert!(fake.calls.lock().unwrap().is_empty());

        let err = use_case
            .execute(&principal(), &[role(10)], None)
            .await
            .unwrap_err();
        assert_eq!(
            details(err),
            (
                ErrorCode::ValidationFailed,
                json!({ "fields": [{ "field": "role_ids", "code": "invalid" }] })
            )
        );
    }

    #[tokio::test]
    async fn dsd_menjadi_constraint_violation_dengan_constraint_id() {
        let id = Uuid::from_u128(0xd5d);
        let fake = Fake::new(SetRolesOutcome::Dsd { constraint_id: id });
        let err = SetSessionRoles::new(&fake, &fake)
            .execute(&principal(), &[role(10), role(11)], None)
            .await
            .unwrap_err();
        assert_eq!(
            details(err),
            (
                ErrorCode::ConstraintViolation,
                json!({ "constraint": "dsd", "constraint_id": id.to_string() })
            )
        );
    }

    #[tokio::test]
    async fn perubahan_diaudit_dengan_pelaku_dan_sesi() {
        let fake = Fake::new(SetRolesOutcome::Updated(roles()));
        let result = SetSessionRoles::new(&fake, &fake)
            .execute(&principal(), &[role(10), role(10)], Some(IP))
            .await
            .unwrap();
        assert_eq!(result, roles());
        let calls = fake.calls.lock().unwrap();
        let (sent, audit) = &calls[0];
        assert_eq!(sent, &BTreeSet::from([role(10)]));
        assert_eq!(audit.action, AuditAction::AuthSwitchRoles);
        assert_eq!(audit.actor, Actor::User(principal().user));
        assert_eq!(audit.resource_type.as_deref(), Some("session"));
        assert_eq!(audit.resource_id, Some(principal().session.to_string()));
        assert_eq!(audit.ip, Some(IP));
        assert_eq!(
            *fake.events.lock().unwrap(),
            [(
                principal().tenant,
                Event::AuthzChanged(AuthzAudience::User(principal().user))
            )]
        );
    }

    #[tokio::test]
    async fn sesi_tidak_ada_menjadi_not_found() {
        let fake = Fake::new(SetRolesOutcome::SessionNotFound);
        let err = SetSessionRoles::new(&fake, &fake)
            .execute(&principal(), &[role(10)], None)
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::NotFound);
        assert!(fake.events.lock().unwrap().is_empty());
    }

    struct Effective(Vec<Grant>);

    impl Authorizer for Effective {
        async fn authorize(&self, _: &Principal, _: Action, _: &Resource) -> Result<(), AppError> {
            Ok(())
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            Ok(EffectivePermissions {
                epoch: 1,
                session_epoch: 0,
                roles: vec![role(10)],
                grants: self.0.clone(),
                valid_until: None,
            })
        }
    }

    fn grant(key: &str, scope: AssignmentScope) -> Grant {
        Grant {
            permission: key.to_owned(),
            role: role(10),
            scope,
            via_admin_branch: false,
            via_curriculum_branch: false,
        }
    }

    #[tokio::test]
    async fn me_menggabungkan_cakupan_per_kunci() {
        let exam = Uuid::from_u128(0xe);
        let fake = Fake::new(SetRolesOutcome::InvalidRole);
        let authorizer = Effective(vec![
            grant("exams:view", AssignmentScope::Tenant),
            grant("exams:monitor", AssignmentScope::Exam { exam_id: exam }),
            grant("exams:view", AssignmentScope::Tenant),
            grant("exams:monitor", AssignmentScope::Tenant),
        ]);
        let me = CurrentUser::new(&fake, authorizer)
            .execute(&principal())
            .await
            .unwrap();
        assert_eq!(me.user.username, "guru-1");
        assert_eq!(me.user.role, "guru");
        assert_eq!(me.impersonation_ends_at, None);
        assert_eq!(me.roles, roles());
        assert_eq!(
            me.permissions,
            [
                PermissionScopes {
                    key: "exams:monitor".to_owned(),
                    scopes: vec![
                        AssignmentScope::Exam { exam_id: exam },
                        AssignmentScope::Tenant
                    ],
                },
                PermissionScopes {
                    key: "exams:view".to_owned(),
                    scopes: vec![AssignmentScope::Tenant],
                },
            ]
        );
    }

    fn impersonating() -> Principal {
        Principal {
            impersonating: true,
            ..principal()
        }
    }

    #[tokio::test]
    async fn impersonasi_hanya_peran_support_dan_tidak_dapat_diganti() {
        let fake = Fake::new(SetRolesOutcome::InvalidRole);
        let current = GetSessionRoles::new(&fake)
            .current(&impersonating())
            .await
            .unwrap();
        assert_eq!(current.roles.len(), 1);
        assert_eq!(current.roles[0].key, SUPPORT_ROLE_KEY);
        assert!(current.roles[0].active);

        let err = SetSessionRoles::new(&fake, &fake)
            .execute(&impersonating(), &[role(99)], Some(IP))
            .await
            .unwrap_err();
        let (code, details) = details(err);
        assert_eq!(code, ErrorCode::ConstraintViolation);
        assert_eq!(details["constraint"], "dsd_impersonation");
        assert!(fake.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn me_impersonasi_memuat_pengguna_platform_dan_akhir_sesi() {
        let fake = Fake::new(SetRolesOutcome::InvalidRole);
        let ends_at = time::OffsetDateTime::UNIX_EPOCH;
        let authorizer = Effective(vec![grant("exams:view", AssignmentScope::Tenant)]);
        let me = CurrentUser::new(&fake, authorizer)
            .impersonated(&impersonating(), "support-1".to_owned(), ends_at)
            .await
            .unwrap();
        assert_eq!(me.user.username, "support-1");
        assert_eq!(me.user.role, SUPPORT_ROLE_KEY);
        assert_eq!(me.user.id, impersonating().user.as_uuid());
        assert_eq!(me.roles.roles[0].key, SUPPORT_ROLE_KEY);
        assert_eq!(me.impersonation_ends_at, Some(ends_at));
        assert_eq!(me.permissions.len(), 1);
    }
}
