//! Tinjauan akses simetris dan simulasi (BE §9.10; PRD 3.7; Q-080 s.d. Q-083). Semua query hanya
//! untuk pemegang `access:review` (PRD 9). Izin itu dicek lewat [`Authorizer`] atas sumber daya
//! tenant, sebelum masukan lain diperiksa; deklarasi `.perm()` di rute menyusul F0-15.

use domain::authz::catalog::permission;
use domain::identity::{SessionId, UserId};
use shared::error::{AppError, FieldError};
use shared::pagination::{Page, decode_cursor, page_limit};
use uuid::Uuid;

use crate::ports::authz::{Action, Authorizer, Principal, Resource, Target, UserRef};
use crate::ports::review::{
    AccessReview, Divergence, DivergenceFilter, DivergenceKey, Holder, HolderKey,
    RestrictingPolicy, Simulation, UserAccess,
};

pub(crate) fn invalid(fields: &[&str]) -> AppError {
    AppError::validation(
        fields
            .iter()
            .map(|field| FieldError {
                field: (*field).to_owned(),
                code: "invalid".to_owned(),
            })
            .collect(),
    )
}

/// `limit` dan kunci cursor yang sah, atau `validation_failed` untuk keduanya sekaligus.
pub(crate) fn paging<K: serde::de::DeserializeOwned>(
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Result<(Option<K>, u32), AppError> {
    let key = cursor.map(decode_cursor::<K>);
    let limit = page_limit(limit);
    let mut fields = Vec::new();
    if matches!(key, Some(None)) {
        fields.push("cursor");
    }
    if limit.is_none() {
        fields.push("limit");
    }
    match (key, limit) {
        (key, Some(limit)) if fields.is_empty() => Ok((key.flatten(), limit)),
        _ => Err(invalid(&fields)),
    }
}

/// Jawaban "siapa bisa X" (Q-080).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionReview {
    pub permission: Action,
    pub holders: Page<Holder>,
    pub policies: Vec<RestrictingPolicy>,
}

/// Sumber daya Z simulasi. Ujian, peserta, dan paket soal menyusul tugas yang membuat tabelnya
/// (F1-05, F1-08; Q-082).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulatedResource {
    Tenant,
    User(UserId),
}

/// Permintaan "bisakah Y melakukan X pada Z sekarang" (Q-082).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulateCmd {
    pub user: UserId,
    pub permission: String,
    pub resource: SimulatedResource,
}

/// Alasan keputusan simulasi (Q-082).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationReason {
    Allowed,
    /// Ditolak tanpa kebijakan penentu: tidak ada `permit` yang berlaku (RBAC tidak memberi izin).
    NoGrant,
    /// Ditolak oleh kebijakan `forbid`.
    PolicyForbid,
}

impl SimulationReason {
    pub fn of(simulation: &Simulation) -> Self {
        if simulation.allowed {
            Self::Allowed
        } else if simulation.policy_ids.is_empty() {
            Self::NoGrant
        } else {
            Self::PolicyForbid
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::NoGrant => "no_grant",
            Self::PolicyForbid => "policy_forbid",
        }
    }
}

/// Tinjauan akses dan simulasi untuk pemegang `access:review`.
#[derive(Clone)]
pub struct ReviewAccess<R, A> {
    review: R,
    authorizer: A,
}

impl<R: AccessReview, A: Authorizer> ReviewAccess<R, A> {
    pub fn new(review: R, authorizer: A) -> Self {
        Self { review, authorizer }
    }

