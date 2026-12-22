//! Daftar dan mulai ujian siswa (PRD STU-01, 04, EXM-03, 04; BE §8.5, §13.1; Q-131 opsi a).
//!
//! - **Daftar:** semua ujian tempat siswa menjadi peserta. Token hanya disertakan bila
//!   `hide_token` mati (EXM-03). Butuh grant `exams:take`.
//! - **Mulai:** pemeriksaan berurutan: bukan peserta → `not_found` (`exam`); baris peserta dibuat;
//!   percobaan token terblokir → `token_rate_limited` dengan `Retry-After`; di luar jendela sesi →
//!   `exam_not_open`; token salah → penghitung naik, `token_invalid`; lalu `terjadwal` berpindah
//!   `start`, `berlangsung` dilanjutkan tanpa perpindahan, `diblokir`/`selesai` →
//!   `invalid_transition`. Perpindahan `start` menyiarkan `participant_status` ke staf ujian
//!   sesudah commit. Penghitung token tanpa cadangan: bila Dragonfly gagal, mulai ditolak
//!   `internal_error` seperti login siswa (gagal tertutup, Q-040).

use std::time::Duration;

use domain::authz::catalog::perm;
use domain::exam::{DRAFT_STATUS, ExamId, ExamToken};
use domain::participant::{ParticipantId, ParticipantStatus};
use serde_json::{Value, json};
use shared::error::{AppError, ConflictCode, DenyReason, RateLimitCode, ValidationCode};
use time::OffsetDateTime;

use crate::ports::authz::{Authorizer, ExamRef, Principal, Resource, Target};
use crate::ports::participants::{ParticipantStore, StartOutcome};
use crate::ports::realtime::{Event, EventPublisher};
use crate::ports::student_exams::{
    StudentExam, StudentExamPortError, StudentExamStore, TokenAttempts,
};

impl From<StudentExamPortError> for AppError {
    fn from(err: StudentExamPortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama entitas di galat `not_found`.
const ENTITY: &str = "exam";

/// Satu ujian di daftar siswa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedExam {
    pub exam: StudentExam,
    /// `None` bila `hide_token` menyala (EXM-03).
    pub token: Option<ExamToken>,
}

/// Hasil mulai ujian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub participant: ParticipantId,
    pub status: ParticipantStatus,
    pub started_at: OffsetDateTime,
}

/// Sumber daya Cedar ujian siswa.
fn resource(who: &Principal, exam: &StudentExam) -> Resource {
    Resource {
        tenant: who.tenant,
        target: Target::Exam(ExamRef {
            id: exam.id.as_uuid(),
            owner: exam.created_by,
            status: DRAFT_STATUS.to_owned(),
            class_id: None,
            subject_id: Some(exam.subject_id.as_uuid()),
        }),
    }
}

/// Detik `Retry-After`, dibulatkan ke atas dan paling sedikit 1.
fn retry_after(left: Duration) -> u32 {
    let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    u32::try_from(secs.max(1)).unwrap_or(u32::MAX)
}

fn conflict(code: ConflictCode) -> AppError {
    AppError::Conflict {
        code,
        details: json!({}),
    }
}

/// Ujian yang diikuti siswa.
pub struct TakeExams<S, P, T, E, A> {
    store: S,
    participants: P,
    attempts: T,
    events: E,
    authorizer: A,
}

