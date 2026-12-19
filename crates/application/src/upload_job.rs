//! Bagian bersama job dari berkas unggahan (import siswa, ZIP foto; Q-115, Q-118, Q-121).
//!
//! API: berkas dibaca dengan batas ukuran, kunci idempoten diperiksa (`request_hash`, ADR-0011),
//! berkas disimpan di object storage, lalu `job_runs` + `jobs` dibuat bersama kunci idempoten
//! dalam satu transaksi; objek dihapus bila langkah terakhir gagal atau kalah balapan.
//!
//! Worker: progres disimpan di `job_runs` dan disiarkan `job_progress` ke pembuat job paling banyak
//! satu kali per [`PROGRESS_INTERVAL`] (ditambah event akhir).

use std::sync::Arc;
use std::time::{Duration, Instant};

use domain::identity::UserId;
use domain::student_import::MAX_ROW_ERRORS;
use domain::tenant::TenantId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared::error::{AppError, ConflictCode, FieldError};
use uuid::Uuid;

use crate::media::{FILE_FIELD, file_rejected};
use crate::ports::job_runs::{
    IdempotentRequest, JobCounts, JobRowError, JobRun, JobRunError, JobStatus, NewJobRun, Replay,
    StartOutcome, TenantJobs,
};
use crate::ports::realtime::{Event, EventPublisher};
use crate::ports::storage::{ByteSource, ObjectStorage, PutError, StoragePortError, StreamError};

/// Jarak minimum antar-event `job_progress` (Q-115).
pub const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);

impl From<JobRunError> for AppError {
    fn from(err: JobRunError) -> Self {
        AppError::internal(err)
    }
}

/// `request_hash` = SHA-256(rute ‖ 0x00 ‖ isi berkas).
pub fn request_hash(route: &str, body: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(route.as_bytes());
    hasher.update([0]);
    hasher.update(body);
    hasher.finalize().into()
}

fn job_id_of(response: &Value) -> Result<Uuid, AppError> {
    response
        .get("job_id")
        .and_then(Value::as_str)
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| AppError::internal("jawaban idempoten tanpa job_id"))
}

/// `Some(job_id)` untuk request yang diulang; `None` bila kunci belum dipakai.
pub(crate) fn replayed(replay: Replay) -> Result<Option<Uuid>, AppError> {
    match replay {
        Replay::Fresh => Ok(None),
        Replay::Same(response) => job_id_of(&response).map(Some),
        Replay::Conflict => Err(AppError::Conflict {
            code: ConflictCode::IdempotencyConflict,
            details: Value::Null,
        }),
    }
}

/// Menghapus objek berkas unggahan; kegagalan hanya dicatat.
pub(crate) async fn remove_object<S: ObjectStorage>(storage: &S, key: &str) {
    if let Err(error) = storage.delete(key).await {
        tracing::error!(%key, error = %error, "berkas unggahan yatim gagal dihapus");
    }
}

/// Seluruh berkas, paling banyak `limit` byte; kosong → `required`.
pub(crate) async fn read_limited<B: ByteSource>(
    mut body: B,
    limit: u64,
) -> Result<Vec<u8>, AppError> {
    let mut bytes = Vec::new();
    loop {
        match body.next_chunk().await {
            Ok(Some(chunk)) => {
                bytes.extend_from_slice(&chunk);
                if bytes.len() as u64 > limit {
                    return Err(file_rejected("too_large"));
                }
            }
            Ok(None) => break,
            Err(StreamError::TooLarge) => return Err(file_rejected("too_large")),
            Err(StreamError::Broken(error)) => {
                tracing::debug!(%error, "body unggahan gagal dibaca");
                return Err(AppError::validation(Vec::new()));
            }
        }
    }
    if bytes.is_empty() {
        return Err(AppError::validation(vec![FieldError {
            field: FILE_FIELD.to_owned(),
            code: "required".to_owned(),
        }]));
    }
    Ok(bytes)
}

/// Isi berkas di memori sebagai [`ByteSource`], per bagian 8 MB.
pub(crate) struct Chunks {
    bytes: Arc<[u8]>,
    offset: usize,
}

impl Chunks {
    const SIZE: usize = 8 * 1024 * 1024;

    pub(crate) fn new(bytes: Arc<[u8]>) -> Self {
        Self { bytes, offset: 0 }
    }
}

impl ByteSource for Chunks {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        let rest = self.bytes.get(self.offset..).unwrap_or_default();
        if rest.is_empty() {
            return Ok(None);
        }
        let chunk = rest.get(..Self::SIZE).unwrap_or(rest);
        self.offset += chunk.len();
        Ok(Some(chunk.to_vec()))
    }
}

/// Berkas yang sudah diperiksa disimpan di `object`, lalu job dibuat bersama kunci idempoten.
/// Mengembalikan `job_id`; request lain yang menang balapan dengan kunci yang sama mengembalikan
/// job miliknya.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn launch<S: ObjectStorage, J: TenantJobs>(
    storage: &S,
    jobs: &J,
    tenant: TenantId,
    request: &IdempotentRequest,
    job: &NewJobRun,
    object: &str,
    content_type: &str,
    file: impl ByteSource,
) -> Result<Uuid, AppError> {
    match storage.put_stream(object, content_type, file).await {
        Ok(_) => {}
        Err(PutError::Source(error)) => return Err(AppError::internal(error)),
        Err(PutError::Storage(error)) => return Err(error.into()),
    }
    let response = json!({ "job_id": job.id.to_string() });
    match jobs.start(tenant, request, job, &response).await {
        Ok(StartOutcome::Started) => Ok(job.id),
        Ok(StartOutcome::Replayed(replay)) => {
            remove_object(storage, object).await;
            replayed(replay)?.ok_or_else(|| AppError::internal("kunci idempoten hilang"))
        }
        Err(error) => {
            remove_object(storage, object).await;
            Err(error.into())
        }
    }
}

