//! Daftar, mulai, state, paper, dan jawaban ujian siswa (PRD STU-01, 04, 05, EXM-03, 04, 10, 9,
//! SEC-001; BE §8.5, §13.1–§13.3; Q-131, Q-132, dan Q-145 opsi a).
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
//!   diblokir atau selesai), dengan jawaban tersimpan dan teguran yang belum dikonfirmasi selama
//!   `berlangsung` atau `diblokir`.
//! - **Saya Mengerti** (ADR-0028): tanpa syarat status, sehingga konfirmasi dari antrean offline
//!   tetap tercatat setelah ujian dikumpulkan. Teguran siswa lain → `not_found` (`warning`).
//! - **Paper:** hanya untuk `berlangsung`; status lain → `invalid_transition` dengan
//!   `details.status`. Soal dari urutan tersimpan tanpa kunci jawaban.
//! - **Simpan jawaban** (Q-145): izin `answers:save`, bukan `exams:take`, agar tetap berlaku saat
//!   tenant ditangguhkan (ABAC-03). Bukan peserta → `not_found`; tidak `berlangsung` →
//!   `invalid_transition` dengan `details.status`; di luar batas simpan → `time_over`. Versi yang
//!   tidak lebih baru bukan galat. Isi jawaban tidak pernah dicatat ke log.
//! - **Submit** (Q-146): izin `exams:submit`, juga saat tenant ditangguhkan. Penyimpanan memeriksa
//!   kunci idempoten, status, lalu batas submit, dan menilai dalam transaksi yang sama; kiriman ulang
//!   dibalas hasil pertama tanpa event. Nilai hanya keluar ke siswa bila *Tampil Nilai* aktif
//!   (STU-12), juga di daftar ujian.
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
use domain::media::MediaAssetId;
use domain::participant::{MonitorStatus, ParticipantId, ParticipantStatus};
use domain::warning::WarningId;
use serde_json::{Value, json};
use shared::error::{
    AppError, ConflictCode, DenyReason, FieldError, RateLimitCode, ValidationCode,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::ports::authz::{
    Action, Authorizer, ExamRef, ParticipantRef, Principal, Resource, Target,
};
use crate::ports::job_runs::IdempotentRequest;
use crate::ports::participants::{
    IndicatorOutcome, ParticipantStore, Report, StartOutcome, SubmitOutcome, ViolationOutcome,
};
use crate::ports::realtime::{Event, EventPublisher, StaffAudience};
use crate::ports::student_exams::{
    AnswerDraft, AnswerResult, Paper, PendingWarning, ReportRateLimiter, SaveOutcome, SavedAnswer,
    StudentExam, StudentExamPortError, StudentExamStore, TokenAttempts,
};
use crate::progress::ProgressLog;
use crate::upload_job::request_hash;

impl From<StudentExamPortError> for AppError {
    fn from(err: StudentExamPortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama entitas di galat `not_found`.
const ENTITY: &str = "exam";

/// Rute submit yang ikut di-hash bersama ID ujian (`request_hash`, ADR-0011).
pub const SUBMIT_ROUTE: &str = "POST /api/v1/student/exams/{id}/submit";

/// Satu ujian di daftar siswa.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedExam {
    pub exam: StudentExam,
    /// `None` bila `hide_token` menyala (EXM-03).
    pub token: Option<ExamToken>,
    /// `None` bila *Tampil Nilai* mati (STU-12) atau belum ada nilai.
    pub final_score: Option<f64>,
}

/// Hasil submit (Q-146).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Submitted {
    pub participant: ParticipantId,
    pub finished_at: OffsetDateTime,
    /// `None` bila *Tampil Nilai* mati (STU-12).
    pub final_score: Option<f64>,
}

/// Hasil mulai ujian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub participant: ParticipantId,
    pub status: ParticipantStatus,
    pub started_at: OffsetDateTime,
}

