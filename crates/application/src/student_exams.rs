//! Daftar, mulai, state, dan paper ujian siswa (PRD STU-01, 04, EXM-03, 04, 9, SEC-001; BE §8.5,
//! §13.1, §13.2; Q-131 dan Q-132 opsi a).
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
//! - **State:** status peserta, saat mulai, dan tenggat untuk semua status (cara klien tahu ia
//!   diblokir atau selesai).
//! - **Paper:** hanya untuk `berlangsung`; status lain → `invalid_transition` dengan
//!   `details.status`. Soal dari urutan tersimpan tanpa kunci jawaban.
//! - **Pelanggaran dan indikasi fokus** (Q-134): bukan peserta → `not_found`; belum pernah mulai
//!   → `invalid_transition` dengan `details.status`; rate limit per peserta terlampaui →
//!   `quota_exceeded` dengan `Retry-After` dan `details.scope = "violation"` (Dragonfly gagal →
//!   dilewati); lalu adapter mencatat dalam satu transaksi. Event dikirim sesudah commit, hanya
//!   untuk laporan yang baru tercatat.

use std::time::Duration;

use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::authz::catalog::perm;
use domain::exam::{DRAFT_STATUS, ExamId, ExamToken};
use domain::exam_time::ExamTime;
use domain::participant::{ParticipantId, ParticipantStatus};
use serde_json::{Value, json};
use shared::error::{AppError, ConflictCode, DenyReason, RateLimitCode, ValidationCode};
use time::OffsetDateTime;

use crate::ports::authz::{Authorizer, ExamRef, Principal, Resource, Target};
use crate::ports::participants::{
    IndicatorOutcome, ParticipantStore, Report, StartOutcome, ViolationOutcome,
};
use crate::ports::realtime::{Event, EventPublisher, ViolationAudience};
use crate::ports::student_exams::{
    Paper, ReportRateLimiter, StudentExam, StudentExamPortError, StudentExamStore, TokenAttempts,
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

/// Aturan waktu ujian bagi siswa ini. Tambahan waktu belum ada (F2-03).
fn exam_time(exam: &StudentExam) -> ExamTime {
    ExamTime {
        starts_at: exam.starts_at,
        ends_at: exam.ends_at,
        duration_minutes: exam.duration_minutes,
        late_cut: exam.late_cut,
        extension_minutes: 0,
    }
}

/// State peserta pada satu ujian (Q-132).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExamState {
    /// `None` bila belum pernah mulai.
    pub participant: Option<ParticipantId>,
    pub status: ParticipantStatus,
    pub started_at: Option<OffsetDateTime>,
    /// Tenggat peserta (BE §13.2 tanpa tambahan waktu); `None` bila belum pernah mulai.
    pub deadline: Option<OffsetDateTime>,
}

impl ExamState {
    fn of(exam: &StudentExam) -> Self {
        Self {
            participant: exam.participant,
            status: exam.status,
            started_at: exam.started_at,
            deadline: exam
                .started_at
                .map(|started_at| exam_time(exam).deadline(started_at)),
        }
    }
}

/// Paper peserta yang sedang mengerjakan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantPaper {
    pub exam: ExamId,
    pub title: String,
    pub participant: ParticipantId,
    pub started_at: OffsetDateTime,
    /// URL media paper berlaku sampai `deadline` + [`domain::participant::PAPER_MEDIA_GRACE`] (BE §14).
    pub deadline: OffsetDateTime,
    pub paper: Paper,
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

/// Hasil laporan pelanggaran (Q-134).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViolationReceipt {
    pub recorded: bool,
    pub strikes: i64,
    pub strike_limit: i64,
    pub status: ParticipantStatus,
}

/// Hasil laporan indikasi fokus (Q-134).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndicatorReceipt {
    pub recorded: bool,
    pub count: i64,
}

/// `invalid_transition` dengan status peserta sekarang.
fn not_running(status: ParticipantStatus) -> AppError {
    AppError::Conflict {
        code: ConflictCode::InvalidTransition,
        details: json!({ "status": status.as_str() }),
    }
}

fn conflict(code: ConflictCode) -> AppError {
    AppError::Conflict {
        code,
        details: json!({}),
    }
}

/// Ujian yang diikuti siswa.
pub struct TakeExams<S, P, T, R, E, A> {
    store: S,
    participants: P,
    attempts: T,
    reports: R,
    events: E,
    authorizer: A,
}

