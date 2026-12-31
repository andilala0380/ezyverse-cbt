//! Ujian milik siswa, paper dan jawaban peserta, dan batas percobaan token (PRD STU-01, 04, 05,
//! EXM-03, 04, 10, 9, SEC-001; BE §8.5, §13.1, §13.3; Q-131, Q-132, dan Q-145 opsi a). Implementasi
//! di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;
use std::time::Duration;

use domain::answer::AnswerValue;
use domain::exam::{ExamId, ExamToken};
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::master::SubjectId;
use domain::media::MediaAssetId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::question_bank::{PassageId, QuestionId, QuestionPartId, QuestionType};
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::warning::WarningId;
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
#[derive(Debug, Clone, PartialEq)]
pub struct StudentExam {
    pub id: ExamId,
    pub student: StudentId,
    pub student_name: String,
    pub class_name: String,
    /// Foto siswa (MST-03); `None` bila belum ada.
    pub student_photo: Option<MediaAssetId>,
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
    /// Sebelum tambahan waktu.
    pub ends_at: OffsetDateTime,
    /// Potong keterlambatan (BE §13.2).
    pub late_cut: bool,
    /// Jumlah tambahan waktu siswa ini, dari sesinya dan miliknya sendiri (ADR-0029).
    pub extension_minutes: u32,
    /// Baris `exam_participants`; `None` bila belum ada.
    pub participant: Option<ParticipantId>,
    /// Status `exam_participants`; `terjadwal` bila barisnya belum ada.
    pub status: ParticipantStatus,
    /// Saat mulai pertama; `None` bila belum pernah mulai.
    pub started_at: Option<OffsetDateTime>,
    /// *Tampil Nilai* (STU-12).
    pub show_score: bool,
    /// Nilai akhir; `None` bila belum `selesai` atau belum dinilai. Tidak boleh sampai ke siswa bila
    /// `show_score` mati.
    pub final_score: Option<f64>,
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
    /// Versi jawaban tersimpan; 0 bila belum ada.
    pub version: i64,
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

/// Satu jawaban yang dikirim siswa. `version` paling kecil 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerDraft {
    pub question: QuestionId,
    pub version: i64,
    pub value: AnswerValue,
    /// Tanda ragu-ragu.
    pub doubtful: bool,
}

/// Jawaban tersimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedAnswer {
    pub question: QuestionId,
    pub version: i64,
    pub value: AnswerValue,
    pub doubtful: bool,
}

/// Teguran yang belum dikonfirmasi siswanya (STU-11; ADR-0028).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingWarning {
    pub id: WarningId,
    pub message: String,
    pub sent_at: OffsetDateTime,
}

/// Hasil satu [`AnswerDraft`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerResult {
    /// `applied` false: versi tersimpan sama atau lebih baru, tidak ada yang berubah. `version` =
    /// versi yang kini tersimpan.
    Saved { applied: bool, version: i64 },
    /// Soal tidak ada di paper peserta atau sudah dihapus.
    UnknownQuestion,
    /// Isi tidak sesuai tipe soal ([`domain::answer::AnswerParts::accepts`]).
    InvalidValue,
}

/// Hasil [`StudentExamStore::save_answers`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Satu hasil per jawaban, urut kiriman.
    Done(Vec<AnswerResult>),
    /// Peserta tidak `berlangsung`; tidak ada yang berubah.
    Invalid { from: ParticipantStatus },
    /// Di luar batas simpan (EXM-10); tidak ada yang berubah.
    TimeOver,
    /// Peserta tidak ada di tenant ini.
    NotFound,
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

    /// Menyimpan `answers` dalam satu transaksi yang mengunci baris peserta `FOR SHARE` (BE
    /// §13.3), sehingga submit dan blokir yang bersamaan saling menunggu. Peserta harus
    /// `berlangsung` dan `now` di dalam batas simpan `time` dengan toleransi tenant. Jawaban yang
    /// tidak sah dilewati tanpa menggagalkan yang lain.
    fn save_answers(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        time: ExamTime,
        now: OffsetDateTime,
        answers: Vec<AnswerDraft>,
    ) -> impl Future<Output = Result<SaveOutcome, StudentExamPortError>> + Send;

    /// Jawaban tersimpan peserta, urut nomor soalnya.
    fn answers(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Vec<SavedAnswer>, StudentExamPortError>> + Send;

    /// Teguran peserta yang belum dikonfirmasi, terlama lebih dulu.
    fn pending_warnings(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Vec<PendingWarning>, StudentExamPortError>> + Send;

    /// *Saya Mengerti*: waktu server konfirmasi pertama; yang berikutnya tidak mengubahnya. `None`
    /// bila `warning` bukan teguran `participant`.
    fn acknowledge_warning(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        warning: WarningId,
    ) -> impl Future<Output = Result<Option<OffsetDateTime>, StudentExamPortError>> + Send;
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