    async fn permit(&self, who: &Principal) -> Result<(), AppError> {
        let action = permission("access:review")
            .ok_or_else(|| AppError::internal("katalog tanpa access:review"))?;
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    /// Siapa bisa X: penugasan yang memberi `key`, dan kebijakan yang dapat membatasinya.
    pub async fn permission(
        &self,
        who: &Principal,
        key: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<PermissionReview, AppError> {
        self.permit(who).await?;
        let action = permission(key).ok_or_else(|| AppError::not_found("permission"))?;
        let (after, limit) = paging::<HolderKey>(cursor, limit)?;
        let rows = self
            .review
            .holders(
                who.tenant,
                action.key,
                after.as_ref(),
                limit.saturating_add(1),
            )
            .await?;
        let policies = self.review.restricting(who.tenant, action).await?;
        Ok(PermissionReview {
            permission: action,
            holders: Page::from_rows(rows, limit, HolderKey::of),
            policies,
        })
    }

    /// Y bisa apa: semua penugasan Y yang sedang berlaku beserta izinnya.
    pub async fn user(&self, who: &Principal, user: UserId) -> Result<UserAccess, AppError> {
        self.permit(who).await?;
        self.review
            .user_access(who.tenant, user)
            .await?
            .ok_or_else(|| AppError::not_found("user"))
    }

    /// Bisakah Y melakukan X pada Z sekarang: sesi sintetis Y dengan peran aktif seperti saat
    /// login (Q-072), IP dari permintaan, tanpa impersonasi.
    pub async fn simulate(
        &self,
        who: &Principal,
        cmd: &SimulateCmd,
    ) -> Result<(Simulation, SimulationReason), AppError> {
        self.permit(who).await?;
        let action = permission(&cmd.permission).ok_or_else(|| invalid(&["permission"]))?;
        let target = match cmd.resource {
            SimulatedResource::Tenant => Target::Tenant,
            SimulatedResource::User(id) => {
                if !self.review.user_exists(who.tenant, id).await? {
                    return Err(invalid(&["resource"]));
                }
                Target::User(UserRef {
                    id,
                    class_id: None,
                    exam: None,
                })
            }
        };
        let resource = Resource {
            tenant: who.tenant,
            target,
        };
        // Jenis sumber daya yang tidak sesuai action akan selalu ditolak dan menyesatkan.
        if !action.resources.contains(&resource.kind()) {
            return Err(invalid(&["resource"]));
        }
        if !self.review.user_exists(who.tenant, cmd.user).await? {
            return Err(AppError::not_found("user"));
        }
        let subject = Principal {
            tenant: who.tenant,
            user: cmd.user,
            session: SessionId::from_uuid(Uuid::now_v7()),
            impersonating: false,
            client_ip: who.client_ip,
        };
        let simulation = self.review.simulate(&subject, action, &resource).await?;
        let reason = SimulationReason::of(&simulation);
        Ok((simulation, reason))
    }

    /// Divergensi enforce ↔ shadow, terbaru dulu.
    pub async fn divergences(
        &self,
        who: &Principal,
        filter: &DivergenceFilter,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<Divergence>, AppError> {
        self.permit(who).await?;
        let (after, limit) = paging::<DivergenceKey>(cursor, limit)?;
        if after.is_some_and(|key| key.created_at().is_none()) {
            return Err(invalid(&["cursor"]));
        }
        let rows = self
            .review
            .divergences(who.tenant, filter, after.as_ref(), limit.saturating_add(1))
            .await?;
        Ok(Page::from_rows(rows, limit, DivergenceKey::of))
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::authz::constraints::AssignmentScope;
    use domain::authz::policy::PolicyMode;
    use domain::authz::{RoleAssignmentId, RoleId};
    use domain::identity::{UserRole, UserStatus};
    use domain::tenant::TenantId;
    use serde_json::{Value, json};
    use shared::error::ErrorCode;
    use shared::pagination::encode_cursor;
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::{AuthzPortError, EffectivePermissions};
    use crate::ports::review::{RoleRef, UserSummary};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const GURU: UserId = UserId::from_uuid(Uuid::from_u128(3));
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

    fn role(key: &str) -> RoleRef {
        RoleRef {
            id: RoleId::from_uuid(Uuid::from_u128(10)),
            key: key.to_owned(),
            name: key.to_owned(),
        }
    }

    fn holder(n: u128, username: &str) -> Holder {
        Holder {
            assignment: RoleAssignmentId::from_uuid(Uuid::from_u128(n)),
            user: UserSummary {
                id: GURU,
                username: username.to_owned(),
                role: UserRole::Guru,
            },
            assigned_role: role("proktor"),
            source_role: role("pengawas"),
            path: vec!["proktor".to_owned(), "pengawas".to_owned()],
            scope: AssignmentScope::Tenant,
            valid_from: OffsetDateTime::UNIX_EPOCH,
            valid_until: None,
        }
    }

    #[derive(Default)]
    struct Fake {
        simulation: Option<Simulation>,
        holders_after: Mutex<Vec<(Option<HolderKey>, u32)>>,
        simulated: Mutex<Vec<(Principal, &'static str, Resource)>>,
        divergences: Mutex<Vec<(DivergenceFilter, Option<DivergenceKey>, u32)>>,
    }

    impl AccessReview for &Fake {
        async fn holders(
            &self,
            _: TenantId,
            _: &str,
            after: Option<&HolderKey>,
            limit: u32,
        ) -> Result<Vec<Holder>, AuthzPortError> {
            self.holders_after
                .lock()
                .unwrap()
                .push((after.cloned(), limit));
            Ok(vec![holder(1, "a"), holder(2, "b"), holder(3, "c")])
        }

        async fn restricting(
            &self,
            _: TenantId,
            _: Action,
        ) -> Result<Vec<RestrictingPolicy>, AuthzPortError> {
            Ok(vec![RestrictingPolicy {
                id: "ABAC-03".to_owned(),
                mode: PolicyMode::Enforce,
            }])
        }

        async fn user_access(
            &self,
            _: TenantId,
            user: UserId,
        ) -> Result<Option<UserAccess>, AuthzPortError> {
            Ok((user == GURU).then(|| UserAccess {
                user: holder(1, "guru-1").user,
                status: UserStatus::Active,
                assignments: Vec::new(),
            }))
        }

        async fn user_exists(&self, _: TenantId, user: UserId) -> Result<bool, AuthzPortError> {
            Ok(user == GURU || user == ADMIN)
        }

        async fn simulate(
            &self,
            who: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<Simulation, AuthzPortError> {
            self.simulated
                .lock()
                .unwrap()
                .push((*who, action.key, resource.clone()));
            Ok(self.simulation.clone().unwrap_or(Simulation {
                allowed: true,
                rbac_granted: true,
                policy_ids: vec!["BASE".to_owned()],
            }))
        }

        async fn divergences(
            &self,
            _: TenantId,
            filter: &DivergenceFilter,
            after: Option<&DivergenceKey>,
            limit: u32,
        ) -> Result<Vec<Divergence>, AuthzPortError> {
            self.divergences
                .lock()
                .unwrap()
                .push((filter.clone(), after.copied(), limit));
            Ok(Vec::new())
        }
    }

    /// Mengizinkan bila `allow`; mencatat action yang diminta.
    struct Gate {
        allow: bool,
        asked: Mutex<Vec<&'static str>>,
    }

    impl Gate {
        fn new(allow: bool) -> Self {
            Self {
                allow,
                asked: Mutex::new(Vec::new()),
            }
        }
    }

    impl Authorizer for &Gate {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<(), AppError> {
            assert_eq!(resource, &Resource::tenant(TENANT));
            self.asked.lock().unwrap().push(action.key);
            if self.allow {
                Ok(())
            } else {
                Err(AppError::Forbidden {
                    reason: shared::error::DenyReason::Forbidden,
                    details: json!({ "permission": action.key }),
                })
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            unreachable!("tidak dipakai tinjauan akses")
        }
    }

    fn details(err: AppError) -> (ErrorCode, Value) {
        let code = err.code();
        (code, err.public_details())
    }

    fn fields(names: &[&str]) -> (ErrorCode, Value) {
        let fields: Vec<Value> = names
            .iter()
            .map(|field| json!({ "field": field, "code": "invalid" }))
            .collect();
        (ErrorCode::ValidationFailed, json!({ "fields": fields }))
    }

    #[tokio::test]
    async fn tanpa_access_review_ditolak_sebelum_masukan_diperiksa() {
        let fake = Fake::default();
        let gate = Gate::new(false);
        let review = ReviewAccess::new(&fake, &gate);
        let who = principal();
        let err = review
            .permission(&who, "bukan:izin", Some("zz"), Some(0))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert!(review.user(&who, GURU).await.is_err());
        let cmd = SimulateCmd {
            user: GURU,
            permission: "exams:create".to_owned(),
            resource: SimulatedResource::Tenant,
        };
        assert!(review.simulate(&who, &cmd).await.is_err());
        let filter = DivergenceFilter::default();
        assert!(review.divergences(&who, &filter, None, None).await.is_err());
        assert_eq!(*gate.asked.lock().unwrap(), ["access:review"; 4]);
        assert!(fake.holders_after.lock().unwrap().is_empty());
        assert!(fake.simulated.lock().unwrap().is_empty());
        assert!(fake.divergences.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn siapa_bisa_x_dipaginasi_dan_memuat_kebijakan() {
        let fake = Fake::default();
        let gate = Gate::new(true);
        let review = ReviewAccess::new(&fake, &gate);
        let who = principal();

        let err = review.permission(&who, "bukan:izin", None, None).await;
        assert_eq!(
            details(err.unwrap_err()),
            (ErrorCode::NotFound, json!({ "entity": "permission" }))
        );
        let err = review
            .permission(&who, "exams:view", Some("zz"), Some(201))
            .await;
        assert_eq!(details(err.unwrap_err()), fields(&["cursor", "limit"]));

        let page = review
            .permission(&who, "exams:view", None, Some(2))
            .await
            .unwrap();
        assert_eq!(page.permission.key, "exams:view");
        assert_eq!(page.holders.items.len(), 2);
        let key = HolderKey::of(&holder(2, "b"));
        assert_eq!(page.holders.next_cursor, Some(encode_cursor(&key)));
        assert_eq!(page.policies[0].id, "ABAC-03");

        let cursor = encode_cursor(&key);
        review
            .permission(&who, "exams:view", Some(&cursor), None)
            .await
            .unwrap();
        assert_eq!(
            *fake.holders_after.lock().unwrap(),
            [(None, 3), (Some(key), 51)]
        );
    }

    #[tokio::test]
    async fn y_bisa_apa_pengguna_tidak_ada_404() {
        let fake = Fake::default();
        let gate = Gate::new(true);
        let review = ReviewAccess::new(&fake, &gate);
        assert_eq!(
            review.user(&principal(), GURU).await.unwrap().user.username,
            "guru-1"
        );
        let missing = UserId::from_uuid(Uuid::from_u128(99));
        assert_eq!(
            details(review.user(&principal(), missing).await.unwrap_err()),
            (ErrorCode::NotFound, json!({ "entity": "user" }))
        );
    }

    #[tokio::test]
    async fn simulasi_memakai_sesi_sintetis_dan_memvalidasi_masukan() {
        let fake = Fake::default();
        let gate = Gate::new(true);
        let review = ReviewAccess::new(&fake, &gate);
        let who = principal();
        let cmd = |permission: &str, resource| SimulateCmd {
            user: GURU,
            permission: permission.to_owned(),
            resource,
        };

        let err = review
            .simulate(&who, &cmd("bukan:izin", SimulatedResource::Tenant))
            .await;
        assert_eq!(details(err.unwrap_err()), fields(&["permission"]));
        // `exams:view` bersumber daya ujian, bukan tenant.
        let err = review
            .simulate(&who, &cmd("exams:view", SimulatedResource::Tenant))
            .await;
        assert_eq!(details(err.unwrap_err()), fields(&["resource"]));
        let stranger = UserId::from_uuid(Uuid::from_u128(98));
        let err = review
            .simulate(
                &who,
                &cmd("credentials:reset", SimulatedResource::User(stranger)),
            )
            .await;
        assert_eq!(details(err.unwrap_err()), fields(&["resource"]));
        let err = review
            .simulate(
                &who,
                &SimulateCmd {
                    user: stranger,
                    ..cmd("exams:create", SimulatedResource::Tenant)
                },
            )
            .await;
        assert_eq!(
            details(err.unwrap_err()),
            (ErrorCode::NotFound, json!({ "entity": "user" }))
        );

        let (simulation, reason) = review
            .simulate(
                &who,
                &cmd("credentials:reset", SimulatedResource::User(ADMIN)),
            )
            .await
            .unwrap();
        assert!(simulation.allowed);
        assert_eq!(reason, SimulationReason::Allowed);
        let simulated = fake.simulated.lock().unwrap();
        let (subject, action, resource) = &simulated[0];
        assert_eq!(subject.user, GURU);
        assert_ne!(subject.session, who.session);
        assert!(!subject.impersonating);
        assert_eq!(subject.client_ip, IP);
        assert_eq!(*action, "credentials:reset");
        assert_eq!(
            resource.target,
            Target::User(UserRef {
                id: ADMIN,
                class_id: None,
                exam: None,
            })
        );
    }

    #[test]
    fn alasan_simulasi() {
        let of = |allowed, ids: &[&str]| {
            SimulationReason::of(&Simulation {
                allowed,
                rbac_granted: allowed,
                policy_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
            })
            .as_str()
        };
        assert_eq!(of(true, &["BASE"]), "allowed");
        assert_eq!(of(false, &[]), "no_grant");
        assert_eq!(of(false, &["ABAC-03"]), "policy_forbid");
    }

    #[tokio::test]
    async fn divergensi_dengan_filter_dan_cursor() {
        let fake = Fake::default();
        let gate = Gate::new(true);
        let review = ReviewAccess::new(&fake, &gate);
        let filter = DivergenceFilter {
            policy_id: Some("ABAC-02".to_owned()),
            ..DivergenceFilter::default()
        };
        let key = DivergenceKey {
            created_at_micros: 1_765_000_000_000_000,
            id: Uuid::from_u128(5),
        };
        let page = review
            .divergences(&principal(), &filter, Some(&encode_cursor(&key)), Some(10))
            .await
            .unwrap();
        assert!(page.items.is_empty());
        assert_eq!(page.next_cursor, None);
        assert_eq!(
            *fake.divergences.lock().unwrap(),
            [(filter.clone(), Some(key), 11)]
        );
        let broken = DivergenceKey {
            created_at_micros: i64::MAX,
            id: Uuid::from_u128(5),
        };
        let err = review
            .divergences(&principal(), &filter, Some(&encode_cursor(&broken)), None)
            .await;
        assert_eq!(details(err.unwrap_err()), fields(&["cursor"]));
    }
}