impl<S, P, T, R, E, A> TakeExams<S, P, T, R, E, A>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
    E: EventPublisher,
    A: Authorizer,
{
    pub fn new(
        store: S,
        participants: P,
        attempts: T,
        reports: R,
        events: E,
        authorizer: A,
    ) -> Self {
        Self {
            store,
            participants,
            attempts,
            reports,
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

    /// Ujian `id` bila pelaku pesertanya dan boleh `exams:take` atasnya.
    async fn taken(&self, who: &Principal, id: ExamId) -> Result<StudentExam, AppError> {
        let exam = self
            .store
            .find(who.tenant, who.user, id)
            .await?
            .ok_or(AppError::not_found(ENTITY))?;
        self.authorizer
            .authorize(who, perm::EXAMS_TAKE, &resource(who, &exam))
            .await?;
        Ok(exam)
    }

    /// State peserta pada ujian `id`.
    pub async fn state(&self, who: &Principal, id: ExamId) -> Result<ExamState, AppError> {
        Ok(ExamState::of(&self.taken(who, id).await?))
    }

    /// Paper ujian `id`; hanya bila peserta `berlangsung`.
    pub async fn paper(&self, who: &Principal, id: ExamId) -> Result<ParticipantPaper, AppError> {
        let exam = self.taken(who, id).await?;
        let state = ExamState::of(&exam);
        let (ParticipantStatus::Berlangsung, Some(participant), Some(started_at), Some(deadline)) = (
            state.status,
            state.participant,
            state.started_at,
            state.deadline,
        ) else {
            return Err(not_running(state.status));
        };
        let paper = self.store.paper(who.tenant, participant).await?;
        Ok(ParticipantPaper {
            exam: exam.id,
            title: exam.title,
            participant,
            started_at,
            deadline,
            paper,
        })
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
        let exam = self.taken(who, id).await?;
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
                details: Value::Null,
            });
        }
        if !exam_time(&exam).is_open(now) {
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

    /// Peserta ujian `id` yang sudah pernah mulai dan belum melampaui rate limit laporan.
    async fn reporter(
        &self,
        who: &Principal,
        id: ExamId,
    ) -> Result<(StudentExam, ParticipantId), AppError> {
        let exam = self.taken(who, id).await?;
        let Some(participant) = exam.participant else {
            return Err(not_running(exam.status));
        };
        match self.reports.hit(who.tenant, participant).await {
            Ok(None) => {}
            Ok(Some(left)) => {
                return Err(AppError::RateLimited {
                    code: RateLimitCode::QuotaExceeded,
                    retry_after: retry_after(left),
                    details: json!({ "scope": "violation" }),
                });
            }
            Err(err) => {
                tracing::warn!(
                    participant_id = %participant,
                    error = %err,
                    "rate limit laporan anti-cheat tidak tersedia; dilewati"
                );
            }
        }
        Ok((exam, participant))
    }

    /// Pelaku melaporkan pelanggaran `report` pada ujian `id` (AC-02, AC-03).
    pub async fn report_violation(
        &self,
        who: &Principal,
        id: ExamId,
        report: Report<ViolationKind>,
    ) -> Result<ViolationReceipt, AppError> {
        let (exam, participant) = self.reporter(who, id).await?;
        let outcome = self
            .participants
            .record_violation(who.tenant, participant, report)
            .await
            .map_err(AppError::internal)?;
        let receipt = match outcome {
            ViolationOutcome::Done {
                recorded,
                strikes,
                strike_limit,
                status,
            } => ViolationReceipt {
                recorded,
                strikes,
                strike_limit,
                status,
            },
            ViolationOutcome::Invalid { from } => return Err(not_running(from)),
            ViolationOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        if receipt.recorded {
            for audience in [ViolationAudience::ExamStaff, ViolationAudience::Staff] {
                let event = Event::Violation {
                    audience,
                    exam: id,
                    participant,
                    student: exam.student,
                    kind: report.kind,
                    strikes: receipt.strikes,
                    strike_limit: receipt.strike_limit,
                };
                self.events.publish(who.tenant, &event).await;
            }
            if receipt.status == ParticipantStatus::Diblokir {
                let event = Event::ParticipantStatus {
                    exam: id,
                    participant,
                    student: exam.student,
                    status: ParticipantStatus::Diblokir,
                };
                self.events.publish(who.tenant, &event).await;
            }
        }
        Ok(receipt)
    }

    /// Pelaku melaporkan indikasi fokus `report` pada ujian `id` (AC-04); bukan strike.
    pub async fn report_indicator(
        &self,
        who: &Principal,
        id: ExamId,
        report: Report<IndicatorKind>,
    ) -> Result<IndicatorReceipt, AppError> {
        let (exam, participant) = self.reporter(who, id).await?;
        let outcome = self
            .participants
            .record_indicator(who.tenant, participant, report)
            .await
            .map_err(AppError::internal)?;
        let receipt = match outcome {
            IndicatorOutcome::Done { recorded, count } => IndicatorReceipt { recorded, count },
            IndicatorOutcome::Invalid { from } => return Err(not_running(from)),
            IndicatorOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        if receipt.recorded {
            let event = Event::FocusIndicator {
                exam: id,
                participant,
                student: exam.student,
                kind: report.kind,
                count: receipt.count,
            };
            self.events.publish(who.tenant, &event).await;
        }
        Ok(receipt)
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
            late_cut: false,
            participant: None,
            status: ParticipantStatus::Terjadwal,
            started_at: None,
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
        papers: Mutex<u32>,
        rate_left: Option<Duration>,
        rate_down: bool,
        violation: Option<ViolationOutcome>,
        indicator: Option<IndicatorOutcome>,
        recorded: Mutex<u32>,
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

        async fn paper(
            &self,
            tenant: TenantId,
            participant: ParticipantId,
        ) -> Result<Paper, StudentExamPortError> {
            assert_eq!((tenant, participant), (TENANT, PARTICIPANT));
            *self.papers.lock().unwrap() += 1;
            Ok(Paper::default())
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

        async fn record_violation(
            &self,
            _: TenantId,
            participant: ParticipantId,
            _: Report<ViolationKind>,
        ) -> Result<ViolationOutcome, ParticipantPortError> {
            assert_eq!(participant, PARTICIPANT);
            *self.recorded.lock().unwrap() += 1;
            Ok(self.violation.unwrap_or(ViolationOutcome::NotFound))
        }

        async fn record_indicator(
            &self,
            _: TenantId,
            participant: ParticipantId,
            _: Report<IndicatorKind>,
        ) -> Result<IndicatorOutcome, ParticipantPortError> {
            assert_eq!(participant, PARTICIPANT);
            *self.recorded.lock().unwrap() += 1;
            Ok(self.indicator.unwrap_or(IndicatorOutcome::NotFound))
        }
    }

    impl ReportRateLimiter for &Fake {
        async fn hit(
            &self,
            _: TenantId,
            participant: ParticipantId,
        ) -> Result<Option<Duration>, PortError> {
            assert_eq!(participant, PARTICIPANT);
            if self.rate_down {
                return Err(down());
            }
            Ok(self.rate_left)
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

    fn take(fake: &Fake) -> TakeExams<&Fake, &Fake, &Fake, &Fake, &Fake, &Fake> {
        TakeExams::new(fake, fake, fake, fake, fake, fake)
    }

    /// Peserta `berlangsung` dengan laporan berhasil dicatat.
    fn reporting() -> Fake {
        let mut running = exam(true);
        running.participant = Some(PARTICIPANT);
        running.status = ParticipantStatus::Berlangsung;
        running.started_at = Some(at(NOW));
        let mut fake = fake(vec![running]);
        fake.violation = Some(ViolationOutcome::Done {
            recorded: true,
            strikes: 2,
            strike_limit: 5,
            status: ParticipantStatus::Berlangsung,
        });
        fake.indicator = Some(IndicatorOutcome::Done {
            recorded: true,
            count: 3,
        });
        fake
    }

    fn violation() -> Report<ViolationKind> {
        Report {
            client_event_id: Uuid::from_u128(50),
            kind: ViolationKind::TabHidden,
            occurred_at: at(NOW),
        }
    }

    fn indicator() -> Report<IndicatorKind> {
        Report {
            client_event_id: Uuid::from_u128(51),
            kind: IndicatorKind::RenderStalled,
            occurred_at: at(NOW),
        }
    }

    #[tokio::test]
    async fn pelanggaran_tercatat_menyiarkan_ke_staf_ujian_dan_staf() {
        let fake = reporting();
        let receipt = take(&fake)
            .report_violation(&who(), EXAM, violation())
            .await
            .expect("tercatat");
        assert_eq!(
            receipt,
            ViolationReceipt {
                recorded: true,
                strikes: 2,
                strike_limit: 5,
                status: ParticipantStatus::Berlangsung,
            }
        );
        let published = fake.published.lock().unwrap();
        assert_eq!(
            published.iter().map(Event::topic).collect::<Vec<_>>(),
            vec![format!("exam:{EXAM}:staff"), "staff".to_owned()]
        );
        assert_eq!(published[0].kind(), "violation");
        assert_eq!(published[0].data()["strikes"], 2);
        assert_eq!(published[0].data()["type"], "tab_hidden");
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            vec![("exams:take", Some(GURU))]
        );
    }

    #[tokio::test]
    async fn strike_mencapai_batas_menyiarkan_status_diblokir() {
        let mut fake = reporting();
        fake.violation = Some(ViolationOutcome::Done {
            recorded: true,
            strikes: 5,
            strike_limit: 5,
            status: ParticipantStatus::Diblokir,
        });
        let receipt = take(&fake)
            .report_violation(&who(), EXAM, violation())
            .await
            .expect("tercatat");
        assert_eq!(receipt.status, ParticipantStatus::Diblokir);
        let published = fake.published.lock().unwrap();
        assert_eq!(published.len(), 3);
        assert_eq!(
            published[2],
            Event::ParticipantStatus {
                exam: EXAM,
                participant: PARTICIPANT,
                student: STUDENT,
                status: ParticipantStatus::Diblokir,
            }
        );
    }

    #[tokio::test]
    async fn laporan_duplikat_tanpa_event() {
        let mut fake = reporting();
        fake.violation = Some(ViolationOutcome::Done {
            recorded: false,
            strikes: 5,
            strike_limit: 5,
            status: ParticipantStatus::Diblokir,
        });
        fake.indicator = Some(IndicatorOutcome::Done {
            recorded: false,
            count: 100,
        });
        let receipt = take(&fake)
            .report_violation(&who(), EXAM, violation())
            .await
            .expect("duplikat");
        assert!(!receipt.recorded);
        let receipt = take(&fake)
            .report_indicator(&who(), EXAM, indicator())
            .await
            .expect("batas");
        assert_eq!(
            receipt,
            IndicatorReceipt {
                recorded: false,
                count: 100
            }
        );
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn indikasi_tercatat_menyiarkan_ke_staf_ujian() {
        let fake = reporting();
        let receipt = take(&fake)
            .report_indicator(&who(), EXAM, indicator())
            .await
            .expect("tercatat");
        assert_eq!(
            receipt,
            IndicatorReceipt {
                recorded: true,
                count: 3
            }
        );
        let published = fake.published.lock().unwrap();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].kind(), "focus_indicator");
        assert_eq!(published[0].topic(), format!("exam:{EXAM}:staff"));
        assert_eq!(published[0].data()["count"], 3);
    }

    #[tokio::test]
    async fn laporan_ditolak_bukan_peserta_belum_mulai_atau_tidak_berlangsung() {
        let missing = fake(Vec::new());
        let err = take(&missing)
            .report_violation(&who(), EXAM, violation())
            .await
            .expect_err("bukan peserta");
        assert!(matches!(err, AppError::NotFound { entity: "exam" }));

        let fresh = fake(vec![exam(true)]);
        let err = take(&fresh)
            .report_indicator(&who(), EXAM, indicator())
            .await
            .expect_err("belum mulai");
        assert_eq!(err.public_details(), json!({ "status": "terjadwal" }));
        assert_eq!(*fresh.recorded.lock().unwrap(), 0);

        let mut fake = reporting();
        fake.violation = Some(ViolationOutcome::Invalid {
            from: ParticipantStatus::Selesai,
        });
        let err = take(&fake)
            .report_violation(&who(), EXAM, violation())
            .await
            .expect_err("selesai");
        assert_eq!(err.code(), ErrorCode::InvalidTransition);
        assert_eq!(err.public_details(), json!({ "status": "selesai" }));
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn rate_limit_laporan_429_dan_dilewati_bila_dragonfly_gagal() {
        let mut fake = reporting();
        fake.rate_left = Some(Duration::from_millis(12_500));
        let err = take(&fake)
            .report_violation(&who(), EXAM, violation())
            .await
            .expect_err("terlampaui");
        assert!(matches!(
            err,
            AppError::RateLimited {
                code: RateLimitCode::QuotaExceeded,
                retry_after: 13,
                ..
            }
        ));
        assert_eq!(err.public_details(), json!({ "scope": "violation" }));
        assert_eq!(*fake.recorded.lock().unwrap(), 0);

        fake.rate_left = None;
        fake.rate_down = true;
        let receipt = take(&fake)
            .report_indicator(&who(), EXAM, indicator())
            .await
            .expect("dilewati");
        assert!(receipt.recorded);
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
                retry_after: 62,
                ..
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

    /// Peserta yang mulai pukul 08.20 dengan status `status`.
    fn started(status: ParticipantStatus, late_cut: bool) -> StudentExam {
        StudentExam {
            participant: Some(PARTICIPANT),
            status,
            started_at: Some(at(STARTS + 1200)),
            late_cut,
            ..exam(false)
        }
    }

    #[tokio::test]
    async fn state_belum_mulai_tanpa_tenggat_dan_sesudah_mulai_dengan_tenggat() {
        let before = fake(vec![exam(false)]);
        let state = take(&before).state(&who(), EXAM).await.expect("state");
        assert_eq!(state.status, ParticipantStatus::Terjadwal);
        assert_eq!(
            (state.participant, state.started_at, state.deadline),
            (None, None, None)
        );

        // 08.20 + 90 menit = 09.50; dengan potong keterlambatan 20 menit = 09.30.
        let running = fake(vec![started(ParticipantStatus::Berlangsung, false)]);
        let state = take(&running).state(&who(), EXAM).await.expect("state");
        assert_eq!(state.participant, Some(PARTICIPANT));
        assert_eq!(state.deadline, Some(at(STARTS + 1200 + 90 * 60)));
        let done = fake(vec![started(ParticipantStatus::Selesai, true)]);
        let state = take(&done).state(&who(), EXAM).await.expect("state");
        assert_eq!(state.status, ParticipantStatus::Selesai);
        assert_eq!(state.deadline, Some(at(STARTS + 90 * 60)));
        assert_eq!(
            done.authorized.lock().unwrap().as_slice(),
            &[("exams:take", Some(GURU))]
        );
    }

    #[tokio::test]
    async fn paper_hanya_untuk_peserta_berlangsung() {
        let running = fake(vec![started(ParticipantStatus::Berlangsung, true)]);
        let paper = take(&running).paper(&who(), EXAM).await.expect("paper");
        assert_eq!(paper.participant, PARTICIPANT);
        assert_eq!(paper.started_at, at(STARTS + 1200));
        assert_eq!(paper.deadline, at(STARTS + 90 * 60));
        assert_eq!(paper.title, "PAS Matematika");

        for exam in [
            exam(false),
            started(ParticipantStatus::Diblokir, false),
            started(ParticipantStatus::Selesai, false),
        ] {
            let status = exam.status;
            let other = fake(vec![exam]);
            let err = take(&other)
                .paper(&who(), EXAM)
                .await
                .expect_err("bukan berlangsung");
            let AppError::Conflict { code, details } = err else {
                panic!("409: {err:?}");
            };
            assert_eq!(code, ConflictCode::InvalidTransition);
            assert_eq!(details["status"], status.as_str());
            assert_eq!(*other.papers.lock().unwrap(), 0);
        }
    }

    #[tokio::test]
    async fn state_dan_paper_bukan_peserta_404_dan_tanpa_izin_ditolak() {
        let none = fake(Vec::new());
        assert_eq!(
            take(&none)
                .state(&who(), EXAM)
                .await
                .expect_err("404")
                .code(),
            ErrorCode::NotFound
        );
        let mut denied = fake(vec![started(ParticipantStatus::Berlangsung, false)]);
        denied.denied = true;
        let err = take(&denied).paper(&who(), EXAM).await.expect_err("403");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert_eq!(*denied.papers.lock().unwrap(), 0);
    }

    #[test]
    fn retry_after_dibulatkan_ke_atas_paling_sedikit_satu() {
        assert_eq!(retry_after(Duration::from_secs(900)), 900);
        assert_eq!(retry_after(Duration::from_millis(899_001)), 900);
        assert_eq!(retry_after(Duration::ZERO), 1);
    }
}