impl<S, P, T, E, A> TakeExams<S, P, T, E, A>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    E: EventPublisher,
    A: Authorizer,
{
    pub fn new(store: S, participants: P, attempts: T, events: E, authorizer: A) -> Self {
        Self {
            store,
            participants,
            attempts,
            events,
            authorizer,
        }
    }

    /// Ujian tempat pelaku menjadi peserta; tanpa grant `exams:take` ditolak `forbidden`.
    pub async fn list(&self, who: &Principal) -> Result<Vec<ListedExam>, AppError> {
        let effective = self.authorizer.effective_permissions(who).await?;
        if !effective
            .grants
            .iter()
            .any(|grant| grant.permission == perm::EXAMS_TAKE.key)
        {
            return Err(AppError::Forbidden {
                reason: DenyReason::Forbidden,
                details: json!({ "permission": perm::EXAMS_TAKE.key }),
            });
        }
        Ok(self
            .store
            .list(who.tenant, who.user)
            .await?
            .into_iter()
            .map(|exam| ListedExam {
                token: (!exam.hide_token).then(|| exam.token.clone()),
                exam,
            })
            .collect())
    }

    /// Pelaku menekan Mulai pada ujian `id` dengan token `token` pada waktu server `now`.
    pub async fn start(
        &self,
        who: &Principal,
        id: ExamId,
        token: &str,
        now: OffsetDateTime,
    ) -> Result<Started, AppError> {
        let tenant = who.tenant;
        let exam = self
            .store
            .find(tenant, who.user, id)
            .await?
            .ok_or(AppError::not_found(ENTITY))?;
        self.authorizer
            .authorize(who, perm::EXAMS_TAKE, &resource(who, &exam))
            .await?;
        let participant = self
            .participants
            .ensure(tenant, id, exam.student)
            .await
            .map_err(AppError::internal)?
            .ok_or(AppError::not_found(ENTITY))?;
        if let Some(left) = self
            .attempts
            .locked_for(tenant, participant)
            .await
            .map_err(AppError::internal)?
        {
            return Err(AppError::RateLimited {
                code: RateLimitCode::TokenRateLimited,
                retry_after: retry_after(left),
            });
        }
        if now < exam.starts_at || now > exam.ends_at {
            return Err(conflict(ConflictCode::ExamNotOpen));
        }
        if !exam.token.matches(token) {
            self.attempts
                .record_failure(tenant, participant)
                .await
                .map_err(AppError::internal)?;
            return Err(AppError::Validation {
                code: ValidationCode::TokenInvalid,
                fields: Vec::new(),
                details: Value::Null,
            });
        }
        self.attempts
            .clear(tenant, participant)
            .await
            .map_err(AppError::internal)?;
        let started_at = match self
            .participants
            .start(tenant, participant, who.user)
            .await
            .map_err(AppError::internal)?
        {
            StartOutcome::Started { started_at } => {
                let event = Event::ParticipantStatus {
                    exam: id,
                    participant,
                    student: exam.student,
                    status: ParticipantStatus::Berlangsung,
                };
                self.events.publish(tenant, &event).await;
                started_at
            }
            StartOutcome::Resumed { started_at } => started_at,
            StartOutcome::Invalid { .. } => return Err(conflict(ConflictCode::InvalidTransition)),
            StartOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        Ok(Started {
            participant,
            status: ParticipantStatus::Berlangsung,
            started_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::authz::RoleId;
    use domain::authz::constraints::AssignmentScope;
    use domain::identity::{SessionId, UserId};
    use domain::master::SubjectId;
    use domain::participant::{ParticipantActor, ParticipantEvent};
    use domain::student::StudentId;
    use domain::tenant::TenantId;
    use shared::error::ErrorCode;
    use uuid::Uuid;

    use super::*;
    use crate::ports::authz::{Action, EffectivePermissions, Grant};
    use crate::ports::identity::PortError;
    use crate::ports::participants::{ParticipantPortError, TransitionOutcome};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const SISWA: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const GURU: UserId = UserId::from_uuid(Uuid::from_u128(3));
    const EXAM: ExamId = ExamId::from_uuid(Uuid::from_u128(4));
    const STUDENT: StudentId = StudentId::from_uuid(Uuid::from_u128(5));
    const PARTICIPANT: ParticipantId = ParticipantId::from_uuid(Uuid::from_u128(6));
    const TOKEN: &str = "042424";

    /// Detik sejak pukul 00.00 hari ujian (zona UTC).
    fn at(secs: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(secs)
    }

    /// Jendela sesi 08.00–10.00; sekarang 08.30.
    const STARTS: i64 = 8 * 3600;
    const ENDS: i64 = 10 * 3600;
    const NOW: i64 = 8 * 3600 + 1800;

    fn who() -> Principal {
        Principal {
            tenant: TENANT,
            user: SISWA,
            session: SessionId::from_uuid(Uuid::from_u128(7)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn exam(hide_token: bool) -> StudentExam {
        StudentExam {
            id: EXAM,
            student: STUDENT,
            title: "PAS Matematika".to_owned(),
            subject_id: SubjectId::from_uuid(Uuid::from_u128(8)),
            subject_name: "Matematika".to_owned(),
            exam_type_name: "PAS".to_owned(),
            duration_minutes: 90,
            question_count: 40,
            religion_filter: None,
            session_slot_name: "Sesi 1".to_owned(),
            starts_at: at(STARTS),
            ends_at: at(ENDS),
            status: ParticipantStatus::Terjadwal,
            hide_token,
            token: ExamToken::from_number(42_424),
            created_by: GURU,
        }
    }

    /// Penyimpanan, peserta, penghitung token, penerbit event, dan otorisasi palsu sekaligus.
    #[derive(Default)]
    struct Fake {
        exams: Vec<StudentExam>,
        take_granted: bool,
        denied: bool,
        locked: Option<Duration>,
        attempts_down: bool,
        outcome: Option<StartOutcome>,
        failures: Mutex<u32>,
        cleared: Mutex<u32>,
        ensured: Mutex<u32>,
        started: Mutex<Vec<UserId>>,
        published: Mutex<Vec<Event>>,
        authorized: Mutex<Vec<(&'static str, Option<UserId>)>>,
    }

    fn fake(exams: Vec<StudentExam>) -> Fake {
        Fake {
            exams,
            take_granted: true,
            outcome: Some(StartOutcome::Started {
                started_at: at(NOW),
            }),
            ..Fake::default()
        }
    }

    fn down() -> PortError {
        PortError::new("dragonfly tidak tersedia")
    }

    impl StudentExamStore for &Fake {
        async fn list(
            &self,
            tenant: TenantId,
            user: UserId,
        ) -> Result<Vec<StudentExam>, StudentExamPortError> {
            assert_eq!((tenant, user), (TENANT, SISWA));
            Ok(self.exams.clone())
        }

        async fn find(
            &self,
            _: TenantId,
            _: UserId,
            exam: ExamId,
        ) -> Result<Option<StudentExam>, StudentExamPortError> {
            Ok(self.exams.iter().find(|e| e.id == exam).cloned())
        }
    }

    impl ParticipantStore for &Fake {
        async fn ensure(
            &self,
            _: TenantId,
            exam: ExamId,
            student: StudentId,
        ) -> Result<Option<ParticipantId>, ParticipantPortError> {
            assert_eq!((exam, student), (EXAM, STUDENT));
            *self.ensured.lock().unwrap() += 1;
            Ok(Some(PARTICIPANT))
        }

        async fn transition(
            &self,
            _: TenantId,
            _: ParticipantId,
            _: ParticipantEvent,
            _: ParticipantActor,
        ) -> Result<TransitionOutcome, ParticipantPortError> {
            unreachable!("mulai memakai start")
        }

        async fn start(
            &self,
            _: TenantId,
            participant: ParticipantId,
            actor: UserId,
        ) -> Result<StartOutcome, ParticipantPortError> {
            assert_eq!(participant, PARTICIPANT);
            self.started.lock().unwrap().push(actor);
            Ok(self.outcome.unwrap_or(StartOutcome::NotFound))
        }
    }

    impl TokenAttempts for &Fake {
        async fn locked_for(
            &self,
            _: TenantId,
            participant: ParticipantId,
        ) -> Result<Option<Duration>, PortError> {
            assert_eq!(participant, PARTICIPANT);
            if self.attempts_down {
                return Err(down());
            }
            Ok(self.locked)
        }

        async fn record_failure(&self, _: TenantId, _: ParticipantId) -> Result<(), PortError> {
            *self.failures.lock().unwrap() += 1;
            Ok(())
        }

        async fn clear(&self, _: TenantId, _: ParticipantId) -> Result<(), PortError> {
            *self.cleared.lock().unwrap() += 1;
            Ok(())
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            assert_eq!(tenant, TENANT);
            self.published.lock().unwrap().push(event.clone());
        }
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<(), AppError> {
            let owner = match &resource.target {
                Target::Exam(exam) => Some(exam.owner),
                _ => None,
            };
            self.authorized.lock().unwrap().push((action.key, owner));
            if self.denied {
                return Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({}),
                });
            }
            Ok(())
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            let grants = if self.take_granted {
                vec![Grant {
                    permission: "exams:take".to_owned(),
                    role: RoleId::from_uuid(Uuid::from_u128(9)),
                    scope: AssignmentScope::Tenant,
                    via_admin_branch: false,
                    via_curriculum_branch: false,
                }]
            } else {
                Vec::new()
            };
            Ok(EffectivePermissions {
                epoch: 1,
                session_epoch: 1,
                roles: Vec::new(),
                grants,
                valid_until: None,
            })
        }
    }

    fn take(fake: &Fake) -> TakeExams<&Fake, &Fake, &Fake, &Fake, &Fake> {
        TakeExams::new(fake, fake, fake, fake, fake)
    }

    async fn start_at(fake: &Fake, token: &str, now: i64) -> Result<Started, AppError> {
        take(fake).start(&who(), EXAM, token, at(now)).await
    }

    #[tokio::test]
    async fn daftar_menyertakan_token_hanya_bila_hide_token_mati() {
        let mut hidden = exam(true);
        hidden.id = ExamId::from_uuid(Uuid::from_u128(40));
        let fake = fake(vec![exam(false), hidden]);
        let listed = take(&fake).list(&who()).await.expect("daftar");
        assert_eq!(
            listed.iter().map(|l| l.token.is_some()).collect::<Vec<_>>(),
            vec![true, false]
        );
        assert_eq!(listed[0].token.as_ref().map(ExamToken::as_str), Some(TOKEN));

        let ungranted = Fake {
            exams: vec![exam(false)],
            ..Fake::default()
        };
        let err = take(&ungranted).list(&who()).await.expect_err("tanpa izin");
        assert_eq!(err.code(), ErrorCode::Forbidden);
    }

    #[tokio::test]
    async fn bukan_peserta_404_tanpa_membuat_baris() {
        let fake = fake(Vec::new());
        let err = start_at(&fake, TOKEN, NOW)
            .await
            .expect_err("bukan peserta");
        assert!(matches!(err, AppError::NotFound { entity: "exam" }));
        assert_eq!(*fake.ensured.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn mulai_memeriksa_izin_pada_ujian() {
        let mut fake = fake(vec![exam(true)]);
        fake.denied = true;
        let err = start_at(&fake, TOKEN, NOW).await.expect_err("ditolak");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            vec![("exams:take", Some(GURU))]
        );
        assert_eq!(*fake.ensured.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn terblokir_429_dengan_sisa_waktu_sebelum_token_diperiksa() {
        let mut fake = fake(vec![exam(true)]);
        fake.locked = Some(Duration::from_millis(61_200));
        let err = start_at(&fake, "salah", NOW).await.expect_err("terblokir");
        assert!(matches!(
            err,
            AppError::RateLimited {
                code: RateLimitCode::TokenRateLimited,
                retry_after: 62
            }
        ));
        assert_eq!(*fake.failures.lock().unwrap(), 0);
        assert!(fake.started.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn di_luar_jendela_409_tanpa_menghitung_token() {
        let fake = fake(vec![exam(true)]);
        for now in [STARTS - 1, ENDS + 1] {
            let err = start_at(&fake, "salah", now).await.expect_err("tertutup");
            assert!(matches!(
                err,
                AppError::Conflict {
                    code: ConflictCode::ExamNotOpen,
                    ..
                }
            ));
        }
        start_at(&fake, TOKEN, STARTS).await.expect("tepat dibuka");
        start_at(&fake, TOKEN, ENDS).await.expect("tepat ditutup");
        assert_eq!(*fake.failures.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn token_salah_422_dan_dihitung_token_benar_menghapus_penghitung() {
        let fake = fake(vec![exam(true)]);
        let err = start_at(&fake, "000000", NOW).await.expect_err("salah");
        assert!(matches!(
            err,
            AppError::Validation {
                code: ValidationCode::TokenInvalid,
                ..
            }
        ));
        assert_eq!(*fake.failures.lock().unwrap(), 1);
        assert!(fake.started.lock().unwrap().is_empty());

        let started = start_at(&fake, " 042424 ", NOW).await.expect("mulai");
        assert_eq!(
            started,
            Started {
                participant: PARTICIPANT,
                status: ParticipantStatus::Berlangsung,
                started_at: at(NOW),
            }
        );
        assert_eq!(*fake.cleared.lock().unwrap(), 1);
        assert_eq!(*fake.started.lock().unwrap(), vec![SISWA]);
        assert_eq!(
            *fake.published.lock().unwrap(),
            vec![Event::ParticipantStatus {
                exam: EXAM,
                participant: PARTICIPANT,
                student: STUDENT,
                status: ParticipantStatus::Berlangsung,
            }]
        );
    }

    #[tokio::test]
    async fn melanjutkan_tanpa_siaran_dan_diblokir_atau_selesai_409() {
        let earlier = at(STARTS + 300);
        let mut fake = fake(vec![exam(false)]);
        fake.outcome = Some(StartOutcome::Resumed {
            started_at: earlier,
        });
        let started = start_at(&fake, TOKEN, NOW).await.expect("lanjut");
        assert_eq!(started.started_at, earlier);
        assert!(fake.published.lock().unwrap().is_empty());

        fake.outcome = Some(StartOutcome::Invalid {
            from: ParticipantStatus::Selesai,
        });
        let err = start_at(&fake, TOKEN, NOW).await.expect_err("selesai");
        assert!(matches!(
            err,
            AppError::Conflict {
                code: ConflictCode::InvalidTransition,
                ..
            }
        ));
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn penghitung_token_gagal_menolak_mulai() {
        let mut fake = fake(vec![exam(true)]);
        fake.attempts_down = true;
        let err = start_at(&fake, TOKEN, NOW)
            .await
            .expect_err("gagal tertutup");
        assert_eq!(err.code(), ErrorCode::InternalError);
        assert!(fake.started.lock().unwrap().is_empty());
    }

    #[test]
    fn retry_after_dibulatkan_ke_atas_paling_sedikit_satu() {
        assert_eq!(retry_after(Duration::from_secs(900)), 900);
        assert_eq!(retry_after(Duration::from_millis(899_001)), 900);
        assert_eq!(retry_after(Duration::ZERO), 1);
    }
}
