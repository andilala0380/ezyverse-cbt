//! Antrean job dan jadwal berulang (BE §12). Status `queued | running | succeeded | failed`, lease,
//! dan percobaan ulang mengikuti Q-048; jadwal cron 5 kolom dalam UTC mengikuti Q-049.

use std::error::Error as StdError;
use std::future::Future;
use std::time::Duration;

use domain::tenant::TenantId;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
#[error("galat antrean job")]
pub struct JobQueueError(#[source] pub Box<dyn StdError + Send + Sync>);

/// Job baru. `run_at` `None` = segera (waktu database).
#[derive(Debug, Clone)]
pub struct NewJob {
    pub id: Uuid,
    pub tenant_id: Option<TenantId>,
    pub kind: String,
    pub payload: serde_json::Value,
    pub dedupe_key: Option<String>,
    pub run_at: Option<OffsetDateTime>,
}

/// Job yang sedang dipegang worker ini (status `running`, lease milik worker).
#[derive(Debug, Clone, PartialEq)]
pub struct ClaimedJob {
    pub id: Uuid,
    pub tenant_id: Option<TenantId>,
    pub kind: String,
    pub payload: serde_json::Value,
    /// Termasuk percobaan ini.
    pub attempts: i32,
    pub max_attempts: i32,
}

/// Hasil [`JobQueue::fail`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailOutcome {
    /// Dikembalikan ke `queued` dengan `run_at` baru.
    Retrying { run_at: OffsetDateTime },
    /// `attempts` sudah mencapai `max_attempts`: status `failed`.
    Failed,
    /// Lease sudah bukan milik worker ini (habis dan diambil alih); tidak ada yang diubah.
    LeaseLost,
}

/// Hasil [`JobQueue::requeue_expired`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpiredLeases {
    /// Jumlah job yang dikembalikan ke `queued`.
    pub requeued: u64,
    /// Job yang menjadi `failed` karena percobaannya sudah habis.
    pub failed: Vec<AbandonedJob>,
}

/// Job yang ditinggalkan worker (lease habis) pada percobaan terakhirnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbandonedJob {
    pub id: Uuid,
    pub tenant_id: Option<TenantId>,
    pub kind: String,
}

/// Jadwal yang jatuh tempo, dibaca dalam transaksi [`JobQueue::fire_due_schedules`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueSchedule {
    pub kind: String,
    pub tenant_id: Option<TenantId>,
    pub cron: String,
    /// `next_run_at` yang sudah lewat.
    pub due_at: OffsetDateTime,
    /// Waktu database saat transaksi berjalan.
    pub now: OffsetDateTime,
}

/// Keputusan penjadwal untuk satu [`DueSchedule`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledRun {
    pub dedupe_key: String,
    pub next_run_at: OffsetDateTime,
}

/// Job yang dibuat dari jadwal; `created` `false` bila `dedupe_key` sudah ada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiredSchedule {
    pub kind: String,
    pub tenant_id: Option<TenantId>,
    pub dedupe_key: String,
    pub created: bool,
}

/// Penentu job dan `next_run_at` sebuah jadwal; `None` = jadwal dilewati (cron tidak valid).
pub type SchedulePlanner = dyn Fn(&DueSchedule) -> Option<ScheduledRun> + Send + Sync;

/// Antrean di tabel `jobs` dan `job_schedules` (role `ezcbt_worker`).
pub trait JobQueue: Send + Sync {
    /// `false` bila `dedupe_key` sudah dipakai job lain.
    fn enqueue(&self, job: NewJob) -> impl Future<Output = Result<bool, JobQueueError>> + Send;

    /// Mengambil paling banyak `limit` job `queued` yang `run_at`-nya sudah lewat, hanya untuk
    /// `kinds` yang dikenal pemanggil, memakai `FOR UPDATE SKIP LOCKED`. Job menjadi `running`,
    /// `attempts` bertambah satu, dan lease milik `worker` sampai `now() + lease`.
    fn claim(
        &self,
        worker: &str,
        kinds: &[String],
        limit: u32,
        lease: Duration,
    ) -> impl Future<Output = Result<Vec<ClaimedJob>, JobQueueError>> + Send;

    /// `false` bila lease sudah bukan milik `worker`.
    fn extend_lease(
        &self,
        id: Uuid,
        worker: &str,
        lease: Duration,
    ) -> impl Future<Output = Result<bool, JobQueueError>> + Send;

    /// `false` bila lease sudah bukan milik `worker`.
    fn complete(
        &self,
        id: Uuid,
        worker: &str,
    ) -> impl Future<Output = Result<bool, JobQueueError>> + Send;

    /// Mencatat kegagalan percobaan ini. Bila percobaan masih tersisa, job kembali `queued`
    /// dengan `run_at = now() + retry_after`; bila tidak, `failed`.
    fn fail(
        &self,
        id: Uuid,
        worker: &str,
        error: &str,
        retry_after: Duration,
    ) -> impl Future<Output = Result<FailOutcome, JobQueueError>> + Send;

    /// Job `running` yang lease-nya habis (worker mati) kembali ke `queued`, atau `failed` bila
    /// percobaannya sudah habis (Q-048).
    fn requeue_expired(&self) -> impl Future<Output = Result<ExpiredLeases, JobQueueError>> + Send;

    /// Dalam satu transaksi: mengunci jadwal aktif yang jatuh tempo (`SKIP LOCKED`), membuat job
    /// dengan `dedupe_key` dari `planner`, dan memajukan `next_run_at`.
    fn fire_due_schedules(
        &self,
        planner: &SchedulePlanner,
    ) -> impl Future<Output = Result<Vec<FiredSchedule>, JobQueueError>> + Send;

    /// Umur job `queued` tertua yang sudah jatuh tempo, per `kind` (metrik `jobs_lag_seconds`).
    fn lag_seconds(&self)
    -> impl Future<Output = Result<Vec<(String, f64)>, JobQueueError>> + Send;
}

/// Pembuatan partisi bulanan (BE §10.4, Q-045).
pub trait PartitionMaintenance: Send + Sync {
    /// Membuat partisi bulan berjalan dan `months_ahead` bulan berikutnya untuk setiap tabel
    /// `RANGE (created_at)`. Mengembalikan jumlah partisi baru.
    fn ensure_monthly_partitions(
        &self,
        months_ahead: u32,
    ) -> impl Future<Output = Result<u32, JobQueueError>> + Send;
}
