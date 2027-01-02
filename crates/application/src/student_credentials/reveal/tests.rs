use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;

use domain::identity::{SessionId, UserId};
use domain::student::{CardPassword, StudentId};
use domain::tenant::TenantId;
use shared::error::{DenyReason, ErrorCode};
use uuid::Uuid;

use super::*;
use crate::ports::authz::{Action, EffectivePermissions, Resource, Target, UserRef};
use crate::ports::student_credentials::{CardHolder, SealedCard};
use crate::ports::students::StudentPortError;

const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
const OPERATOR: UserId = UserId::from_uuid(Uuid::from_u128(2));
/// Dua kelas dalam cakupan pelaku dan satu di luarnya.
const X1: ClassId = ClassId::from_uuid(Uuid::from_u128(6));
const X2: ClassId = ClassId::from_uuid(Uuid::from_u128(7));
const THEIRS: ClassId = ClassId::from_uuid(Uuid::from_u128(8));
const ANI: StudentId = StudentId::from_uuid(Uuid::from_u128(11));
const BUDI: StudentId = StudentId::from_uuid(Uuid::from_u128(12));
const CITRA: StudentId = StudentId::from_uuid(Uuid::from_u128(13));
const DEWI: StudentId = StudentId::from_uuid(Uuid::from_u128(14));
/// Datanya rusak.
const EKO: StudentId = StudentId::from_uuid(Uuid::from_u128(15));
const MISSING: StudentId = StudentId::from_uuid(Uuid::from_u128(16));
const ALL: [(StudentId, ClassId); 5] = [
    (ANI, X1),
    (BUDI, X2),
    (CITRA, X1),
    (DEWI, THEIRS),
    (EKO, X2),
];

fn principal() -> Principal {
    Principal {
        tenant: TENANT,
        user: OPERATOR,
        session: SessionId::from_uuid(Uuid::from_u128(3)),
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
    }
}

/// Akun siswa: ID siswa + 100.
fn user(student: StudentId) -> UserId {
    UserId::from_uuid(Uuid::from_u128(student.as_uuid().as_u128() + 100))
}

fn password(student: StudentId) -> CardPassword {
    CardPassword::stored(format!("rahasia-{student}"))
}

