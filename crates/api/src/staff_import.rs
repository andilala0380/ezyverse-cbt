//! F1-03.2: `POST /api/v1/admin/system-users/import` (PRD MST-08, 8, 9; Q-109, Q-143). Rute
//! dideklarasikan `.perm(users:manage)`; use case memutuskan lewat `Authorizer` sebelum header
//! `Idempotency-Key` dan body diperiksa. Berkas diperiksa, disimpan ke object storage, lalu
//! dikerjakan job `import_staff` di worker; jawabannya `202` dengan id job.

use std::sync::Arc;

use application::media::{FILE_FIELD, file_rejected};
use application::ports::authz::Authorizer;
use application::ports::job_runs::TenantJobs;
use application::ports::sheets::SheetReader;
use application::ports::storage::ObjectStorage;
use application::staff_import::StartStaffImport;
use axum::Json;
use axum::extract::{FromRef, FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::USERS_MANAGE;
use domain::staff_import::Column;
use utoipa::ToSchema;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::routing::{RouteTable, post};
use crate::student_import::{BODY_LIMIT_BYTES, JobAccepted, idempotency_key};
use crate::upload::{FieldSource, declared_too_large, multipart_rejected};

/// Dependensi rute import guru dan staf.
pub struct StaffImportState<S, R, J, A> {
    start: Arc<StartStaffImport<S, R, J, A>>,
    authenticator: Authenticator,
}

impl<S, R, J, A> Clone for StaffImportState<S, R, J, A> {
    fn clone(&self) -> Self {
        Self {
            start: Arc::clone(&self.start),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, R, J, A> StaffImportState<S, R, J, A>
where
    S: ObjectStorage,
    R: SheetReader<Column>,
    J: TenantJobs,
    A: Authorizer,
{
    pub fn new(start: StartStaffImport<S, R, J, A>, authenticator: Authenticator) -> Self {
        Self {
            start: Arc::new(start),
            authenticator,
        }
    }
}

impl<S, R, J, A> FromRef<StaffImportState<S, R, J, A>> for Authenticator {
    fn from_ref(state: &StaffImportState<S, R, J, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/system-users/import`.
pub fn routes<S, R, J, A>(state: StaffImportState<S, R, J, A>) -> RouteTable
where
    S: ObjectStorage + 'static,
    R: SheetReader<Column> + 'static,
    J: TenantJobs + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/system-users/import")
                .perm(USERS_MANAGE)
                .handler(import_staff::<S, R, J, A>)
                .body_limit(usize::try_from(BODY_LIMIT_BYTES).unwrap_or(usize::MAX)),
        )
        .with_state(state)
}

/// Body `multipart/form-data`.
#[derive(ToSchema)]
pub struct StaffImportForm {
    /// Satu berkas `.xlsx`, maks. 5 MB dan 5.000 baris data. Sheet pertama, header di baris 1:
    /// `username` dan `nama` wajib; `peran` (kode atau nama peran sistem) dan `password` (8–64
    /// karakter) wajib untuk akun baru. Peran akun yang sudah ada tidak diubah.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/system-users/import",
    tag = "staff",
    security(("bearer" = [])),
    params(
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan berkas yang sama dalam 24 jam mengembalikan job yang sama."),
    ),
    request_body(content = StaffImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 202, description = "Berkas diterima; baris dikerjakan job latar.", body = JobAccepted),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `users:manage` pada tenant, `tenant_suspended`, `validation_failed` (`required`, `invalid` untuk `Idempotency-Key`; `required`, `too_large`, `type_not_allowed` untuk `file`), `idempotency_conflict` bila kunci sudah dipakai dengan berkas lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn import_staff<S, R, J, A>(
    State(state): State<StaffImportState<S, R, J, A>>,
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
