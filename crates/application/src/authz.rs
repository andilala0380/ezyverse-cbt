//! Mode kebijakan dan kedaluwarsa penugasan (BE §9.7, §9.8, §12; PRD 3.8; Q-047, Q-064, Q-069).
//! Rute API kebijakan menyusul di F0-28.

use std::net::IpAddr;

use domain::audit::{Actor, AuditAction};
use domain::authz::policy::{BASE_POLICY, PolicyMode, is_locked};
use domain::tenant::TenantId;
use serde_json::json;
use shared::error::{AppError, DenyReason};
use time::{Duration, OffsetDateTime};

use crate::ports::audit::AuditEntry;
use crate::ports::authz::{AuthzEpochs, AuthzPortError, PolicyModeStore, SetModeOutcome};
use crate::ports::realtime::{EventPublisher, publish_authz_changed};

impl From<AuthzPortError> for AppError {
    fn from(err: AuthzPortError) -> Self {
        AppError::internal(err)
    }
}

/// Permintaan [`SetPolicyMode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetPolicyModeCmd {
    pub tenant: TenantId,
    pub actor: Actor,
    pub policy_id: String,
    pub mode: PolicyMode,
    pub ip: Option<IpAddr>,
}

/// Mengubah mode satu kebijakan untuk satu tenant (BE §9.7, Q-069). Kebijakan terkunci (BASE,
/// ABAC-01 s.d. 04) ditolak `forbidden`; kebijakan yang tidak dimuat `not_found`. Setiap perubahan
/// menaikkan `authz_epoch`, diaudit dengan pelaku (Q-050), lalu `authz_changed` di-publish.
#[derive(Clone)]
pub struct SetPolicyMode<S, P> {
    store: S,
    publisher: P,
}

impl<S: PolicyModeStore, P: EventPublisher> SetPolicyMode<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    pub async fn execute(&self, cmd: SetPolicyModeCmd) -> Result<(), AppError> {
        let tenant = cmd.tenant;
        if set_policy_mode(&self.store, cmd).await? {
            publish_authz_changed(&self.publisher, tenant).await;
        }
        Ok(())
    }
}

/// [`SetPolicyMode`] tanpa `authz_changed`, untuk `ezcbt-migrator policy-shadow` yang tidak terhubung
/// ke Dragonfly (ADR-0037). `false` bila mode itu sudah terpasang.
pub async fn set_policy_mode<S: PolicyModeStore>(
    store: &S,
    cmd: SetPolicyModeCmd,
) -> Result<bool, AppError> {
    if cmd.policy_id == BASE_POLICY || is_locked(&cmd.policy_id) {
        return Err(AppError::Forbidden {
            reason: DenyReason::Forbidden,
            details: json!({ "policy_id": cmd.policy_id }),
        });
    }
    let mut audit = AuditEntry::new(cmd.actor, AuditAction::AccessManage, cmd.ip);
    audit.resource_type = Some("authz_policy".to_owned());
    audit.resource_id = Some(cmd.policy_id.clone());
    audit
        .details
        .insert("mode".to_owned(), json!(cmd.mode.as_str()));
    match store
        .set_mode(cmd.tenant, &cmd.policy_id, cmd.mode, &audit)
        .await?
    {
        SetModeOutcome::Updated => Ok(true),
        SetModeOutcome::Unchanged => Ok(false),
        SetModeOutcome::UnknownPolicy => Err(AppError::not_found("policy")),
    }
}

/// Interval jadwal `assignment_expiry` (BE §12).
pub const EXPIRY_INTERVAL: Duration = Duration::minutes(5);

/// Jendela yang diperiksa setiap jalan: dua kali interval, agar jalan yang terlambat tidak
/// melewatkan batas masa berlaku. Kenaikan epoch ganda tidak berbahaya.
pub const EXPIRY_LOOKBACK: Duration = Duration::minutes(10);

