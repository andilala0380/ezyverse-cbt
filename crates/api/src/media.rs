//! F1-04.1: `POST /api/v1/admin/media` (PRD QB-06; BE §14; Q-116, Q-117). Rute dideklarasikan
//! `.perm(questions:create)`; use case memutuskan lewat `Authorizer` sebelum body dibaca. Berkas
//! dialirkan dari multipart ke object storage tanpa dimuat utuh ke memori.

use std::sync::Arc;

use application::media::{FILE_FIELD, MediaUpload, UploadMedia, file_rejected};
use application::ports::authz::Authorizer;
use application::ports::storage::{
    ByteSource, MediaAsset, MediaAssetStore, ObjectStorage, StreamError,
};
use axum::Json;
use axum::extract::multipart::{Field, MultipartError};
use axum::extract::{FromRef, FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use domain::authz::catalog::perm::QUESTIONS_CREATE;
use domain::media::MAX_MEDIA_BYTES;
use serde::Serialize;
use shared::error::AppError;
use utoipa::ToSchema;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::routing::{RouteTable, post};

/// Ruang untuk batas dan header bagian multipart di atas isi berkas.
const MULTIPART_OVERHEAD_BYTES: u64 = 1024 * 1024;

/// Batas body request upload: berkas terbesar ditambah kerangka multipart. Berkas sendiri dihitung
/// dan dihentikan oleh use case di [`MAX_MEDIA_BYTES`].
pub const BODY_LIMIT_BYTES: u64 = MAX_MEDIA_BYTES + MULTIPART_OVERHEAD_BYTES;

/// Dependensi rute media.
pub struct MediaState<S, M, A> {
    upload: Arc<UploadMedia<S, M, A>>,
    authenticator: Authenticator,
}

impl<S, M, A> Clone for MediaState<S, M, A> {
    fn clone(&self) -> Self {
        Self {
            upload: Arc::clone(&self.upload),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, M, A> MediaState<S, M, A>
where
    S: ObjectStorage,
    M: MediaAssetStore,
    A: Authorizer,
{
    pub fn new(upload: UploadMedia<S, M, A>, authenticator: Authenticator) -> Self {
        Self {
            upload: Arc::new(upload),
            authenticator,
        }
    }
}

impl<S, M, A> FromRef<MediaState<S, M, A>> for Authenticator {
    fn from_ref(state: &MediaState<S, M, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/media`.
pub fn routes<S, M, A>(state: MediaState<S, M, A>) -> RouteTable
where
    S: ObjectStorage + 'static,
    M: MediaAssetStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/media")
                .perm(QUESTIONS_CREATE)
                .handler(upload_media::<S, M, A>)
                .body_limit(usize::try_from(BODY_LIMIT_BYTES).unwrap_or(usize::MAX)),
        )
        .with_state(state)
}

/// Media yang tersimpan. URL unduhannya diterbitkan di DTO yang memuat konten (BE §14).
#[derive(Debug, Serialize, ToSchema)]
pub struct MediaResponse {
    pub id: String,
    /// `image`, `audio`, atau `video`.
    pub kind: &'static str,
    /// Ditentukan dari isi berkas, bukan dari nama atau header klien.
    #[schema(example = "image/png")]
    pub content_type: &'static str,
    pub size_bytes: u64,
    /// Nama berkas asal (dipangkas, maks. 255 karakter), hanya untuk tampilan; `null` bila tidak ada.
    pub original_name: Option<String>,
    #[schema(format = DateTime)]
    pub created_at: String,
}

impl From<MediaAsset> for MediaResponse {
    fn from(asset: MediaAsset) -> Self {
        Self {
            id: asset.id.to_string(),
            kind: asset.format.kind.as_str(),
            content_type: asset.format.content_type,
            size_bytes: asset.size_bytes,
            original_name: asset.original_name,
            created_at: timestamp(asset.created_at),
        }
    }
}

/// Body `multipart/form-data`.
#[derive(ToSchema)]
pub struct MediaUploadForm {
    /// Satu berkas, maks. 100 MB: gambar png, jpg, gif, webp; audio mp3, wav, m4a, ogg, aac, flac;
    /// video mp4, webm, mov. Jenis diperiksa dari isi berkas.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

/// Isi field multipart `file` sebagai [`ByteSource`].
struct FieldSource<'a>(Field<'a>);

impl ByteSource for FieldSource<'_> {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        match self.0.chunk().await {
            Ok(chunk) => Ok(chunk.map(Vec::from)),
            Err(error) => Err(stream_error(error)),
        }
    }
}

fn stream_error(error: MultipartError) -> StreamError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        StreamError::TooLarge
    } else {
        StreamError::Broken(Box::new(error))
    }
}

fn multipart_rejected(error: MultipartError) -> ApiError {
    match stream_error(error) {
        StreamError::TooLarge => file_rejected("too_large").into(),
        StreamError::Broken(_) => AppError::validation(Vec::new()).into(),
    }
}

/// `Content-Length` yang sudah melewati batas body; request seperti itu ditolak tanpa dibaca.
fn declared_too_large(request: &Request) -> bool {
    request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|length| length > BODY_LIMIT_BYTES)
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/media",
    tag = "media",
    security(("bearer" = [])),
    request_body(content = MediaUploadForm, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "Media tersimpan.", body = MediaResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:create` pada tenant, `tenant_suspended`, `validation_failed` (`required`, `too_large`, `type_not_allowed` untuk `file`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn upload_media<S, M, A>(
    State(state): State<MediaState<S, M, A>>,
    principal: Principal,
    Client(client): Client,
    request: Request,
) -> Result<(StatusCode, Json<MediaResponse>), ApiError>
where
    S: ObjectStorage,
    M: MediaAssetStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let permit = state.upload.permit(&who).await?;
    if declared_too_large(&request) {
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
            let original_name = field.file_name().map(str::to_owned);
            let asset = permit
                .store(MediaUpload {
                    original_name,
                    body: FieldSource(field),
                })
                .await?;
            return Ok((StatusCode::CREATED, Json(asset.into())));
        }
    }
}
