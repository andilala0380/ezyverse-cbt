//! Ujian milik siswa, paper peserta, dan batas percobaan token (PRD STU-01, 04, EXM-03, 04, 9,
//! SEC-001; BE §8.5, §13.1; Q-131 dan Q-132 opsi a). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;
use std::time::Duration;

use domain::exam::{ExamId, ExamToken};
use domain::identity::UserId;
use domain::master::SubjectId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::question_bank::{PassageId, QuestionId, QuestionPartId, QuestionType};
use domain::student::StudentId;
use domain::tenant::TenantId;
use time::OffsetDateTime;

use super::identity::PortError;

/// Galat adapter ujian siswa; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter ujian siswa")]
pub struct StudentExamPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl StudentExamPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu ujian tempat siswa menjadi peserta (Q-131): akun aktif, kelasnya terdaftar di ujian,
/// agamanya memenuhi filter, dan sesinya dijadwalkan; ujian belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudentExam {
    pub id: ExamId,
    pub student: StudentId,
    pub title: String,
    pub subject_id: SubjectId,
    pub subject_name: String,
    pub exam_type_name: String,
    pub duration_minutes: i32,
    /// Soal ujian yang belum dihapus.
    pub question_count: u32,
    pub religion_filter: Option<String>,
    pub session_slot_name: String,
    /// Jendela sesi siswa.
    pub starts_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
    /// Potong keterlambatan (BE §13.2).
    pub late_cut: bool,
    /// Baris `exam_participants`; `None` bila belum ada.
    pub participant: Option<ParticipantId>,
    /// Status `exam_participants`; `terjadwal` bila barisnya belum ada.
    pub status: ParticipantStatus,
    /// Saat mulai pertama; `None` bila belum pernah mulai.
    pub started_at: Option<OffsetDateTime>,
    pub hide_token: bool,
    pub token: ExamToken,
    /// Pembuat ujian (atribut Cedar `owner`).
    pub created_by: UserId,
}

/// Opsi, pernyataan, atau sisi kiri menjodohkan di paper: ID dan isi saja, tanpa kunci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperPart {
    pub id: QuestionPartId,
    pub content: String,
}

/// Satu soal paper peserta (Q-132). Tipe ini sengaja tidak punya field kunci (`is_correct`,
/// `is_true`, pasangan kiri–kanan, pembahasan, bobot), sehingga kunci tidak dapat terbawa ke DTO
/// siswa (SEC-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperQuestion {
    pub id: QuestionId,
    /// `participant_question_orders.position`, mulai 1.
    pub position: u32,
    pub kind: QuestionType,
    pub content: String,
    pub passage_id: Option<PassageId>,
    /// Urut `option_ids` peserta; kosong kecuali PG, PG Kompleks, Benar/Salah.
    pub options: Vec<PaperPart>,
    /// Urut `sort_order`; kosong kecuali Benar/Salah Majemuk.
    pub statements: Vec<PaperPart>,
    /// Sisi kiri menjodohkan urut `sort_order`, dengan ID pasangan.
    pub left: Vec<PaperPart>,
    /// Isi sisi kanan menjodohkan dalam urutan `pair_ids` peserta, tanpa ID; dirujuk indeksnya.
    pub right: Vec<String>,
}

/// Wacana yang dirujuk soal paper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperPassage {
    pub id: PassageId,
    pub title: String,
    pub content: String,
}

/// Paper peserta dari urutan tersimpan (STU-04).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paper {
    /// Urut `position`; soal yang dihapus sesudah peserta mulai dilewati.
    pub questions: Vec<PaperQuestion>,
    /// Tanpa duplikat, urut kemunculan pertama di `questions`.
    pub passages: Vec<PaperPassage>,
}

pub trait StudentExamStore: Send + Sync {
    /// Semua ujian tempat siswa milik `user` menjadi peserta, urut `starts_at` lalu judul.
    fn list(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<Vec<StudentExam>, StudentExamPortError>> + Send;

    /// Ujian `exam` bila siswa milik `user` pesertanya; selain itu `None`.
    fn find(
        &self,
        tenant: TenantId,
        user: UserId,
        exam: ExamId,
    ) -> impl Future<Output = Result<Option<StudentExam>, StudentExamPortError>> + Send;

    /// Paper peserta `participant` dari `participant_question_orders`.
    fn paper(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Paper, StudentExamPortError>> + Send;
}

/// Penghitung token salah per peserta `t:{tid}:rl:token:{participant}` (BE §8.5, EXM-04). Tanpa
/// cadangan: bila Dragonfly gagal, pemanggil menolak mulai (gagal tertutup, Q-131).
pub trait TokenAttempts: Send + Sync {
    /// Sisa lama blokir bila sudah [`domain::exam::TOKEN_MAX_FAILURES`] kali salah.
    fn locked_for(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Option<Duration>, PortError>> + Send;

    /// Satu token salah; kegagalan pertama membuka jendela [`domain::exam::TOKEN_LOCK`], dan
    /// kegagalan ke-[`domain::exam::TOKEN_MAX_FAILURES`] memblokir selama itu.
    fn record_failure(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    /// Token benar: penghitung dihapus.
    fn clear(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// Rate limit laporan anti-cheat per peserta `t:{tid}:rl:violation:{participant}`, satu
/// penghitung untuk pelanggaran dan indikasi (AC-06; Q-134). Bila Dragonfly gagal, pemanggil
/// melewati rate limit agar pelanggaran tidak hilang (gagal terbuka).
pub trait ReportRateLimiter: Send + Sync {
    /// Satu laporan; jendela [`domain::anticheat::REPORT_RATE_WINDOW`] dibuka laporan pertama.
    /// Laporan setelah ke-[`domain::anticheat::REPORT_RATE_LIMIT`] dalam jendela itu ditolak dengan
    /// sisa jendelanya.
    fn hit(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Option<Duration>, PortError>> + Send;
}
