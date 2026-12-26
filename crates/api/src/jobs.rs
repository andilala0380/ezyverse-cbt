//! F1-02.2: `GET /api/v1/jobs/{id}` (PRD 9; Q-115, Q-118, Q-120 opsi a). Rute `.authenticated()`:
//! hanya pembuat job yang dapat membacanya; selain itu `404 not_found`. Progres langsung dikirim
//! event `job_progress` ke pembuatnya; rute ini untuk memuat ulang keadaan dan laporan galat.

use std::sync::Arc;

use application::job_runs::GetJobRun;
use application::ports::job_runs::{JobRowError, JobRun, TenantJobs};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use serde::Serialize;
use utoipa::ToSchema;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::routing::{RouteTable, get};

/// Dependensi rute job.
pub struct JobState<J> {
    get: Arc<GetJobRun<J>>,
    authenticator: Authenticator,
}

impl<J> Clone for JobState<J> {
    fn clone(&self) -> Self {
        Self {
            get: Arc::clone(&self.get),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<J: TenantJobs> JobState<J> {
    pub fn new(get: GetJobRun<J>, authenticator: Authenticator) -> Self {
        Self {
            get: Arc::new(get),
            authenticator,
        }
    }
}

impl<J> FromRef<JobState<J>> for Authenticator {
    fn from_ref(state: &JobState<J>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/jobs`.
pub fn routes<J: TenantJobs + 'static>(state: JobState<J>) -> RouteTable {
    RouteTable::new()
        .register(
            get("/api/v1/jobs/{id}")
                .authenticated()
                .handler(get_job::<J>),
        )
        .with_state(state)
}

/// Satu baris berkas yang ditolak.
#[derive(Debug, Serialize, ToSchema)]
pub struct JobErrorResponse {
    /// Nomor baris di spreadsheet (header = 1), atau urutan entri di ZIP foto.
    pub row: u32,
    /// Nama kolom, mis. `username` atau `kelas`; untuk foto, nama entri ZIP.
    pub field: String,
    /// Import siswa dan staf: `required`, `invalid`, `taken`, `role_conflict`,
    /// `duplicate_in_file`, `role_change_not_allowed`, `forbidden`, atau
    /// `constraint_violation`. Import foto: `not_found`, `duplicate_in_file`,
    /// `type_not_allowed`, atau `too_large`.
    pub code: String,
    /// Untuk `constraint_violation`: kode kendala, mis. `ssd_student_staff`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constraint: Option<String>,
}

impl From<JobRowError> for JobErrorResponse {
    fn from(error: JobRowError) -> Self {
        Self {
            row: error.row,
            field: error.field,
            code: error.code,
            constraint: error.constraint,
        }
    }
}

/// Keadaan job (Q-115).
#[derive(Debug, Serialize, ToSchema)]
pub struct JobResponse {
    /// `queued`, `running`, `succeeded`, atau `failed`.
    pub status: &'static str,
    /// Jenis job, mis. `import_students`.
    pub kind: String,
    pub total: u32,
    pub processed: u32,
    pub created: u32,
    pub updated: u32,
    pub failed: u32,
    /// Paling banyak 5.000 entri.
    pub errors: Vec<JobErrorResponse>,
}

impl From<JobRun> for JobResponse {
    fn from(run: JobRun) -> Self {
        Self {
            status: run.status.as_str(),
            kind: run.kind,
            total: run.total,
            processed: run.counts.processed,
            created: run.counts.created,
            updated: run.counts.updated,
            failed: run.counts.failed,
            errors: run.errors.into_iter().map(Into::into).collect(),
        }
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/jobs/{id}",
    tag = "jobs",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID job dari jawaban `202`.")),
    responses(
        (status = 200, description = "Keadaan job milik pemanggil.", body = JobResponse),
        (status = "default", description = "Galat (BE §7.1): `not_found` bila job tidak ada atau dibuat pengguna lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_job<J: TenantJobs>(
    State(state): State<JobState<J>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<JobResponse>, ApiError> {
    let who = principal.actor(client.ip);
    let run = state.get.execute(&who, &id).await?;
    Ok(Json(run.into()))
}