/// Galat mengunduh berkas job dari object storage.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("berkas job tidak ada di object storage")]
    Missing,
    #[error("berkas job di object storage melebihi batas ukuran")]
    TooLarge,
    #[error(transparent)]
    Storage(#[from] StoragePortError),
}

/// Seluruh objek `object`, paling banyak `limit` byte.
pub(crate) async fn download<S: ObjectStorage>(
    storage: &S,
    object: &str,
    limit: u64,
) -> Result<Vec<u8>, DownloadError> {
    let mut reader = storage
        .get_stream(object)
        .await?
        .ok_or(DownloadError::Missing)?;
    let mut bytes = Vec::new();
    loop {
        match reader.next_chunk().await {
            Ok(Some(chunk)) => bytes.extend_from_slice(&chunk),
            Ok(None) => break,
            Err(error) => return Err(StoragePortError::new(error).into()),
        }
        if bytes.len() as u64 > limit {
            return Err(DownloadError::TooLarge);
        }
    }
    Ok(bytes)
}

/// Angka dan galat job yang belum disimpan; event digabung per [`PROGRESS_INTERVAL`].
pub(crate) struct Progress {
    pub(crate) kind: &'static str,
    pub(crate) id: Uuid,
    pub(crate) owner: UserId,
    pub(crate) total: u32,
    pub(crate) counts: JobCounts,
    /// Galat yang belum disimpan ke `job_runs`.
    pending: Vec<JobRowError>,
    /// Jumlah galat yang sudah atau akan disimpan; berhenti di [`MAX_ROW_ERRORS`].
    reported: usize,
    last_flush: Instant,
}

impl Progress {
    pub(crate) fn new(kind: &'static str, run: &JobRun) -> Self {
        Self {
            kind,
            id: run.id,
            owner: run.created_by,
            total: run.total,
            counts: run.counts,
            pending: Vec::new(),
            reported: run.errors.len(),
            last_flush: Instant::now(),
        }
    }

    /// Satu baris atau entri gagal, dengan galatnya.
    pub(crate) fn reject(&mut self, errors: impl IntoIterator<Item = JobRowError>) {
        self.counts.failed += 1;
        for error in errors {
            if self.reported >= MAX_ROW_ERRORS {
                break;
            }
            self.pending.push(error);
            self.reported += 1;
        }
    }

    /// `true` paling banyak sekali per [`PROGRESS_INTERVAL`].
    pub(crate) fn due(&mut self) -> bool {
        if self.last_flush.elapsed() < PROGRESS_INTERVAL {
            return false;
        }
        self.last_flush = Instant::now();
        true
    }

    /// Menyimpan angka dan galat yang tertunda, lalu menyiarkan `job_progress`.
    pub(crate) async fn flush<J: TenantJobs, P: EventPublisher>(
        &mut self,
        jobs: &J,
        publisher: &P,
        tenant: TenantId,
        status: JobStatus,
    ) -> Result<(), JobRunError> {
        let errors = std::mem::take(&mut self.pending);
        jobs.record(tenant, self.id, status, self.counts, &errors)
            .await?;
        self.publish(publisher, tenant, status).await;
        Ok(())
    }

    /// Menyiarkan `job_progress` ke pembuat job.
    pub(crate) async fn publish<P: EventPublisher>(
        &self,
        publisher: &P,
        tenant: TenantId,
        status: JobStatus,
    ) {
        let event = Event::JobProgress {
            user: self.owner,
            job: self.id,
            kind: self.kind,
            status: status.as_str(),
            processed: self.counts.processed,
            total: self.total,
        };
        publisher.publish(tenant, &event).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_bergantung_rute_dan_isi() {
        let route = "POST /api/v1/x";
        assert_ne!(request_hash(route, b"a"), request_hash(route, b"b"));
        assert_ne!(request_hash("POST /y", b"a"), request_hash(route, b"a"));
        assert_eq!(request_hash(route, b"a"), request_hash(route, b"a"));
    }

    #[tokio::test]
    async fn potongan_berkas_berurutan() {
        let bytes: Vec<u8> = (0..(Chunks::SIZE * 2 + 3))
            .map(|i| (i % 251) as u8)
            .collect();
        let mut source = Chunks::new(Arc::from(bytes.clone()));
        let mut joined = Vec::new();
        let mut parts = 0;
        while let Some(chunk) = source.next_chunk().await.unwrap() {
            joined.extend_from_slice(&chunk);
            parts += 1;
        }
        assert_eq!(parts, 3);
        assert_eq!(joined, bytes);
        let mut empty = Chunks::new(Arc::from(Vec::new()));
        assert_eq!(empty.next_chunk().await.unwrap(), None);
    }
}
