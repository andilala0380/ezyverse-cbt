use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;

use domain::identity::{SessionId, UserId};
use domain::master::ClassId;
use domain::tenant::TenantId;
use shared::error::ErrorCode;

use super::*;
use crate::ports::authz::{Action, EffectivePermissions};
use crate::ports::students::{SealedCredentials, StudentPortError};

const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
const OPERATOR: UserId = UserId::from_uuid(Uuid::from_u128(2));
const SESSION: SessionId = SessionId::from_uuid(Uuid::from_u128(4));
const KEY: Uuid = Uuid::from_u128(5);
/// Kelas dalam dan di luar cakupan pelaku.
const OURS: ClassId = ClassId::from_uuid(Uuid::from_u128(6));
const THEIRS: ClassId = ClassId::from_uuid(Uuid::from_u128(7));
const ANI: StudentId = StudentId::from_uuid(Uuid::from_u128(11));
const BUDI: StudentId = StudentId::from_uuid(Uuid::from_u128(12));
const CITRA: StudentId = StudentId::from_uuid(Uuid::from_u128(13));
const MISSING: StudentId = StudentId::from_uuid(Uuid::from_u128(14));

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

/// Ani dan Budi di [`OURS`], Citra di [`THEIRS`]. Sesi Budi dibiarkan (sedang ujian).
#[derive(Default)]
struct Fake {
    denied: bool,
    suspended: bool,
    authorized: Mutex<Vec<(&'static str, Resource)>>,
    issued: Mutex<Vec<StudentId>>,
    saved: Mutex<Vec<NewCredentials>>,
    /// Hash isi dan hasil kunci [`KEY`].
    stored: Mutex<Option<([u8; 32], ResetDone)>>,
    released: Mutex<Vec<UserId>>,
    ended: Mutex<Vec<(UserId, Vec<SessionId>)>>,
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
            Target::User(UserRef { class_id, .. }) if *class_id == Some(OURS.as_uuid())
        );
        let reason = if self.suspended {
            DenyReason::TenantSuspended
        } else if in_scope && !self.denied {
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

impl CardIssuer for &Fake {
    async fn issue(
        &self,
        _: TenantId,
        students: &[StudentId],
    ) -> Result<Vec<(StudentId, SealedCredentials)>, StudentPortError> {
        self.issued.lock().unwrap().extend(students);
        let sealed = |student: &StudentId| SealedCredentials {
            password_hash: format!("hash-rahasia-{student}"),
            card_password_enc: b"ciphertext-rahasia".to_vec(),
        };
        Ok(students.iter().map(|id| (*id, sealed(id))).collect())
    }
}

impl KickedSessions for &Fake {
    async fn release(&self, _: TenantId, user: UserId) -> Result<(), AppError> {
        self.released.lock().unwrap().push(user);
        Ok(())
    }

    async fn ended(&self, _: TenantId, user: UserId, sessions: &[SessionId]) {
        self.ended.lock().unwrap().push((user, sessions.to_vec()));
    }
}

impl StudentCredentialStore for &Fake {
    async fn find(
        &self,
        _: TenantId,
        ids: &[StudentId],
    ) -> Result<HashMap<StudentId, CardHolder>, StudentPortError> {
        Ok([(ANI, OURS), (BUDI, OURS), (CITRA, THEIRS)]
            .into_iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(id, class)| {
                let user = user(id);
                (id, CardHolder { user, class })
            })
            .collect())
    }

    async fn replay(
        &self,
        _: TenantId,
        request: &IdempotentRequest,
    ) -> Result<Option<ResetOutcome>, StudentPortError> {
        assert_eq!((request.key, request.user), (KEY, OPERATOR));
        Ok(self.stored.lock().unwrap().as_ref().map(|(hash, done)| {
            match *hash == request.request_hash {
                true => ResetOutcome::Replayed(done.clone()),
                false => ResetOutcome::KeyConflict,
            }
        }))
    }

    async fn reset<F, Fut>(
        &self,
        _: TenantId,
        request: &IdempotentRequest,
        new: &[NewCredentials],
        skipped: &[(StudentId, ResetSkip)],
        release: F,
    ) -> Result<ResetOutcome, AppError>
    where
        F: Fn(UserId) -> Fut + Send + Sync,
        Fut: Future<Output = Result<(), AppError>> + Send,
    {
        self.saved.lock().unwrap().extend(new.iter().cloned());
        let processed: Vec<_> = new.iter().map(|new| new.student).collect();
        let (kept, out): (Vec<_>, Vec<_>) = processed.iter().partition(|id| **id == BUDI);
        let mut ended = Vec::new();
        for student in out {
            release(user(student)).await?;
            ended.push((user(student), vec![SESSION]));
        }
        let done = ResetDone {
            processed,
            skipped: skipped.to_vec(),
            sessions_kept: kept,
        };
        *self.stored.lock().unwrap() = Some((request.request_hash, done.clone()));
        Ok(ResetOutcome::Done { done, ended })
    }
}

async fn reset(fake: &Fake, ids: &[StudentId]) -> Result<ResetDone, AppError> {
    let ids: Vec<_> = ids.iter().map(ToString::to_string).collect();
    ResetCredentials::new(fake, fake, fake, fake)
        .execute(&principal(), KEY, &ids)
        .await
}

#[tokio::test]
async fn siswa_dalam_cakupan_diganti_dan_yang_lain_dilewati_dengan_alasan() {
    let fake = Fake::default();
    let done = reset(&fake, &[MISSING, CITRA, BUDI, ANI, ANI])
        .await
        .expect("reset");
    assert_eq!(
        done,
        ResetDone {
            processed: vec![ANI, BUDI],
            skipped: vec![
                (CITRA, ResetSkip::Forbidden),
                (MISSING, ResetSkip::NotFound)
            ],
            sessions_kept: vec![BUDI],
        }
    );

    // Izin diperiksa pada akun siswa beserta kelasnya; siswa yang ditolak tidak dibuatkan password.
    let authorized = fake.authorized.lock().unwrap();
    assert_eq!(authorized.len(), 3);
    assert_eq!(
        authorized[0],
        (
            "credentials:reset",
            Resource {
                tenant: TENANT,
                target: Target::User(UserRef {
                    id: user(ANI),
                    class_id: Some(OURS.as_uuid()),
                    exam: None,
                }),
            }
        )
    );
    assert_eq!(*fake.issued.lock().unwrap(), [ANI, BUDI]);

    // Hanya sesi Ani yang berakhir.
    assert_eq!(*fake.released.lock().unwrap(), [user(ANI)]);
    assert_eq!(*fake.ended.lock().unwrap(), [(user(ANI), vec![SESSION])]);
}

#[tokio::test]
async fn audit_menyebut_pelaku_dan_siswa_tanpa_password() {
    let fake = Fake::default();
    reset(&fake, &[ANI]).await.expect("reset");
    let saved = fake.saved.lock().unwrap();
    let [new] = saved.as_slice() else {
        panic!("satu siswa: {saved:?}");
    };
    assert_eq!(new.audit.actor, Actor::User(OPERATOR));
    assert_eq!(new.audit.action, AuditAction::CredentialsReset);
    assert_eq!(new.audit.resource_type.as_deref(), Some("student"));
    assert_eq!(new.audit.resource_id, Some(ANI.to_string()));
    let shown = format!("{new:?}");
    assert!(!shown.contains("rahasia"), "{shown}");
}

#[tokio::test]
async fn kiriman_ulang_tidak_membuat_password_lagi_dan_isi_lain_ditolak() {
    let fake = Fake::default();
    let first = reset(&fake, &[ANI, BUDI]).await.expect("pertama");
    // Urutan dan ID ganda bukan perbedaan isi.
    let again = reset(&fake, &[BUDI, ANI, BUDI]).await.expect("ulang");
    assert_eq!(again, first);
    let other = reset(&fake, &[ANI]).await.expect_err("isi lain");
    assert_eq!(other.code(), ErrorCode::IdempotencyConflict);
    assert_eq!(fake.issued.lock().unwrap().len(), 2);
    assert_eq!(fake.ended.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn tanpa_izin_semua_dilewati_dan_tenant_ditangguhkan_menolak_permintaan() {
    let denied = Fake {
        denied: true,
        ..Fake::default()
    };
    let done = reset(&denied, &[ANI, BUDI]).await.expect("dilewati");
    assert!(done.processed.is_empty());
    assert_eq!(
        done.skipped,
        [(ANI, ResetSkip::Forbidden), (BUDI, ResetSkip::Forbidden)]
    );
    assert!(denied.saved.lock().unwrap().is_empty());

    let suspended = Fake {
        suspended: true,
        ..Fake::default()
    };
    let err = reset(&suspended, &[MISSING, ANI])
        .await
        .expect_err("ditangguhkan");
    assert_eq!(err.code(), ErrorCode::TenantSuspended);
    assert!(suspended.issued.lock().unwrap().is_empty());
}

#[tokio::test]
async fn jumlah_dan_bentuk_id_diperiksa() {
    let fake = Fake::default();
    let many = |n: u128| {
        (0..n)
            .map(|i| StudentId::from_uuid(Uuid::from_u128(1000 + i)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        reset(&fake, &many(200))
            .await
            .expect("200 siswa")
            .skipped
            .len(),
        200
    );
    for ids in [many(0), many(201)] {
        let err = reset(&fake, &ids).await.expect_err("jumlah");
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
    }
    let err = ResetCredentials::new(&fake, &fake, &fake, &fake)
        .execute(&principal(), KEY, &["bukan-uuid".to_owned()])
        .await
        .expect_err("bentuk");
    assert_eq!(err.code(), ErrorCode::ValidationFailed);
}
