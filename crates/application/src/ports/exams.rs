//! Ujian (PRD EXM-01..03, 05..08; Q-128, Q-129 opsi a). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::exam::{ExamId, ExamToken, SessionWindow};
use domain::identity::UserId;
use domain::master::{ClassId, ExamTypeId, SubjectId};
use domain::question_bank::QuestionPackageId;
use domain::tenant::TenantId;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::ports::audit::AuditEntry;

/// Galat adapter ujian; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter ujian")]
pub struct ExamPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl ExamPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Field ujian yang diisi pengguna, sudah divalidasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamBody {
    pub title: String,
    pub subject_id: SubjectId,
    pub exam_type_id: ExamTypeId,
    pub package_id: QuestionPackageId,
    pub duration_minutes: i32,
    pub kkm: i16,
    pub shuffle_questions: bool,
    pub shuffle_options: bool,
    pub show_score: bool,
    /// `false` = token dikirim ke daftar ujian siswa (EXM-03).
    pub hide_token: bool,
    /// Jadwal per sesi (EXM-06). Store mengembalikannya urut alami nama sesi.
    pub session_windows: Vec<SessionWindow>,
    /// Kelas peserta (EXM-05).
    pub class_ids: Vec<ClassId>,
    /// Agama peserta berejaan daftar tenant; `None` = semua agama (EXM-08).
    pub religion_filter: Option<String>,
    /// Potong waktu keterlambatan (EXM-07).
    pub late_cut: bool,
}

/// Satu ujian yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exam {
    pub id: ExamId,
    pub body: ExamBody,
    pub token: ExamToken,
    /// Jumlah baris `exam_questions` ujian ini.
    pub question_count: u32,
    /// Nama sesi untuk setiap `body.session_windows`, urutan sama.
    pub session_slot_names: Vec<String>,
    pub created_by: UserId,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Ujian yang terlihat oleh pelaku menurut cakupan grant `exams:view` (Q-128).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExamScope {
    /// Grant bercakupan tenant: semua ujian.
    pub all: bool,
    /// Grant bercakupan `exam`, `exam_session`, atau `exam_room`.
    pub exams: Vec<ExamId>,
    /// Grant bercakupan `subject`.
    pub subjects: Vec<SubjectId>,
    /// Grant bercakupan `class`: ujian yang memuat kelas itu (Q-129).
    pub classes: Vec<ClassId>,
}

impl ExamScope {
    pub fn contains(&self, exam: &Exam) -> bool {
        self.all
            || self.exams.contains(&exam.id)
            || self.subjects.contains(&exam.body.subject_id)
            || exam.body.class_ids.iter().any(|c| self.classes.contains(c))
    }
}

/// Halaman ujian, urut `created_at, id`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExamQuery {
    /// Hanya ujian sesudah `(created_at, id)` ini.
    pub after: Option<(OffsetDateTime, ExamId)>,
    pub fetch: u32,
}

/// Ujian baru; tokennya dibangkitkan adapter dengan CSPRNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewExam {
    pub id: ExamId,
    pub body: ExamBody,
    pub created_by: UserId,
}

/// Hasil [`ExamStore::create`] dan [`ExamStore::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExamSaved {
    Saved(Box<Exam>),
    /// Ujian sudah tidak ada (hanya `update`).
    NotFound,
    /// Paket sudah dihapus sebelum ujian tersimpan.
    PackageUnavailable,
    /// Posisi di `body.session_windows` dan `body.class_ids` yang sesi atau kelasnya tidak ada
    /// atau sudah dihapus.
    UnknownRefs {
        sessions: Vec<usize>,
        classes: Vec<usize>,
    },
    /// Paket baru milik Pengawas ujian ini dan SSD konflik kepentingan menyala (Q-129); ID baris
    /// `sod_constraints`.
    ConflictOfInterest {
        constraint_id: Uuid,
    },
}

pub trait ExamStore: Send + Sync {
    /// Daftar agama tenant (`tenant_settings.religions`).
    fn religions(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<String>, ExamPortError>> + Send;

    fn list(
        &self,
        tenant: TenantId,
        scope: &ExamScope,
        query: &ExamQuery,
    ) -> impl Future<Output = Result<Vec<Exam>, ExamPortError>> + Send;

    fn find(
        &self,
        tenant: TenantId,
        id: ExamId,
    ) -> impl Future<Output = Result<Option<Exam>, ExamPortError>> + Send;

    /// Dalam satu transaksi: paket, sesi, dan kelas dikunci `FOR SHARE` dan harus belum dihapus,
    /// ujian disisipkan dengan token baru, `exam_questions` diisi seluruh soal paket yang belum
    /// dihapus menurut urutan paket, jadwal dan kelas peserta disimpan, lalu `audit`.
    fn create(
        &self,
        tenant: TenantId,
        exam: &NewExam,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<ExamSaved, ExamPortError>> + Send;

    /// Dalam satu transaksi: field, jadwal, dan kelas peserta diganti, token dibangkitkan ulang bila
    /// `regenerate_token`, `exam_questions` diisi ulang bila paket berganti, lalu `audit`. Bila
    /// paket berganti, batasan RBAC tenant dikunci dan SSD konflik kepentingan dicek terhadap
    /// Pengawas ujian ini.
    fn update(
        &self,
        tenant: TenantId,
        id: ExamId,
        body: &ExamBody,
        regenerate_token: bool,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<ExamSaved, ExamPortError>> + Send;

    /// Soft delete beserta `audit`; `false` bila ujian tidak ada atau sudah dihapus.
    fn delete(
        &self,
        tenant: TenantId,
        id: ExamId,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<bool, ExamPortError>> + Send;
}
