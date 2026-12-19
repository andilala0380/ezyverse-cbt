//! Runner job (BE §12, Q-048).
//!
//! Setiap putaran: lease yang habis dikembalikan, jadwal jatuh tempo diubah menjadi job, metrik
//! `jobs_lag_seconds` diperbarui, lalu job diambil sebanyak slot kosong (paling banyak
//! `batch_size` berjalan bersamaan). Job dijalankan bersamaan, bukan berurutan, dan lease-nya
//! diperpanjang tiap sepertiga lease selama handler berjalan, sehingga job panjang tidak diambil
//! alih worker lain. Gagal → `queued` lagi dengan backoff `min(30 detik × 2^(attempts−1), 1 jam)`;
//! setelah `max_attempts` → `failed`, log `error`, dan counter `jobs_failed_total{kind}`.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use application::ports::jobs::{AbandonedJob, ClaimedJob, FailOutcome, JobQueue};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until};

use crate::scheduler;

/// Hasil handler: pesan galat disimpan di `jobs.last_error`, jadi tidak boleh memuat rahasia,
/// token, atau isi jawaban (AGENT.md §8).
pub type HandlerFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// Pelaksana satu `kind` job.
pub trait JobHandler: Send + Sync + 'static {
    fn kind(&self) -> &'static str;

    fn run(self: Arc<Self>, job: ClaimedJob) -> HandlerFuture;

    /// Dipanggil setelah job ini menjadi `failed` karena lease habis pada percobaan terakhir
    /// (worker sebelumnya mati), untuk membereskan keadaan yang ditinggalkan. Bawaan: tidak ada.
    fn abandoned(self: Arc<Self>, _job: AbandonedJob) -> HandlerFuture {
        Box::pin(async { Ok(()) })
    }
}

/// Angka antrean dari konfigurasi (`WORKER_*`, Q-048).
#[derive(Debug, Clone, Copy)]
pub struct RunnerSettings {
    pub poll_interval: Duration,
    pub batch_size: u32,
    pub lease: Duration,
}

const BACKOFF_BASE_SECS: u64 = 30;
const BACKOFF_MAX_SECS: u64 = 3600;

/// Jeda sebelum percobaan berikutnya; `attempts` termasuk percobaan yang baru gagal (Q-048).
pub fn backoff(attempts: i32) -> Duration {
    let exponent = u32::try_from(attempts.max(1) - 1).unwrap_or(0).min(16);
    Duration::from_secs((BACKOFF_BASE_SECS << exponent).min(BACKOFF_MAX_SECS))
}

