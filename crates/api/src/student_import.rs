//! F1-02.2: `POST /api/v1/admin/students/import` (PRD MST-01, 8, 9; Q-115, Q-118). Rute
//! dideklarasikan `.perm(master:manage)`; use case memutuskan lewat `Authorizer` sebelum header
//! `Idempotency-Key` dan body diperiksa. Berkas diperiksa, disimpan ke object storage, lalu
//! dikerjakan job `import_students` di worker; jawabannya `202` dengan id job.

use std::sync::Arc;

use application::media::{FILE_FIELD, file_rejected};
use application::ports::authz::Authorizer;
use application::ports::job_runs::TenantJobs;
use application::ports::sheets::SheetReader;
use application::ports::storage::ObjectStorage;
use application::student_import::StartStudentImport;
use axum::Json;
use axum::extract::{FromRef, FromRequest, Multipart, Request, State};
use axum::http::{HeaderMap, StatusCode};
use domain::authz::catalog::perm::MASTER_MANAGE;
use domain::sheet_import::MAX_IMPORT_BYTES;
use domain::student_import::Column;
use serde::Serialize;
use shared::error::{AppError, FieldError};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::routing::{RouteTable, post};
use crate::upload::{
    FieldSource, MULTIPART_OVERHEAD_BYTES, declared_too_large, multipart_rejected,
};

/// Header kunci idempoten (Q-115).
pub const IDEMPOTENCY_KEY: &str = "Idempotency-Key";

/// Batas body request: berkas terbesar ditambah kerangka multipart. Berkas sendiri dihitung dan
/// dihentikan oleh use case di [`MAX_IMPORT_BYTES`].
pub const BODY_LIMIT_BYTES: u64 = MAX_IMPORT_BYTES + MULTIPART_OVERHEAD_BYTES;

/// Dependensi rute import siswa.
pub struct StudentImportState<S, R, J, A> {
    start: Arc<StartStudentImport<S, R, J, A>>,
    authenticator: Authenticator,
}

impl<S, R, J, A> Clone for StudentImportState<S, R, J, A> {
    fn clone(&self) -> Self {
        Self {
            start: Arc::clone(&self.start),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, R, J, A> StudentImportState<S, R, J, A>
where
    S: ObjectStorage,
    R: SheetReader<Column>,
    J: TenantJobs,
    A: Authorizer,
{
    pub fn new(start: StartStudentImport<S, R, J, A>, authenticator: Authenticator) -> Self {
        Self {
            start: Arc::new(start),
            authenticator,
        }
    }
}

impl<S, R, J, A> FromRef<StudentImportState<S, R, J, A>> for Authenticator {
    fn from_ref(state: &StudentImportState<S, R, J, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/students/import`.
pub fn routes<S, R, J, A>(state: StudentImportState<S, R, J, A>) -> RouteTable
where
    S: ObjectStorage + 'static,
    R: SheetReader<Column> + 'static,
    J: TenantJobs + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/students/import")
                .perm(MASTER_MANAGE)
                .handler(import_students::<S, R, J, A>)
                .body_limit(usize::try_from(BODY_LIMIT_BYTES).unwrap_or(usize::MAX)),
        )
        .with_state(state)
}

/// Job import yang dibuat. Progresnya dikirim event `job_progress` ke pembuatnya.
#[derive(Debug, Serialize, ToSchema)]
pub struct JobAccepted {
    pub job_id: String,
}

/// Body `multipart/form-data`.
#[derive(ToSchema)]
pub struct StudentImportForm {
    /// Satu berkas `.xlsx`, maks. 5 MB dan 5.000 baris data. Sheet pertama, header di baris 1:
    /// `username`, `nama`, `kelas` wajib; `nisn`, `agama`, `sesi`, `ruang`, `password` opsional.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

/// UUID dari header `Idempotency-Key`: tidak ada → `required`, bukan UUID → `invalid`.
pub(crate) fn idempotency_key(headers: &HeaderMap) -> Result<Uuid, AppError> {
    let rejected = |code: &str| {
        AppError::validation(vec![FieldError {
            field: IDEMPOTENCY_KEY.to_owned(),
            code: code.to_owned(),
        }])
    };
    let value = headers
        .get(IDEMPOTENCY_KEY)
        .ok_or_else(|| rejected("required"))?;
    value
        .to_str()
        .ok()
        .and_then(|text| Uuid::parse_str(text.trim()).ok())
        .ok_or_else(|| rejected("invalid"))
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/students/import",
    tag = "master",
    security(("bearer" = [])),
    params(
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan berkas yang sama dalam 24 jam mengembalikan job yang sama."),
    ),
    request_body(content = StudentImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 202, description = "Berkas diterima; baris dikerjakan job latar.", body = JobAccepted),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage` pada tenant, `tenant_suspended`, `validation_failed` (`required`, `invalid` untuk `Idempotency-Key`; `required`, `too_large`, `type_not_allowed` untuk `file`), `idempotency_conflict` bila kunci sudah dipakai dengan berkas lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn import_students<S, R, J, A>(
    State(state): State<StudentImportState<S, R, J, A>>,
    principal: Principal,
    Client(client): Client,
    request: Request,
) -> Result<(StatusCode, Json<JobAccepted>), ApiError>
where
    S: ObjectStorage,
    R: SheetReader<Column>,
    J: TenantJobs,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let permit = state.start.permit(&who).await?;
    let key = idempotency_key(request.headers())?;
    if declared_too_large(&request, BODY_LIMIT_BYTES) {
        return Err(file_rejected("too_large").into());
    }
    let mut multipart = Multipart::from_request(request, &())
        .await
        .map_err(|_| ApiError::from(file_rejected("required")))?;
    loop {
        let field = multipart
            .next_field()
            .await
            .map_err(multipart_rejected)?
            .ok_or_else(|| ApiError::from(file_rejected("required")))?;
        if field.name() == Some(FILE_FIELD) {
            let id = permit.start(key, FieldSource(field)).await?;
            return Ok((
                StatusCode::ACCEPTED,
                Json(JobAccepted {
                    job_id: id.to_string(),
                }),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn fields(error: AppError) -> Vec<(String, String)> {
        match error {
            AppError::Validation { fields, .. } => {
                fields.into_iter().map(|f| (f.field, f.code)).collect()
            }
            other => panic!("bukan validasi: {other:?}"),
        }
    }

    #[test]
    fn kunci_idempoten_wajib_uuid() {
        let mut headers = HeaderMap::new();
        assert_eq!(
            fields(idempotency_key(&headers).unwrap_err()),
            [(IDEMPOTENCY_KEY.to_owned(), "required".to_owned())]
        );
        headers.insert(IDEMPOTENCY_KEY, HeaderValue::from_static("bukan-uuid"));
        assert_eq!(
            fields(idempotency_key(&headers).unwrap_err()),
            [(IDEMPOTENCY_KEY.to_owned(), "invalid".to_owned())]
        );
        let key = "0193a000-0000-7000-8000-000000000001";
        headers.insert(IDEMPOTENCY_KEY, HeaderValue::from_static(key));
        assert_eq!(
            idempotency_key(&headers).unwrap(),
            Uuid::parse_str(key).unwrap()
        );
    }
}