/// Job `assignment_expiry` (BE §12, Q-047): menaikkan `authz_epoch` tenant yang punya penugasan
/// mulai atau berakhir dalam [`EXPIRY_LOOKBACK`] terakhir, lalu mem-publish `authz_changed`.
#[derive(Clone)]
pub struct ExpireAssignments<S, P> {
    store: S,
    publisher: P,
}

impl<S: AuthzEpochs, P: EventPublisher> ExpireAssignments<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self { store, publisher }
    }

    /// Mengembalikan jumlah tenant yang epoch-nya dinaikkan. Galat satu tenant tidak menghentikan
    /// tenant lain; galat pertama dikembalikan setelah semua tenant diperiksa.
    pub async fn execute(&self, now: OffsetDateTime) -> Result<usize, AppError> {
        let since = now - EXPIRY_LOOKBACK;
        let mut bumped = 0;
        let mut first_error = None;
        for tenant in self.store.tenants().await? {
            match self.store.bump_if_assignments_changed(tenant, since).await {
                Ok(true) => {
                    bumped += 1;
                    publish_authz_changed(&self.publisher, tenant).await;
                }
                Ok(false) => {}
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        match first_error {
            Some(error) => Err(error.into()),
            None => Ok(bumped),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::identity::UserId;
    use uuid::Uuid;

    use super::*;
    use crate::ports::realtime::{AuthzAudience, Event};

    fn tenant(n: u128) -> TenantId {
        TenantId::from_uuid(Uuid::from_u128(n))
    }

    #[derive(Default)]
    struct FakePublisher(Mutex<Vec<(TenantId, Event)>>);

    impl EventPublisher for &FakePublisher {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            self.0.lock().unwrap().push((tenant, event.clone()));
        }
    }

    struct FakeModes {
        outcome: SetModeOutcome,
        calls: Mutex<Vec<(String, PolicyMode, AuditEntry)>>,
    }

    impl FakeModes {
        fn new(outcome: SetModeOutcome) -> Self {
            Self {
                outcome,
                calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl PolicyModeStore for &FakeModes {
        async fn set_mode(
            &self,
            _tenant: TenantId,
            policy_id: &str,
            mode: PolicyMode,
            audit: &AuditEntry,
        ) -> Result<SetModeOutcome, AuthzPortError> {
            self.calls
                .lock()
                .unwrap()
                .push((policy_id.to_owned(), mode, audit.clone()));
            Ok(self.outcome)
        }
    }

    fn cmd(policy_id: &str) -> SetPolicyModeCmd {
        SetPolicyModeCmd {
            tenant: tenant(1),
            actor: Actor::User(UserId::from_uuid(Uuid::from_u128(9))),
            policy_id: policy_id.to_owned(),
            mode: PolicyMode::Shadow,
            ip: None,
        }
    }

    fn authz_changed(tenant: TenantId) -> Vec<(TenantId, Event)> {
        vec![
            (tenant, Event::AuthzChanged(AuthzAudience::Staff)),
            (tenant, Event::AuthzChanged(AuthzAudience::Internal)),
        ]
    }

    #[tokio::test]
    async fn kebijakan_terkunci_ditolak_forbidden_tanpa_menulis() {
        let store = FakeModes::new(SetModeOutcome::Updated);
        let publisher = FakePublisher::default();
        let uc = SetPolicyMode::new(&store, &publisher);
        for id in ["BASE", "ABAC-01", "ABAC-02", "ABAC-03", "ABAC-04"] {
            let err = uc.execute(cmd(id)).await.unwrap_err();
            assert!(
                matches!(&err, AppError::Forbidden { reason: DenyReason::Forbidden, details }
                    if details["policy_id"] == id),
                "{id}: {err:?}"
            );
        }
        assert!(store.calls.lock().unwrap().is_empty());
        assert!(publisher.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn perubahan_diaudit_dan_authz_changed_dipublish() {
        let store = FakeModes::new(SetModeOutcome::Updated);
        let publisher = FakePublisher::default();
        SetPolicyMode::new(&store, &publisher)
            .execute(cmd("ABAC-05"))
            .await
            .unwrap();
        let calls = store.calls.lock().unwrap();
        let (id, mode, audit) = &calls[0];
        assert_eq!((id.as_str(), *mode), ("ABAC-05", PolicyMode::Shadow));
        assert_eq!(audit.action, AuditAction::AccessManage);
        assert_eq!(
            audit.actor,
            Actor::User(UserId::from_uuid(Uuid::from_u128(9)))
        );
        assert_eq!(audit.resource_type.as_deref(), Some("authz_policy"));
        assert_eq!(audit.resource_id.as_deref(), Some("ABAC-05"));
        assert_eq!(audit.details["mode"], "shadow");
        assert_eq!(*publisher.0.lock().unwrap(), authz_changed(tenant(1)));
    }

    #[tokio::test]
    async fn tidak_dikenal_not_found_dan_tidak_berubah_tanpa_event() {
        let store = FakeModes::new(SetModeOutcome::UnknownPolicy);
        let publisher = FakePublisher::default();
        let err = SetPolicyMode::new(&store, &publisher)
            .execute(cmd("ABAC-99"))
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::NotFound { entity: "policy" }));

        let store = FakeModes::new(SetModeOutcome::Unchanged);
        SetPolicyMode::new(&store, &publisher)
            .execute(cmd("ABAC-05"))
            .await
            .unwrap();
        assert!(publisher.0.lock().unwrap().is_empty());
    }

    struct FakeEpochs {
        changed: Vec<TenantId>,
        failing: Vec<TenantId>,
        since: Mutex<Vec<OffsetDateTime>>,
    }

    impl AuthzEpochs for &FakeEpochs {
        async fn tenants(&self) -> Result<Vec<TenantId>, AuthzPortError> {
            Ok(vec![tenant(1), tenant(2), tenant(3)])
        }

        async fn bump_if_assignments_changed(
            &self,
            tenant: TenantId,
            since: OffsetDateTime,
        ) -> Result<bool, AuthzPortError> {
            self.since.lock().unwrap().push(since);
            if self.failing.contains(&tenant) {
                return Err(AuthzPortError::new("db"));
            }
            Ok(self.changed.contains(&tenant))
        }
    }

    #[tokio::test]
    async fn kedaluwarsa_menaikkan_epoch_tenant_yang_berubah_saja() {
        let store = FakeEpochs {
            changed: vec![tenant(2)],
            failing: vec![],
            since: Mutex::new(Vec::new()),
        };
        let publisher = FakePublisher::default();
        let now = OffsetDateTime::UNIX_EPOCH + Duration::days(1);
        let bumped = ExpireAssignments::new(&store, &publisher)
            .execute(now)
            .await
            .unwrap();
        assert_eq!(bumped, 1);
        assert_eq!(*publisher.0.lock().unwrap(), authz_changed(tenant(2)));
        assert!(
            store
                .since
                .lock()
                .unwrap()
                .iter()
                .all(|since| *since == now - Duration::minutes(10))
        );
    }

    #[tokio::test]
    async fn galat_satu_tenant_tidak_menghentikan_tenant_lain() {
        let store = FakeEpochs {
            changed: vec![tenant(3)],
            failing: vec![tenant(1)],
            since: Mutex::new(Vec::new()),
        };
        let publisher = FakePublisher::default();
        let result = ExpireAssignments::new(&store, &publisher)
            .execute(OffsetDateTime::UNIX_EPOCH)
            .await;
        assert!(matches!(result, Err(AppError::Internal(_))));
        assert_eq!(store.since.lock().unwrap().len(), 3);
        assert_eq!(*publisher.0.lock().unwrap(), authz_changed(tenant(3)));
    }
}