/// Pesan galat beserta rantai penyebabnya.
pub fn error_chain(error: &(dyn StdError + 'static)) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

pub struct Runner<Q> {
    queue: Arc<Q>,
    worker_id: String,
    settings: RunnerSettings,
    handlers: HashMap<&'static str, Arc<dyn JobHandler>>,
    kinds: Vec<String>,
}

impl<Q: JobQueue + 'static> Runner<Q> {
    pub fn new(
        queue: Arc<Q>,
        worker_id: String,
        settings: RunnerSettings,
        handlers: Vec<Arc<dyn JobHandler>>,
    ) -> Self {
        let handlers: HashMap<_, _> = handlers.into_iter().map(|h| (h.kind(), h)).collect();
        let mut kinds: Vec<String> = handlers.keys().map(|k| (*k).to_owned()).collect();
        kinds.sort();
        Self {
            queue,
            worker_id,
            settings,
            handlers,
            kinds,
        }
    }

    /// Berjalan sampai `shutdown` selesai, lalu menunggu job yang sedang berjalan.
    pub async fn run(self, shutdown: impl Future<Output = ()>) {
        tokio::pin!(shutdown);
        let mut in_flight = JoinSet::new();
        let mut next_maintenance = Instant::now();
        loop {
            while in_flight.try_join_next().is_some() {}
            if Instant::now() >= next_maintenance {
                self.maintenance().await;
                next_maintenance = Instant::now() + self.settings.poll_interval;
            }
            let free = usize::try_from(self.settings.batch_size)
                .unwrap_or(usize::MAX)
                .saturating_sub(in_flight.len());
            if free > 0 {
                self.claim(free, &mut in_flight).await;
            }
            tokio::select! {
                () = &mut shutdown => break,
                () = sleep_until(next_maintenance) => {}
                Some(_) = in_flight.join_next(), if !in_flight.is_empty() => {}
            }
        }
        tracing::info!(
            running = in_flight.len(),
            "worker berhenti mengambil job; menunggu job berjalan"
        );
        while in_flight.join_next().await.is_some() {}
    }

    async fn maintenance(&self) {
        match self.queue.requeue_expired().await {
            Ok(report) => {
                if report.requeued > 0 {
                    tracing::warn!(
                        count = report.requeued,
                        "lease job habis; dikembalikan ke antrean"
                    );
                }
                for job in report.failed {
                    let (id, kind) = (job.id, job.kind.clone());
                    tracing::error!(alert = true, %id, %kind, "job gagal: lease habis pada percobaan terakhir");
                    metrics::counter!("jobs_failed_total", "kind" => kind.clone()).increment(1);
                    if let Some(handler) = self.handlers.get(kind.as_str()).cloned()
                        && let Err(error) = handler.abandoned(job).await
                    {
                        tracing::error!(%id, %kind, %error, "pembersihan job yang ditinggalkan gagal");
                    }
                }
            }
            Err(error) => tracing::error!(error = %error_chain(&error), "pengembalian lease gagal"),
        }
        match self.queue.fire_due_schedules(&scheduler::plan).await {
            Ok(fired) => {
                for f in fired.iter().filter(|f| f.created) {
                    tracing::info!(kind = %f.kind, dedupe_key = %f.dedupe_key, "job terjadwal dibuat");
                }
            }
            Err(error) => tracing::error!(error = %error_chain(&error), "penjadwal gagal"),
        }
        match self.queue.lag_seconds().await {
            Ok(lags) => {
                let lags: HashMap<String, f64> = lags.into_iter().collect();
                for kind in &self.kinds {
                    let lag = lags.get(kind).copied().unwrap_or(0.0);
                    metrics::gauge!("jobs_lag_seconds", "kind" => kind.clone()).set(lag);
                }
                for (kind, lag) in lags {
                    if !self.handlers.contains_key(kind.as_str()) {
                        metrics::gauge!("jobs_lag_seconds", "kind" => kind).set(lag);
                    }
                }
            }
            Err(error) => tracing::error!(error = %error_chain(&error), "metrik lag job gagal"),
        }
    }

    async fn claim(&self, free: usize, in_flight: &mut JoinSet<()>) {
        let limit = u32::try_from(free).unwrap_or(u32::MAX);
        let jobs = match self
            .queue
            .claim(&self.worker_id, &self.kinds, limit, self.settings.lease)
            .await
        {
            Ok(jobs) => jobs,
            Err(error) => {
                tracing::error!(error = %error_chain(&error), "pengambilan job gagal");
                return;
            }
        };
        for job in jobs {
            let Some(handler) = self.handlers.get(job.kind.as_str()).cloned() else {
                // Tidak terjadi: claim hanya meminta kind yang terdaftar. Lease akan habis.
                tracing::error!(kind = %job.kind, "job tanpa handler");
                continue;
            };
            in_flight.spawn(execute(
                Arc::clone(&self.queue),
                handler,
                job,
                self.worker_id.clone(),
                self.settings.lease,
            ));
        }
    }
}

async fn execute<Q: JobQueue>(
    queue: Arc<Q>,
    handler: Arc<dyn JobHandler>,
    job: ClaimedJob,
    worker: String,
    lease: Duration,
) {
    let id = job.id;
    let kind = job.kind.clone();
    let attempts = job.attempts;

    // Handler berjalan di task sendiri agar panik tercatat sebagai kegagalan job.
    let mut work = tokio::spawn(handler.run(job));
    let beat_every = (lease / 3).max(Duration::from_millis(100));
    let mut beat = tokio::time::interval_at(Instant::now() + beat_every, beat_every);
    let joined = loop {
        tokio::select! {
            joined = &mut work => break joined,
            _ = beat.tick() => match queue.extend_lease(id, &worker, lease).await {
                Ok(true) => {}
                Ok(false) => tracing::warn!(%id, %kind, "lease job sudah bukan milik worker ini"),
                Err(error) => tracing::warn!(%id, %kind, error = %error_chain(&error), "perpanjangan lease gagal"),
            },
        }
    };
    let result = match joined {
        Ok(result) => result,
        Err(error) if error.is_panic() => Err("handler panik".to_owned()),
        Err(_) => Err("handler dibatalkan".to_owned()),
    };

    match result {
        Ok(()) => match queue.complete(id, &worker).await {
            Ok(true) => tracing::info!(%id, %kind, "job selesai"),
            Ok(false) => {
                tracing::warn!(%id, %kind, "job selesai tetapi lease sudah diambil alih")
            }
            Err(error) => {
                tracing::error!(%id, %kind, error = %error_chain(&error), "status selesai gagal disimpan")
            }
        },
        Err(message) => match queue.fail(id, &worker, &message, backoff(attempts)).await {
            Ok(FailOutcome::Retrying { run_at }) => {
                tracing::warn!(%id, %kind, attempts, %run_at, error = %message, "job gagal; dicoba lagi")
            }
            Ok(FailOutcome::Failed) => {
                tracing::error!(alert = true, %id, %kind, attempts, error = %message, "job gagal: percobaan habis");
                metrics::counter!("jobs_failed_total", "kind" => kind).increment(1);
            }
            Ok(FailOutcome::LeaseLost) => {
                tracing::warn!(%id, %kind, error = %message, "job gagal tetapi lease sudah diambil alih")
            }
            Err(error) => {
                tracing::error!(%id, %kind, error = %error_chain(&error), "status gagal tidak tersimpan")
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_eksponensial_dengan_batas_satu_jam() {
        assert_eq!(backoff(1), Duration::from_secs(30));
        assert_eq!(backoff(2), Duration::from_secs(60));
        assert_eq!(backoff(3), Duration::from_secs(120));
        assert_eq!(backoff(7), Duration::from_secs(1920));
        assert_eq!(backoff(8), Duration::from_secs(3600));
        assert_eq!(backoff(1000), Duration::from_secs(3600));
        assert_eq!(backoff(0), Duration::from_secs(30));
    }
}
