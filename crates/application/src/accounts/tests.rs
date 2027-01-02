use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;

use domain::identity::SessionId;
use domain::master::ClassId;
use serde_json::json;
use shared::error::ErrorCode;
use uuid::Uuid;

use super::*;
use crate::ports::authz::{Action, EffectivePermissions};
use crate::ports::identity::PortError;

const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
const OPERATOR: UserId = UserId::from_uuid(Uuid::from_u128(2));
const CLASS: Uuid = Uuid::from_u128(3);
const STUDENT: UserId = UserId::from_uuid(Uuid::from_u128(11));
const TEACHER: UserId = UserId::from_uuid(Uuid::from_u128(12));
const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(13));
const MISSING: UserId = UserId::from_uuid(Uuid::from_u128(14));

fn principal() -> Principal {
    Principal {
        tenant: TENANT,
        user: OPERATOR,
        session: SessionId::from_uuid(Uuid::from_u128(4)),
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
    }
}

#[derive(Default)]
struct Fake {
    allow: Vec<&'static str>,
    suspended: bool,
    /// Akun yang sedang terkunci.
    locked: HashSet<UserId>,
    authorized: Mutex<Vec<(&'static str, Resource)>>,
    /// Entri audit yang diserahkan ke store, per permintaan.
    requests: Mutex<Vec<Vec<(UserId, AuditEntry)>>>,
}

impl Authorizer for &Fake {
    async fn authorize(
        &self,
        _: &Principal,
        action: Action,
        resource: &Resource,
    ) -> Result<(), AppError> {
        self.authorized
            .lock()
            .unwrap()
            .push((action.key, resource.clone()));
        let reason = if self.suspended {
            DenyReason::TenantSuspended
        } else if self.allow.contains(&action.key) {
            return Ok(());
        } else {
            DenyReason::Forbidden
        };
        Err(AppError::Forbidden {
            reason,
            details: json!({ "permission": action.key }),
        })
    }

    async fn effective_permissions(&self, _: &Principal) -> Result<EffectivePermissions, AppError> {
        unreachable!()
    }
}

impl AccountStore for &Fake {
    async fn find(
        &self,
        _: TenantId,
        ids: &[UserId],
    ) -> Result<HashMap<UserId, UnlockableAccount>, PortError> {
        let account = |class_id, locked_role| UnlockableAccount {
            class_id,
            locked_role,
        };
        Ok([
            (STUDENT, account(Some(ClassId::from_uuid(CLASS)), false)),
            (TEACHER, account(None, false)),
            (ADMIN, account(None, true)),
        ]
        .into_iter()
        .filter(|(id, _)| ids.contains(id))
        .collect())
    }

    async fn unlock(
        &self,
        _: TenantId,
        accounts: &[(UserId, AuditEntry)],
    ) -> Result<HashSet<UserId>, PortError> {
        self.requests.lock().unwrap().push(accounts.to_vec());
        Ok(accounts
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| self.locked.contains(id))
            .collect())
    }
}

fn texts(ids: &[UserId]) -> Vec<String> {
    ids.iter().map(ToString::to_string).collect()
}

#[tokio::test]
async fn operator_membuka_siswa_dan_guru_tetapi_bukan_admin() {
    let fake = Fake {
        allow: vec!["accounts:unlock"],
        locked: HashSet::from([STUDENT, TEACHER, ADMIN]),
        ..Fake::default()
    };
    let done = UnlockAccounts::new(&fake, &fake)
        .execute(
            &principal(),
            &texts(&[MISSING, ADMIN, TEACHER, STUDENT, STUDENT]),
        )
        .await
        .expect("buka kunci");
    assert_eq!(done.processed, [STUDENT, TEACHER]);
    assert_eq!(
        done.skipped,
        [
            (ADMIN, UnlockSkip::Forbidden),
            (MISSING, UnlockSkip::NotFound)
        ]
    );

    // Izin diperiksa pada akunnya, lengkap dengan kelas siswa.
    let authorized = fake.authorized.lock().unwrap();
    assert_eq!(
        authorized[0],
        (
            "accounts:unlock",
            Resource {
                tenant: TENANT,
                target: Target::User(UserRef {
                    id: STUDENT,
                    class_id: Some(CLASS),
                    exam: None,
                }),
            }
        )
    );
    // Akun yang dilewati tidak sampai ke store; tiap entri audit menyebut pelaku dan akunnya.
    let requests = fake.requests.lock().unwrap();
    let entries: Vec<_> = requests[0]
        .iter()
        .map(|(id, entry)| {
            (
                *id,
                entry.actor,
                entry.action,
                entry.resource_type.as_deref(),
                entry.resource_id.clone(),
            )
        })
        .collect();
    let entry = |id: UserId| {
        (
            id,
            Actor::User(OPERATOR),
            AuditAction::UserUnlock,
            Some("user"),
            Some(id.to_string()),
        )
    };
    assert_eq!(entries, [entry(STUDENT), entry(TEACHER)]);
}

#[tokio::test]
async fn admin_membuka_akun_berperan_terkunci_dan_yang_tidak_terkunci_dilewati() {
    let fake = Fake {
        allow: vec!["accounts:unlock", "access:manage"],
        locked: HashSet::from([ADMIN]),
        ..Fake::default()
    };
    let done = UnlockAccounts::new(&fake, &fake)
        .execute(&principal(), &texts(&[STUDENT, ADMIN, MISSING]))
        .await
        .expect("buka kunci");
    assert_eq!(done.processed, [ADMIN]);
    assert_eq!(
        done.skipped,
        [
            (STUDENT, UnlockSkip::NotLocked),
            (MISSING, UnlockSkip::NotFound)
        ]
    );
}

#[tokio::test]
async fn tenant_ditangguhkan_menolak_seluruh_permintaan() {
    let fake = Fake {
        suspended: true,
        locked: HashSet::from([STUDENT]),
        ..Fake::default()
    };
    let err = UnlockAccounts::new(&fake, &fake)
        .execute(&principal(), &texts(&[STUDENT]))
        .await
        .expect_err("ditolak");
    assert_eq!(err.code(), ErrorCode::TenantSuspended);
    assert!(fake.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn pilihan_1_sampai_200_akun() {
    let fake = Fake {
        allow: vec!["accounts:unlock"],
        ..Fake::default()
    };
    let unlock = UnlockAccounts::new(&fake, &fake);
    let many = |count: u128| {
        (0..count)
            .map(|n| Uuid::from_u128(1000 + n).to_string())
            .collect::<Vec<_>>()
    };
    for (ids, code) in [
        (Vec::new(), "required"),
        (vec!["bukan-uuid".to_owned()], "invalid"),
        (many(201), "invalid"),
    ] {
        let err = unlock
            .execute(&principal(), &ids)
            .await
            .expect_err("tidak sah");
        let AppError::Validation { fields, .. } = &err else {
            panic!("bukan galat isian: {err:?}");
        };
        assert_eq!(fields[0].field, "user_ids");
        assert_eq!(fields[0].code, code);
    }
    let done = unlock
        .execute(&principal(), &many(200))
        .await
        .expect("200 akun");
    assert_eq!(done.skipped.len(), 200);
}
