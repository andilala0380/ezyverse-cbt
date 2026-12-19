//! F1-02.3: `POST /api/v1/admin/students/photos` (PRD MST-03, 9; BE §12, §14; Q-121). Rute
//! dideklarasikan `.perm(master:manage)`; use case memutuskan lewat `Authorizer` sebelum header
//! `Idempotency-Key` dan body diperiksa. ZIP diperiksa tanpa didekompresi, disimpan ke object
//! storage, lalu dikerjakan job `import_photos_zip` di worker; jawabannya `202` dengan id job.

use std::sync::Arc;

use application::media::{FILE_FIELD, file_rejected};
use application::photo_import::StartPhotoImport;
use application::ports::archive::ArchiveReader;
use application::ports::authz::Authorizer;
use application::ports::job_runs::TenantJobs;
use application::ports::storage::ObjectStorage;
use axum::Json;
use axum::extract::{FromRef, FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::MASTER_MANAGE;
use domain::photo_import::MAX_ZIP_BYTES;
use utoipa::ToSchema;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::routing::{RouteTable, post};
use crate::student_import::{JobAccepted, idempotency_key};
use crate::upload::{
    FieldSource, MULTIPART_OVERHEAD_BYTES, declared_too_large, multipart_rejected,
};

/// Batas body request: ZIP terbesar ditambah kerangka multipart. Berkas sendiri dihitung dan
/// dihentikan oleh use case di [`MAX_ZIP_BYTES`].
pub const BODY_LIMIT_BYTES: u64 = MAX_ZIP_BYTES + MULTIPART_OVERHEAD_BYTES;

/// Dependensi rute upload ZIP foto.
pub struct PhotoImportState<S, Z, J, A> {
    start: Arc<StartPhotoImport<S, Z, J, A>>,
    authenticator: Authenticator,
}

impl<S, Z, J, A> Clone for PhotoImportState<S, Z, J, A> {
    fn clone(&self) -> Self {
        Self {
            start: Arc::clone(&self.start),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, Z, J, A> PhotoImportState<S, Z, J, A>
where
    S: ObjectStorage,
    Z: ArchiveReader,
    J: TenantJobs,
    A: Authorizer,
{
    pub fn new(start: StartPhotoImport<S, Z, J, A>, authenticator: Authenticator) -> Self {
        Self {
            start: Arc::new(start),
            authenticator,
        }
    }
}

impl<S, Z, J, A> FromRef<PhotoImportState<S, Z, J, A>> for Authenticator {
    fn from_ref(state: &PhotoImportState<S, Z, J, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/students/photos`.
pub fn routes<S, Z, J, A>(state: PhotoImportState<S, Z, J, A>) -> RouteTable
where
    S: ObjectStorage + 'static,
    Z: ArchiveReader + 'static,
    J: TenantJobs + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/students/photos")
                .perm(MASTER_MANAGE)
                .handler(import_photos::<S, Z, J, A>)
                .body_limit(usize::try_from(BODY_LIMIT_BYTES).unwrap_or(usize::MAX)),
        )
        .with_state(state)
}

/// Body `multipart/form-data`.
#[derive(ToSchema)]
pub struct PhotoImportForm {
    /// Satu berkas `.zip`, maks. 100 MB dan 5.000 entri, rasio dekompresi (ukuran asli ÷ ukuran
    /// terkompresi) per entri dan total maks. 100. Tiap foto jpg, png, atau webp, maks.
    /// `PHOTO_MAX_BYTES` (bawaan 2 MB), dinamai username atau NISN siswa (mis. `budi.jpg`);
    /// folder di dalam ZIP diabaikan.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/students/photos",
    tag = "master",
    security(("bearer" = [])),
    params(
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan berkas yang sama dalam 24 jam mengembalikan job yang sama."),
    ),
    request_body(content = PhotoImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 202, description = "ZIP diterima; foto dipasang job latar `import_photos_zip`. Status dan laporan per entri (`{row: nomor entri, field: nama berkas, code}` dengan `not_found`, `duplicate_in_file`, `type_not_allowed`, `too_large`) lewat `GET /api/v1/jobs/{id}`.", body = JobAccepted),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage` pada tenant, `tenant_suspended`, `validation_failed` (`required`, `invalid` untuk `Idempotency-Key`; untuk `file`: `required`, `type_not_allowed` bila bukan ZIP yang terbaca, `too_large` bila melewati 100 MB atau 5.000 entri, `compression_ratio` bila rasio dekompresi melewati batas), `idempotency_conflict` bila kunci sudah dipakai dengan berkas lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn import_photos<S, Z, J, A>(
    State(state): State<PhotoImportState<S, Z, J, A>>,
    principal: Principal,
    Client(client): Client,
    request: Request,
) -> Result<(StatusCode, Json<JobAccepted>), ApiError>
where
    S: ObjectStorage,
    Z: ArchiveReader,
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
