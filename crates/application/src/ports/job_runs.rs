//! Job on-demand milik tenant dan kunci idempoten (Q-115, Q-118). Implementasi di
//! `infrastructure`.
//!
//! `job_runs` (tabel tenant ber-RLS) menyimpan progres dan hasil yang dibaca pengguna; baris
//! `jobs` yang menjalankannya dibuat lewat fungsi `enqueue_tenant_job` dalam transaksi yang sama,
//! sehingga `ezcbt_app` tidak pernah menyentuh tabel `jobs` secara langsung.

use std::error::Error as StdError;
use std::fmt;
use std::future::Future;

use domain::identity::UserId;
use domain::tenant::TenantId;
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

/// Galat adapter job tenant; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter job tenant")]
pub struct JobRunError(#[source] pub Box<dyn StdError + Send + Sync>);

impl JobRunError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Request ber-`Idempotency-Key` (Q-115): kunci sama dari pengguna dan rute yang sama dengan isi
/// sama (`request_hash`) → jawaban pertama diulang.
#[derive(Clone, PartialEq, Eq)]
pub struct IdempotentRequest {
    pub key: Uuid,
    pub user: UserId,
    pub route: &'static str,
    /// SHA-256 atas rute dan isi request (ADR-0011).
    pub request_hash: [u8; 32],
}

impl fmt::Debug for IdempotentRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdempotentRequest")
            .field("key", &self.key)
            .field("route", &self.route)
            .finish_non_exhaustive()
    }
}

/// Keadaan kunci idempoten yang belum kedaluwarsa (24 jam, Q-115).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replay {
    /// Kunci belum dipakai.
    Fresh,
    /// Kunci dipakai request yang sama; isinya jawaban pertama.
    Same(Value),
    /// Kunci dipakai dengan isi, pengguna, atau rute berbeda → `409 idempotency_conflict`.
    Conflict,
}

/// Status job (sama dengan `jobs.status`, BE §12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
}

impl JobStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Queued, Self::Running, Self::Succeeded, Self::Failed]
            .into_iter()
            .find(|status| status.as_str() == text)
    }
}

/// Satu entri laporan galat per baris: `{row, field, code, constraint?}` (Q-115).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRowError {
    pub row: u32,
    pub field: String,
    pub code: String,
    pub constraint: Option<String>,
}

/// Angka progres sebuah job.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JobCounts {
    pub processed: u32,
    pub created: u32,
    pub updated: u32,
    pub failed: u32,
}

/// Job baru untuk [`TenantJobs::start`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewJobRun {
    pub id: Uuid,
    /// Hanya jenis yang diizinkan `enqueue_tenant_job`.
    pub kind: &'static str,
    pub created_by: UserId,
    pub total: u32,
    /// `jobs.payload`; tidak boleh memuat rahasia.
    pub payload: Value,
}

/// Satu baris `job_runs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRun {
    pub id: Uuid,
    pub kind: String,
    pub created_by: UserId,
    pub status: JobStatus,
    pub total: u32,
    pub counts: JobCounts,
    pub errors: Vec<JobRowError>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Hasil [`TenantJobs::start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartOutcome {
    Started,
    /// Request lain dengan kunci yang sama lebih dulu tersimpan; tidak ada yang dibuat.
    Replayed(Replay),
}

pub trait TenantJobs: Send + Sync {
    /// Keadaan kunci idempoten; baris yang lebih tua dari 24 jam dianggap tidak ada.
    fn replay(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
    ) -> impl Future<Output = Result<Replay, JobRunError>> + Send;

    /// Dalam satu transaksi: menyimpan kunci idempoten dengan `response`, membuat `job_runs`
    /// berstatus `queued`, dan membuat baris `jobs` lewat `enqueue_tenant_job`.
    fn start(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
        job: &NewJobRun,
        response: &Value,
    ) -> impl Future<Output = Result<StartOutcome, JobRunError>> + Send;

    /// `queued` → `running`; `None` bila job tidak ada atau tidak lagi `queued`.
    fn begin(
        &self,
        tenant: TenantId,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<JobRun>, JobRunError>> + Send;

    /// Menyimpan angka terbaru dan menambahkan `new_errors` ke laporan; `status` `succeeded` atau
    /// `failed` mengakhiri job.
    fn record(
        &self,
        tenant: TenantId,
        id: Uuid,
        status: JobStatus,
        counts: JobCounts,
        new_errors: &[JobRowError],
    ) -> impl Future<Output = Result<(), JobRunError>> + Send;

    /// Job yang ditinggalkan worker (lease habis pada percobaan terakhir) menjadi `failed` bila
    /// belum selesai. Mengembalikan baris yang diubah.
    fn abandon(
        &self,
        tenant: TenantId,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<JobRun>, JobRunError>> + Send;

    /// Job `id` di tenant itu, siapa pun pembuatnya (penyaringan pemilik di use case).
    fn get(
        &self,
        tenant: TenantId,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<JobRun>, JobRunError>> + Send;
}