/// Aturan waktu ujian bagi siswa ini.
pub fn exam_time(exam: &StudentExam) -> ExamTime {
    ExamTime {
        starts_at: exam.starts_at,
        ends_at: exam.ends_at,
        duration_minutes: exam.duration_minutes,
        late_cut: exam.late_cut,
        extension_minutes: exam.extension_minutes,
    }
}

/// State peserta pada satu ujian (Q-132).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamState {
    /// `None` bila belum pernah mulai.
    pub participant: Option<ParticipantId>,
    pub status: ParticipantStatus,
    pub started_at: Option<OffsetDateTime>,
    /// Tenggat peserta (BE §13.2); `None` bila belum pernah mulai.
    pub deadline: Option<OffsetDateTime>,
    /// Kosong kecuali `berlangsung` atau `diblokir` (Q-145).
    pub answers: Vec<SavedAnswer>,
    /// Teguran yang belum dikonfirmasi, terlama lebih dulu; kosong seperti `answers` (ADR-0028).
    pub warnings: Vec<PendingWarning>,
}

impl ExamState {
    /// Tanpa jawaban tersimpan dan teguran.
    fn of(exam: &StudentExam) -> Self {
        Self {
            participant: exam.participant,
            status: exam.status,
            started_at: exam.started_at,
            deadline: exam
                .started_at
                .map(|started_at| exam_time(exam).deadline(started_at)),
            answers: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

/// Hasil simpan satu jawaban (Q-145).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedVersion {
    /// `false` bila versi tersimpan sama atau lebih baru (`stale_write`).
    pub applied: bool,
    /// Versi yang kini tersimpan.
    pub version: i64,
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
    /// Nama dan foto siswa di halaman ujian (STU-03; Q-149).
    pub student_name: String,
    pub student_photo: Option<MediaAssetId>,
    pub paper: Paper,
}

/// Sumber daya Cedar ujian siswa.
fn resource(who: &Principal, exam: &StudentExam) -> Resource {
    Resource {
        tenant: who.tenant,
        target: Target::Exam(exam_ref(exam)),
    }
}

fn exam_ref(exam: &StudentExam) -> ExamRef {
    ExamRef {
        id: exam.id.as_uuid(),
        owner: exam.created_by,
        status: DRAFT_STATUS.to_owned(),
        class_id: None,
        subject_id: Some(exam.subject_id.as_uuid()),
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
pub(crate) fn not_running(status: ParticipantStatus) -> AppError {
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
    progress: ProgressLog,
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
        progress: ProgressLog,
        authorizer: A,
    ) -> Self {
        Self {
            store,
            participants,
            attempts,
            reports,
            events,
            progress,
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
                final_score: exam.final_score.filter(|_| exam.show_score),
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
        let mut state = ExamState::of(&self.taken(who, id).await?);
        if let (Some(participant), ParticipantStatus::Berlangsung | ParticipantStatus::Diblokir) =
            (state.participant, state.status)
        {
            state.answers = self.store.answers(who.tenant, participant).await?;
            state.warnings = self.store.pending_warnings(who.tenant, participant).await?;
        }
        Ok(state)
    }

    /// Pelaku menekan *Saya Mengerti* pada teguran `warning` di ujian `id`; mengembalikan waktu
    /// konfirmasi pertamanya.
    pub async fn acknowledge_warning(
        &self,
        who: &Principal,
        id: ExamId,
        warning: WarningId,
    ) -> Result<OffsetDateTime, AppError> {
        let missing = || AppError::not_found("warning");
        let participant = self.taken(who, id).await?.participant.ok_or_else(missing)?;
        self.store
            .acknowledge_warning(who.tenant, participant, warning)
            .await?
            .ok_or_else(missing)
    }

    /// Ujian `id` yang sudah pernah dimulai pelaku, bila ia boleh `action` atas kepesertaannya.
    async fn writer(
        &self,
        who: &Principal,
        id: ExamId,
        action: Action,
    ) -> Result<(StudentExam, ParticipantId), AppError> {
        let exam = self
            .store
            .find(who.tenant, who.user, id)
            .await?
            .ok_or(AppError::not_found(ENTITY))?;
        let Some(participant) = exam.participant else {
            return Err(not_running(exam.status));
        };
        let target = Resource {
            tenant: who.tenant,
            target: Target::Participant(ParticipantRef {
                id: participant.as_uuid(),
                exam: exam_ref(&exam),
                // Cakupan sesi, ruang, dan kelas hanya untuk staf.
                session_slot_id: None,
                room_id: None,
                class_id: None,
            }),
        };
        self.authorizer.authorize(who, action, &target).await?;
        Ok((exam, participant))
    }

    /// Menyimpan jawaban pelaku pada ujian `id` yang tiba di server pada `now`, dalam satu
    /// transaksi. Satu hasil per jawaban, urut kiriman.
    pub async fn save_answers(
        &self,
        who: &Principal,
        id: ExamId,
        answers: Vec<AnswerDraft>,
        now: OffsetDateTime,
    ) -> Result<Vec<AnswerResult>, AppError> {
        let (exam, participant) = self.writer(who, id, perm::ANSWERS_SAVE).await?;
        match self
            .store
            .save_answers(who.tenant, participant, exam_time(&exam), now, answers)
            .await?
        {
            SaveOutcome::Done(results) => {
                if results
                    .iter()
                    .any(|result| matches!(result, AnswerResult::Saved { applied: true, .. }))
                {
                    self.progress.changed(who.tenant, participant);
                }
                Ok(results)
            }
            SaveOutcome::Invalid { from } => Err(not_running(from)),
            SaveOutcome::TimeOver => Err(conflict(ConflictCode::TimeOver)),
            SaveOutcome::NotFound => Err(AppError::not_found(ENTITY)),
        }
    }

    /// Seperti [`Self::save_answers`] untuk satu jawaban; yang tidak sah menjadi galat.
    pub async fn save_answer(
        &self,
        who: &Principal,
        id: ExamId,
        answer: AnswerDraft,
        now: OffsetDateTime,
    ) -> Result<SavedVersion, AppError> {
        match self
            .save_answers(who, id, vec![answer], now)
            .await?
            .as_slice()
        {
            [AnswerResult::Saved { applied, version }] => Ok(SavedVersion {
                applied: *applied,
                version: *version,
            }),
            [AnswerResult::InvalidValue] => Err(AppError::validation(vec![FieldError {
                field: "value".to_owned(),
                code: "invalid".to_owned(),
            }])),
            _ => Err(AppError::not_found("question")),
        }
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
            student_name: exam.student_name,
            student_photo: exam.student_photo,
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
                    participant: Some(participant),
                    student: exam.student,
                    status: MonitorStatus::Berlangsung,
                };
                self.events.publish(tenant, &event).await;
                started_at
            }
            StartOutcome::Resumed { started_at } => started_at,
            StartOutcome::Invalid { .. } => return Err(conflict(ConflictCode::InvalidTransition)),
            StartOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        // Juga saat melanjutkan: soketnya mungkin belum mengikuti kanal ujian ini.
        let joined = Event::ExamJoined {
            user: who.user,
            exam: id,
        };
        self.events.publish(tenant, &joined).await;
        Ok(Started {
            participant,
            status: ParticipantStatus::Berlangsung,
            started_at,
        })
    }

    /// Pelaku mengumpulkan ujian `id` pada waktu server `now` dengan kunci idempoten `key`.
    pub async fn submit(
        &self,
        who: &Principal,
        id: ExamId,
        key: Uuid,
        now: OffsetDateTime,
    ) -> Result<Submitted, AppError> {
        let (exam, participant) = self.writer(who, id, perm::EXAMS_SUBMIT).await?;
        let request = IdempotentRequest {
            key,
            user: who.user,
            route: SUBMIT_ROUTE,
            request_hash: request_hash(SUBMIT_ROUTE, id.as_uuid().as_bytes()),
        };
        let submission = match self
            .participants
            .submit(who.tenant, participant, exam_time(&exam), now, &request)
            .await
            .map_err(AppError::internal)?
        {
            SubmitOutcome::Submitted(submission) => {
                let event = Event::ParticipantStatus {
                    exam: id,
                    participant: Some(participant),
                    student: exam.student,
                    status: MonitorStatus::Selesai,
                };
                self.events.publish(who.tenant, &event).await;
                submission
            }
            SubmitOutcome::Replayed(submission) => submission,
            SubmitOutcome::KeyConflict => {
                return Err(conflict(ConflictCode::IdempotencyConflict));
            }
            SubmitOutcome::Invalid { from } => return Err(not_running(from)),
            SubmitOutcome::TimeOver => return Err(conflict(ConflictCode::TimeOver)),
            SubmitOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        Ok(Submitted {
            participant,
            finished_at: submission.finished_at,
            final_score: exam.show_score.then_some(submission.final_score),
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
            for audience in [StaffAudience::ExamStaff, StaffAudience::Staff] {
                let event = Event::Violation {
                    audience,
                    exam: id,
                    participant,
                    student: exam.student,
                    kind: report.kind,
                    strikes: receipt.strikes,
                    strike_limit: receipt.strike_limit,
                    blocked: receipt.status == ParticipantStatus::Diblokir,
                    student_name: exam.student_name.clone(),
                    class_name: exam.class_name.clone(),
                    exam_title: exam.title.clone(),
                };
                self.events.publish(who.tenant, &event).await;
            }
            if receipt.status == ParticipantStatus::Diblokir {
                let event = Event::ParticipantStatus {
                    exam: id,
                    participant: Some(participant),
                    student: exam.student,
                    status: MonitorStatus::Diblokir,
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

    use domain::answer::AnswerValue;
    use domain::authz::RoleId;
    use domain::authz::constraints::AssignmentScope;
    use domain::identity::{SessionId, UserId};
    use domain::master::SubjectId;
    use domain::participant::{ParticipantActor, ParticipantEvent};
    use domain::question_bank::QuestionId;
    use domain::student::StudentId;
    use domain::tenant::TenantId;
    use shared::error::ErrorCode;

    use super::*;
    use crate::ports::authz::{EffectivePermissions, Grant};
    use crate::ports::identity::PortError;
    use crate::ports::participants::{ParticipantPortError, Submission, TransitionOutcome};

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
    const PHOTO: MediaAssetId = MediaAssetId::from_uuid(Uuid::from_u128(9));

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
            student_name: "Siswa Sintetis".to_owned(),
            class_name: "X-1".to_owned(),
            student_photo: Some(PHOTO),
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
            extension_minutes: 0,
            participant: None,
            status: ParticipantStatus::Terjadwal,
            started_at: None,
            show_score: false,
            final_score: None,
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
        saved: Option<SaveOutcome>,
        saves: Mutex<Vec<(ExamTime, OffsetDateTime, usize)>>,
        submitted: Option<SubmitOutcome>,
        submits: Mutex<Vec<(ExamTime, OffsetDateTime, IdempotentRequest)>>,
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

        async fn save_answers(
            &self,
            tenant: TenantId,
            participant: ParticipantId,
            time: ExamTime,
            now: OffsetDateTime,
            answers: Vec<AnswerDraft>,
        ) -> Result<SaveOutcome, StudentExamPortError> {
            assert_eq!((tenant, participant), (TENANT, PARTICIPANT));
            self.saves.lock().unwrap().push((time, now, answers.len()));
            Ok(self.saved.clone().unwrap_or(SaveOutcome::NotFound))
        }

        async fn answers(
            &self,
            tenant: TenantId,
            participant: ParticipantId,
        ) -> Result<Vec<SavedAnswer>, StudentExamPortError> {
            assert_eq!((tenant, participant), (TENANT, PARTICIPANT));
            Ok(vec![saved_answer()])
        }

        async fn pending_warnings(
            &self,
            tenant: TenantId,
            participant: ParticipantId,
        ) -> Result<Vec<PendingWarning>, StudentExamPortError> {
            assert_eq!((tenant, participant), (TENANT, PARTICIPANT));
            Ok(vec![pending_warning()])
        }

        async fn acknowledge_warning(
            &self,
            tenant: TenantId,
            participant: ParticipantId,
            warning: WarningId,
        ) -> Result<Option<OffsetDateTime>, StudentExamPortError> {
            assert_eq!((tenant, participant), (TENANT, PARTICIPANT));
            Ok((warning == WARNING).then_some(at(NOW)))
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

        async fn submit(
            &self,
            tenant: TenantId,
            participant: ParticipantId,
            time: ExamTime,
            now: OffsetDateTime,
            request: &IdempotentRequest,
        ) -> Result<SubmitOutcome, ParticipantPortError> {
            assert_eq!((tenant, participant), (TENANT, PARTICIPANT));
            self.submits
                .lock()
                .unwrap()
                .push((time, now, request.clone()));
            Ok(self.submitted.unwrap_or(SubmitOutcome::NotFound))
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
                Target::Participant(participant) => {
                    assert_eq!(participant.id, PARTICIPANT.as_uuid());
                    Some(participant.exam.owner)
                }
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
        TakeExams::new(fake, fake, fake, fake, fake, ProgressLog::default(), fake)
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
        for event in published.iter() {
            assert_eq!(event.kind(), "violation");
            let data = event.data();
            assert_eq!(data["strikes"], 2);
            assert_eq!(data["type"], "tab_hidden");
            assert_eq!(data["blocked"], false);
            assert_eq!(data["student_name"], "Siswa Sintetis");
            assert_eq!(data["class_name"], "X-1");
            assert_eq!(data["exam_title"], "PAS Matematika");
        }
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
        assert_eq!(published[1].data()["blocked"], true);
        assert_eq!(
            published[2],
            Event::ParticipantStatus {
                exam: EXAM,
                participant: Some(PARTICIPANT),
                student: STUDENT,
                status: MonitorStatus::Diblokir,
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
            vec![
                Event::ParticipantStatus {
                    exam: EXAM,
                    participant: Some(PARTICIPANT),
                    student: STUDENT,
                    status: MonitorStatus::Berlangsung,
                },
                Event::ExamJoined {
                    user: SISWA,
                    exam: EXAM,
                },
            ]
        );
    }

    #[tokio::test]
    async fn melanjutkan_tanpa_siaran_ke_staf_dan_diblokir_atau_selesai_409() {
        let earlier = at(STARTS + 300);
        let mut fake = fake(vec![exam(false)]);
        fake.outcome = Some(StartOutcome::Resumed {
            started_at: earlier,
        });
        let started = start_at(&fake, TOKEN, NOW).await.expect("lanjut");
        assert_eq!(started.started_at, earlier);
        // Hanya antar node, untuk soket yang belum mengikuti kanal ujian ini.
        assert_eq!(
            std::mem::take(&mut *fake.published.lock().unwrap()),
            vec![Event::ExamJoined {
                user: SISWA,
                exam: EXAM,
            }]
        );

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

    fn saved_answer() -> SavedAnswer {
        SavedAnswer {
            question: QuestionId::from_uuid(Uuid::from_u128(60)),
            version: 4,
            value: AnswerValue(json!("isi")),
            doubtful: true,
        }
    }

    const WARNING: WarningId = WarningId::from_uuid(Uuid::from_u128(61));

    fn pending_warning() -> PendingWarning {
        PendingWarning {
            id: WARNING,
            message: "Fokus pada layar ujian Anda.".to_owned(),
            sent_at: at(NOW),
        }
    }

    #[tokio::test]
    async fn state_menyertakan_jawaban_dan_teguran_hanya_selama_berlangsung_atau_diblokir() {
        for (status, count) in [
            (ParticipantStatus::Berlangsung, 1),
            (ParticipantStatus::Diblokir, 1),
            (ParticipantStatus::Terjadwal, 0),
            (ParticipantStatus::Selesai, 0),
        ] {
            let fake = fake(vec![started(status, false)]);
            let state = take(&fake).state(&who(), EXAM).await.expect("state");
            assert_eq!(state.answers, vec![saved_answer(); count], "{status:?}");
            assert_eq!(state.warnings, vec![pending_warning(); count], "{status:?}");
        }
    }

    #[tokio::test]
    async fn saya_mengerti_tercatat_juga_sesudah_dikumpulkan() {
        for status in [ParticipantStatus::Berlangsung, ParticipantStatus::Selesai] {
            let fake = fake(vec![started(status, false)]);
            let acknowledged = take(&fake)
                .acknowledge_warning(&who(), EXAM, WARNING)
                .await
                .expect("tercatat");
            assert_eq!(acknowledged, at(NOW));
            assert_eq!(
                fake.authorized.lock().unwrap().as_slice(),
                &[("exams:take", Some(GURU))]
            );
        }
    }

    #[tokio::test]
    async fn saya_mengerti_hanya_untuk_teguran_sendiri() {
        let other = WarningId::from_uuid(Uuid::from_u128(62));
        // Teguran lain, siswa yang belum pernah mulai, dan bukan peserta.
        for (exams, warning, entity) in [
            (
                vec![started(ParticipantStatus::Berlangsung, false)],
                other,
                "warning",
            ),
            (vec![exam(false)], WARNING, "warning"),
            (Vec::new(), WARNING, "exam"),
        ] {
            let fake = fake(exams);
            let err = take(&fake)
                .acknowledge_warning(&who(), EXAM, warning)
                .await
                .expect_err("404");
            assert_eq!(err.code(), ErrorCode::NotFound);
            let AppError::NotFound { entity: found } = err else {
                panic!("harus not_found");
            };
            assert_eq!(found, entity);
        }
        let mut denied = fake(vec![started(ParticipantStatus::Berlangsung, false)]);
        denied.denied = true;
        let err = take(&denied)
            .acknowledge_warning(&who(), EXAM, WARNING)
            .await
            .expect_err("403");
        assert_eq!(err.code(), ErrorCode::Forbidden);
    }

    fn draft(n: u128) -> AnswerDraft {
        AnswerDraft {
            question: QuestionId::from_uuid(Uuid::from_u128(n)),
            version: 1,
            value: AnswerValue(json!("isi")),
            doubtful: false,
        }
    }

    /// Peserta `berlangsung` yang penyimpanannya menjawab `outcome`.
    fn saving(outcome: SaveOutcome) -> Fake {
        let mut fake = fake(vec![started(ParticipantStatus::Berlangsung, true)]);
        fake.saved = Some(outcome);
        fake
    }

    #[tokio::test]
    async fn simpan_jawaban_memakai_izin_answers_save_dan_aturan_waktu_ujian() {
        let results = vec![
            AnswerResult::Saved {
                applied: true,
                version: 1,
            },
            AnswerResult::InvalidValue,
        ];
        let fake = saving(SaveOutcome::Done(results.clone()));
        let saved = take(&fake)
            .save_answers(&who(), EXAM, vec![draft(60), draft(61)], at(NOW))
            .await
            .expect("tersimpan");
        assert_eq!(saved, results);
        // Tanpa `exams:take`, yang ditolak saat tenant ditangguhkan (ABAC-03).
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            vec![("answers:save", Some(GURU))]
        );
        let time = ExamTime {
            starts_at: at(STARTS),
            ends_at: at(ENDS),
            duration_minutes: 90,
            late_cut: true,
            extension_minutes: 0,
        };
        assert_eq!(*fake.saves.lock().unwrap(), vec![(time, at(NOW), 2)]);
    }

    #[tokio::test]
    async fn hanya_jawaban_yang_berubah_dicatat_sebagai_progres() {
        for (result, count) in [
            (
                AnswerResult::Saved {
                    applied: true,
                    version: 2,
                },
                1,
            ),
            (
                AnswerResult::Saved {
                    applied: false,
                    version: 9,
                },
                0,
            ),
            (AnswerResult::InvalidValue, 0),
        ] {
            let fake = saving(SaveOutcome::Done(vec![result]));
            let log = ProgressLog::default();
            TakeExams::new(&fake, &fake, &fake, &fake, &fake, log.clone(), &fake)
                .save_answers(&who(), EXAM, vec![draft(60)], at(NOW))
                .await
                .expect("tersimpan");
            assert_eq!(
                log.pending(),
                vec![(TENANT, PARTICIPANT); count],
                "{result:?}"
            );
            // Simpan jawaban sendiri tidak menerbitkan apa pun.
            assert_eq!(*fake.published.lock().unwrap(), []);
        }
    }

    #[tokio::test]
    async fn simpan_satu_jawaban_yang_tidak_sah_menjadi_galat() {
        let save = async |result| {
            take(&saving(SaveOutcome::Done(vec![result])))
                .save_answer(&who(), EXAM, draft(60), at(NOW))
                .await
        };
        let stale = save(AnswerResult::Saved {
            applied: false,
            version: 9,
        })
        .await
        .expect("versi lama bukan galat");
        assert_eq!((stale.applied, stale.version), (false, 9));
        let err = save(AnswerResult::UnknownQuestion).await.expect_err("404");
        assert!(matches!(err, AppError::NotFound { entity: "question" }));
        let err = save(AnswerResult::InvalidValue).await.expect_err("422");
        let AppError::Validation { fields, .. } = err else {
            panic!("422: {err:?}");
        };
        assert_eq!(
            (fields[0].field.as_str(), fields[0].code.as_str()),
            ("value", "invalid")
        );
    }

    #[tokio::test]
    async fn simpan_jawaban_ditolak_menurut_status_waktu_dan_kepesertaan() {
        let save = async |fake: Fake| {
            let err = take(&fake)
                .save_answers(&who(), EXAM, vec![draft(60)], at(NOW))
                .await
                .expect_err("ditolak");
            (err, fake.saves.lock().unwrap().len())
        };
        let (err, saves) = save(fake(Vec::new())).await;
        assert!(matches!(err, AppError::NotFound { entity: "exam" }));
        assert_eq!(saves, 0);

        let (err, saves) = save(fake(vec![exam(true)])).await;
        assert_eq!(err.public_details(), json!({ "status": "terjadwal" }));
        assert_eq!(saves, 0);

        let mut denied = saving(SaveOutcome::NotFound);
        denied.denied = true;
        let (err, saves) = save(denied).await;
        assert_eq!((err.code(), saves), (ErrorCode::Forbidden, 0));

        let (err, _) = save(saving(SaveOutcome::Invalid {
            from: ParticipantStatus::Selesai,
        }))
        .await;
        assert_eq!(err.code(), ErrorCode::InvalidTransition);
        assert_eq!(err.public_details(), json!({ "status": "selesai" }));

        let (err, _) = save(saving(SaveOutcome::TimeOver)).await;
        assert_eq!(err.code(), ErrorCode::TimeOver);
    }

    const KEY: Uuid = Uuid::from_u128(70);
    const SUBMISSION: Submission = Submission {
        finished_at: OffsetDateTime::UNIX_EPOCH,
        final_score: 66.5,
    };

    /// Peserta `berlangsung` yang submitnya menghasilkan `outcome`.
    fn submitting(outcome: SubmitOutcome, show_score: bool) -> Fake {
        let mut exam = started(ParticipantStatus::Berlangsung, true);
        exam.show_score = show_score;
        let mut fake = fake(vec![exam]);
        fake.submitted = Some(outcome);
        fake
    }

    async fn submit(fake: &Fake) -> Result<Submitted, AppError> {
        take(fake).submit(&who(), EXAM, KEY, at(NOW)).await
    }

    #[tokio::test]
    async fn submit_menyiarkan_selesai_dan_nilai_mengikuti_tampil_nilai() {
        for show_score in [true, false] {
            let fake = submitting(SubmitOutcome::Submitted(SUBMISSION), show_score);
            let submitted = submit(&fake).await.expect("terkumpul");
            assert_eq!(
                submitted,
                Submitted {
                    participant: PARTICIPANT,
                    finished_at: SUBMISSION.finished_at,
                    final_score: show_score.then_some(66.5),
                }
            );
            // Tanpa `exams:take`, yang ditolak saat tenant ditangguhkan (ABAC-03).
            assert_eq!(
                *fake.authorized.lock().unwrap(),
                vec![("exams:submit", Some(GURU))]
            );
            assert_eq!(
                *fake.published.lock().unwrap(),
                vec![Event::ParticipantStatus {
                    exam: EXAM,
                    participant: Some(PARTICIPANT),
                    student: STUDENT,
                    status: MonitorStatus::Selesai,
                }]
            );
            let submits = fake.submits.lock().unwrap();
            let (time, now, request) = &submits[0];
            assert_eq!((time.ends_at, *now), (at(ENDS), at(NOW)));
            assert_eq!((request.key, request.user), (KEY, SISWA));
        }
    }

    #[tokio::test]
    async fn submit_ulang_dibalas_hasil_pertama_tanpa_event() {
        let fake = submitting(SubmitOutcome::Replayed(SUBMISSION), true);
        let submitted = submit(&fake).await.expect("diulang");
        assert_eq!(submitted.final_score, Some(66.5));
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn kunci_submit_terikat_pada_ujiannya() {
        let hash = |exam: ExamId| request_hash(SUBMIT_ROUTE, exam.as_uuid().as_bytes());
        let fake = submitting(SubmitOutcome::Submitted(SUBMISSION), true);
        submit(&fake).await.expect("terkumpul");
        let submits = fake.submits.lock().unwrap();
        assert_eq!(submits[0].2.request_hash, hash(EXAM));
        assert_ne!(
            hash(EXAM),
            hash(ExamId::from_uuid(Uuid::from_u128(99))),
            "ujian lain"
        );
    }

    #[tokio::test]
    async fn submit_ditolak_menurut_kepesertaan_status_waktu_kunci_dan_izin() {
        let err = submit(&fake(Vec::new())).await.expect_err("bukan peserta");
        assert!(matches!(err, AppError::NotFound { entity: "exam" }));
        let err = submit(&fake(vec![exam(true)]))
            .await
            .expect_err("belum mulai");
        assert_eq!(err.public_details(), json!({ "status": "terjadwal" }));

        let mut denied = submitting(SubmitOutcome::Submitted(SUBMISSION), true);
        denied.denied = true;
        let err = submit(&denied).await.expect_err("tanpa izin");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert!(denied.submits.lock().unwrap().is_empty());

        for (outcome, code) in [
            (SubmitOutcome::KeyConflict, ErrorCode::IdempotencyConflict),
            (SubmitOutcome::TimeOver, ErrorCode::TimeOver),
            (
                SubmitOutcome::Invalid {
                    from: ParticipantStatus::Diblokir,
                },
                ErrorCode::InvalidTransition,
            ),
            (SubmitOutcome::NotFound, ErrorCode::NotFound),
        ] {
            let fake = submitting(outcome, true);
            let err = submit(&fake).await.expect_err("ditolak");
            assert_eq!(err.code(), code);
            assert!(fake.published.lock().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn daftar_menyertakan_nilai_hanya_bila_tampil_nilai() {
        for (show_score, expected) in [(true, Some(66.5)), (false, None)] {
            let mut done = started(ParticipantStatus::Selesai, false);
            done.show_score = show_score;
            done.final_score = Some(66.5);
            let listed = take(&fake(vec![done])).list(&who()).await.expect("daftar");
            assert_eq!(listed[0].final_score, expected);
        }
    }

    #[tokio::test]
    async fn paper_hanya_untuk_peserta_berlangsung() {
        let running = fake(vec![started(ParticipantStatus::Berlangsung, true)]);
        let paper = take(&running).paper(&who(), EXAM).await.expect("paper");
        assert_eq!(paper.participant, PARTICIPANT);
        assert_eq!(paper.started_at, at(STARTS + 1200));
        assert_eq!(paper.deadline, at(STARTS + 90 * 60));
        assert_eq!(paper.title, "PAS Matematika");
        assert_eq!(paper.student_name, "Siswa Sintetis");
        assert_eq!(paper.student_photo, Some(PHOTO));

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
