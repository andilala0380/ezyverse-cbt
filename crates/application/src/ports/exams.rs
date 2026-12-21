//! Ujian (PRD EXM-01..03; Q-128 opsi a). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::exam::{ExamId, ExamToken};
use domain::identity::UserId;
use domain::master::{ExamTypeId, SubjectId};
use domain::question_bank::QuestionPackageId;
use domain::tenant::TenantId;
use time::OffsetDateTime;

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
}

/// Satu ujian yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exam {
    pub id: ExamId,
    pub body: ExamBody,
    pub token: ExamToken,
    /// Jumlah baris `exam_questions` ujian ini.
    pub question_count: u32,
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
}

impl ExamScope {
    pub fn contains(&self, exam: &Exam) -> bool {
        self.all || self.exams.contains(&exam.id) || self.subjects.contains(&exam.body.subject_id)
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
}

pub trait ExamStore: Send + Sync {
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

    /// Dalam satu transaksi: paket dikunci `FOR SHARE`, ujian disisipkan dengan token baru,
    /// `exam_questions` diisi seluruh soal paket yang belum dihapus menurut urutan paket, lalu
    /// `audit`.
    fn create(
        &self,
        tenant: TenantId,
        exam: &NewExam,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<ExamSaved, ExamPortError>> + Send;

    /// Dalam satu transaksi: field diganti, token dibangkitkan ulang bila `regenerate_token`,
    /// `exam_questions` diisi ulang bila paket berganti, lalu `audit`.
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
