//! Daftar peserta Live Monitoring (PRD PRC-01; Q-161 opsi a, ADR-0025). Implementasi di
//! `infrastructure`.

use std::collections::HashSet;
use std::error::Error as StdError;
use std::future::Future;

use domain::authz::exam_coverage::ExamCoverage;
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::master::ClassId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::question_bank::QuestionId;
use domain::scoring::ScoredQuestion;
use domain::student::StudentId;
use domain::tenant::TenantId;
use time::OffsetDateTime;
use uuid::Uuid;

use super::identity::PortError;
use super::realtime::ParticipantProgress;
use super::student_exams::Paper;

/// Galat adapter; isinya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("pembacaan daftar peserta gagal")]
pub struct MonitoringPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl MonitoringPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RosterQuery {
    pub class_id: Option<ClassId>,
    /// Potongan nama, NISN, atau nama pengguna.
    pub search: Option<String>,
}

/// Seorang peserta menurut database, tanpa presence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterEntry {
    pub student: StudentId,
    pub user: UserId,
    /// `None` bila belum punya baris `exam_participants` (Q-130).
    pub participant: Option<ParticipantId>,
    pub name: String,
    pub username: String,
    pub nisn: Option<String>,
    pub class_id: ClassId,
    /// Kode kelas.
    pub class_name: String,
    pub room_name: Option<String>,
    pub session_slot_name: Option<String>,
    pub status: ParticipantStatus,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    /// `None` bila sesi siswa kini tidak dijadwalkan di ujian ini.
    pub time: Option<ExamTime>,
    /// Soal yang jawaban tersimpannya tidak kosong.
    pub answered: u32,
    pub doubtful: u32,
    /// Soal di paper peserta, atau soal ujian bila paper-nya belum dibuat.
    pub question_count: u32,
    /// Strike sejak buka blokir terakhir (AC-03).
    pub strikes: i64,
    pub focus_indicators: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roster {
    /// Jam database saat daftar dibaca.
    pub now: OffsetDateTime,
    pub strike_limit: i64,
    /// Preset pesan teguran sekolah (SET-06; ADR-0028).
    pub warning_presets: Vec<String>,
    /// Urut kelas lalu nama.
    pub entries: Vec<RosterEntry>,
}

pub trait MonitoringStore: Send + Sync {
    /// Peserta terdaftar (Q-131) dan siapa pun yang sudah pernah mulai di `coverage`, dengan jumlah query tetap
    /// berapa pun pesertanya.
    fn roster(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        query: &RosterQuery,
    ) -> impl Future<Output = Result<Roster, MonitoringPortError>> + Send;
}

/// Jawaban tersimpan satu soal beserta kunci dan bobotnya. Tanpa `Debug`: kunci tidak boleh masuk
/// log.
pub struct ReviewedAnswer {
    pub question: QuestionId,
    pub doubtful: bool,
    pub scored: ScoredQuestion,
}

/// Paper seorang peserta dan jawabannya; keduanya kosong bila belum pernah mulai.
pub struct ParticipantAnswers {
    pub paper: Paper,
    pub answers: Vec<ReviewedAnswer>,
}

pub trait AnswerReviewStore: Send + Sync {
    /// `None` bila `participant` bukan peserta `exam` di `coverage`.
    fn answers(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Option<ParticipantAnswers>, MonitoringPortError>> + Send;
}

pub trait ProgressStore: Send + Sync {
    /// Progres `participants` beserta ujiannya, dihitung seperti [`RosterEntry`]; yang belum mulai
    /// atau tidak ada dilewati.
    fn progress(
        &self,
        tenant: TenantId,
        participants: &[ParticipantId],
    ) -> impl Future<Output = Result<Vec<(ExamId, ParticipantProgress)>, MonitoringPortError>> + Send;
}

/// Siswa menurut sesi dan ruangnya saat ini (ADR-0036).
pub trait AssignedStudents: Send + Sync {
    /// Siswa di salah satu `session_slots` atau `rooms`.
    fn students(
        &self,
        tenant: TenantId,
        session_slots: &[Uuid],
        rooms: &[Uuid],
    ) -> impl Future<Output = Result<HashSet<StudentId>, MonitoringPortError>> + Send;
}

pub trait PresenceReader: Send + Sync {
    /// Apakah tiap `users` sedang tersambung (BE §11.7), urut seperti yang diberikan.
    fn online(
        &self,
        tenant: TenantId,
        users: &[UserId],
    ) -> impl Future<Output = Result<Vec<bool>, PortError>> + Send;
}
