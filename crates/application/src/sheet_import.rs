//! Bagian bersama import berkas `.xlsx` siswa dan staf (Q-115, Q-118, Q-143): pemeriksaan berkas,
//! pembuatan job, dan entri laporan galat. Penyimpanan barisnya di [`crate::student_import`] dan
//! [`crate::staff_import`].

use std::sync::Arc;

use domain::sheet_import::{
    MAX_IMPORT_BYTES, MAX_IMPORT_ROWS, RowError, SheetColumn, XLSX_CONTENT_TYPE, is_zip,
    storage_key,
};
use serde_json::Value;
use shared::error::AppError;
use uuid::Uuid;

use crate::media::file_rejected;
use crate::ports::authz::Principal;
use crate::ports::job_runs::{IdempotentRequest, JobRowError, NewJobRun, TenantJobs};
use crate::ports::sheets::{SheetError, SheetReader};
use crate::ports::storage::{ByteSource, ObjectStorage};
use crate::upload_job::{Chunks, launch, read_limited, replayed, request_hash};

/// Berkas yang sudah diperiksa dan siap dijadikan job.
pub(crate) struct CheckedSheet {
    request: IdempotentRequest,
    bytes: Vec<u8>,
    total: u32,
}

/// Hasil [`receive`].
pub(crate) enum Received {
    /// Kunci idempoten sudah dipakai untuk berkas yang sama; `job_id` yang sudah ada.
    Replayed(Uuid),
    New(CheckedSheet),
}

/// Membaca berkas `body` paling banyak [`MAX_IMPORT_BYTES`], memeriksa kunci idempoten `key`, lalu
/// memastikan berkasnya `.xlsx` yang terbaca dengan paling banyak [`MAX_IMPORT_ROWS`] baris data.
pub(crate) async fn receive<C, R, J, B>(
    reader: &R,
    jobs: &J,
    who: &Principal,
    route: &'static str,
    key: Uuid,
    body: B,
) -> Result<Received, AppError>
where
    C: SheetColumn,
    R: SheetReader<C>,
    J: TenantJobs,
    B: ByteSource,
{
    let bytes = read_limited(body, MAX_IMPORT_BYTES).await?;
    let request = IdempotentRequest {
        key,
        user: who.user,
        route,
        request_hash: request_hash(route, &bytes),
    };
    if let Some(id) = replayed(jobs.replay(who.tenant, &request).await?)? {
        return Ok(Received::Replayed(id));
    }
    if !is_zip(&bytes) {
        return Err(file_rejected("type_not_allowed"));
    }
    let rows = match reader.read(bytes.clone(), MAX_IMPORT_ROWS).await {
        Ok(rows) => rows,
        Err(SheetError::Unreadable(error)) => {
            tracing::debug!(%error, "berkas import tidak terbaca");
            return Err(file_rejected("type_not_allowed"));
        }
        Err(SheetError::CompressionRatio) => return Err(file_rejected("compression_ratio")),
        Err(SheetError::TooManyRows) => return Err(file_rejected("too_large")),
        Err(error @ SheetError::Failed(_)) => return Err(AppError::internal(error)),
    };
    let total = u32::try_from(rows.len()).map_err(AppError::internal)?;
    Ok(Received::New(CheckedSheet {
        request,
        bytes,
        total,
    }))
}

/// Menyimpan berkas lalu membuat job `kind`; mengembalikan `job_id`.
pub(crate) async fn enqueue<S: ObjectStorage, J: TenantJobs>(
    storage: &S,
    jobs: &J,
    who: &Principal,
    kind: &'static str,
    payload: Value,
    sheet: CheckedSheet,
) -> Result<Uuid, AppError> {
    let id = Uuid::now_v7();
    let job = NewJobRun {
        id,
        kind,
        created_by: who.user,
        total: sheet.total,
        payload,
    };
    launch(
        storage,
        jobs,
        who.tenant,
        &sheet.request,
        &job,
        &storage_key(who.tenant, id),
        XLSX_CONTENT_TYPE,
        Chunks::new(Arc::from(sheet.bytes)),
    )
    .await
}

/// Laporan galat sebagai entri `job_runs.errors`.
pub(crate) fn job_row_error<C: SheetColumn>(error: &RowError<C>) -> JobRowError {
    JobRowError {
        row: error.row,
        field: error.field.name().to_owned(),
        code: error.code.code().to_owned(),
        constraint: error.code.constraint().map(str::to_owned),
    }
}