#[derive(Default)]
struct Fake {
    suspended: bool,
    audit_fails: bool,
    authorized: Mutex<Vec<(&'static str, Resource)>>,
    opened: Mutex<Vec<StudentId>>,
    audits: Mutex<Vec<AuditEntry>>,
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
        let in_scope = matches!(
            &resource.target,
            Target::User(UserRef { class_id, .. }) if *class_id != Some(THEIRS.as_uuid())
        );
        let reason = if self.suspended {
            DenyReason::TenantSuspended
        } else if in_scope {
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

impl CardVault for &Fake {
    async fn sealed(
        &self,
        tenant: TenantId,
        ids: &[StudentId],
    ) -> Result<HashMap<StudentId, SealedCard>, StudentPortError> {
        assert_eq!(tenant, TENANT);
        Ok(ALL
            .into_iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(id, class)| {
                let holder = CardHolder {
                    user: user(id),
                    class,
                };
                let password = id.as_uuid().as_bytes().to_vec();
                (id, SealedCard { holder, password })
            })
            .collect())
    }

    async fn open(
        &self,
        _: TenantId,
        cards: &[(StudentId, SealedCard)],
    ) -> Result<HashMap<StudentId, CardPassword>, StudentPortError> {
        let ids: Vec<_> = cards.iter().map(|(id, _)| *id).collect();
        self.opened.lock().unwrap().extend(&ids);
        Ok(ids
            .into_iter()
            .filter(|id| *id != EKO)
            .map(|id| (id, password(id)))
            .collect())
    }

    async fn record(&self, _: TenantId, entries: &[AuditEntry]) -> Result<(), StudentPortError> {
        if self.audit_fails {
            return Err(StudentPortError::new("audit tidak dapat ditulis"));
        }
        self.audits.lock().unwrap().extend_from_slice(entries);
        Ok(())
    }
}

async fn reveal(fake: &Fake, ids: &[StudentId]) -> Result<RevealDone, AppError> {
    let ids: Vec<_> = ids.iter().map(ToString::to_string).collect();
    RevealCardPasswords::new(fake, fake)
        .execute(&principal(), &ids)
        .await
}

#[tokio::test]
async fn password_dalam_cakupan_dibuka_dan_yang_lain_dilewati_dengan_alasan() {
    let fake = Fake::default();
    let done = reveal(&fake, &[MISSING, EKO, DEWI, CITRA, BUDI, ANI, ANI])
        .await
        .expect("dibuka");
    assert_eq!(
        done,
        RevealDone {
            credentials: [ANI, BUDI, CITRA].map(|id| (id, password(id))).to_vec(),
            skipped: vec![
                (DEWI, RevealSkip::Forbidden),
                (EKO, RevealSkip::Unreadable),
                (MISSING, RevealSkip::NotFound),
            ],
        }
    );
    // Izin diperiksa pada akun siswa beserta kelasnya; yang ditolak tidak pernah dibuka.
    let authorized = fake.authorized.lock().unwrap();
    assert_eq!(authorized.len(), 5);
    assert_eq!(
        authorized[0],
        (
            "credentials:decrypt",
            Resource {
                tenant: TENANT,
                target: Target::User(UserRef {
                    id: user(ANI),
                    class_id: Some(X1.as_uuid()),
                    exam: None,
                }),
            }
        )
    );
    assert_eq!(*fake.opened.lock().unwrap(), [ANI, BUDI, CITRA, EKO]);
}

#[tokio::test]
async fn satu_audit_per_kelas_dengan_jumlah_yang_dibuka_tanpa_password() {
    let fake = Fake::default();
    let done = reveal(&fake, &ALL.map(|(id, _)| id)).await.expect("dibuka");
    let audits = fake.audits.lock().unwrap();
    let seen: Vec<_> = audits
        .iter()
        .map(|entry| {
            assert_eq!(entry.actor, Actor::User(OPERATOR));
            assert_eq!(entry.action, AuditAction::CredentialsDecrypt);
            assert_eq!(entry.ip, Some(IpAddr::V4(Ipv4Addr::LOCALHOST)));
            assert_eq!(entry.resource_type.as_deref(), Some("class"));
            let details = serde_json::Value::Object(entry.details.clone());
            (entry.resource_id.clone().expect("kelas"), details)
        })
        .collect();
    // Eko (X-2) rusak dan Dewi di luar cakupan: tidak dihitung.
    assert_eq!(
        seen,
        [
            (X1.to_string(), json!({ "students": 2 })),
            (X2.to_string(), json!({ "students": 1 })),
        ]
    );
    for shown in [format!("{audits:?}"), format!("{done:?}")] {
        assert!(!shown.contains("rahasia"), "{shown}");
    }
}

#[tokio::test]
async fn audit_gagal_berarti_tidak_ada_password() {
    let fake = Fake {
        audit_fails: true,
        ..Fake::default()
    };
    let err = reveal(&fake, &[ANI]).await.expect_err("audit gagal");
    assert_eq!(err.code(), ErrorCode::InternalError);
}

#[tokio::test]
async fn tidak_ada_yang_dibuka_tidak_menulis_audit() {
    let fake = Fake::default();
    let done = reveal(&fake, &[DEWI, EKO, MISSING])
        .await
        .expect("dilewati");
    assert!(done.credentials.is_empty());
    assert_eq!(done.skipped.len(), 3);
    assert!(fake.audits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn tenant_ditangguhkan_menolak_seluruh_permintaan() {
    let fake = Fake {
        suspended: true,
        ..Fake::default()
    };
    let err = reveal(&fake, &[ANI, MISSING])
        .await
        .expect_err("ditangguhkan");
    assert_eq!(err.code(), ErrorCode::TenantSuspended);
    assert!(fake.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn jumlah_siswa_dibatasi() {
    let fake = Fake::default();
    let many = |n: u128| {
        (0..n)
            .map(|i| StudentId::from_uuid(Uuid::from_u128(1000 + i)))
            .collect::<Vec<_>>()
    };
    let done = reveal(&fake, &many(200)).await.expect("200 siswa");
    assert_eq!(done.skipped.len(), 200);
    for ids in [many(0), many(201)] {
        let err = reveal(&fake, &ids).await.expect_err("jumlah");
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
    }
}
