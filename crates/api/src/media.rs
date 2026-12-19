//! F1-04.1: `POST /api/v1/admin/media` (PRD QB-06; BE §14; Q-116, Q-117). Rute dideklarasikan
//! `.perm(questions:create)`; use case memutuskan lewat `Authorizer` sebelum body dibaca. Berkas
//! dialirkan dari multipart ke object storage tanpa dimuat utuh ke memori.
//!
//! F1-04.2: `GET /api/v1/media/{media_id}?exp=…&sig=…` (BE §14; Q-123). Rute publik: aksesnya
//! dijaga tanda tangan HMAC dan tenant dari host, tanpa header `Authorization`, sehingga URL-nya
//! bisa dipakai langsung oleh `<img>`, `<audio>`, dan `<video>`.

use std::sync::Arc;

use application::media::{
    DownloadMedia, FILE_FIELD, MediaBody, MediaQuery, MediaUpload, UploadMedia, file_rejected,
};
use application::media_url::{MediaUrls, SignedMediaUrl};
use application::ports::authz::Authorizer;
use application::ports::storage::{MediaAsset, MediaAssetStore, ObjectStorage};
use axum::Json;
use axum::body::Body;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Extension, FromRef, FromRequest, Multipart, Path, Query, Request, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_SECURITY_POLICY,
    CONTENT_TYPE, RANGE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use domain::authz::catalog::perm::QUESTIONS_CREATE;
use domain::media::{MAX_MEDIA_BYTES, MediaAssetId};
use serde::{Deserialize, Serialize};
use shared::error::AppError;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::routing::{RouteTable, get, post};
use crate::stream::body_from;
use crate::tenancy::RequestContext;
use crate::upload::{
    FieldSource, MULTIPART_OVERHEAD_BYTES, declared_too_large, multipart_rejected,
};

/// Batas body request upload: berkas terbesar ditambah kerangka multipart. Berkas sendiri dihitung
/// dan dihentikan oleh use case di [`MAX_MEDIA_BYTES`].
pub const BODY_LIMIT_BYTES: u64 = MAX_MEDIA_BYTES + MULTIPART_OVERHEAD_BYTES;

/// Dependensi rute media.
pub struct MediaState<S, M, A> {
    upload: Arc<UploadMedia<S, M, A>>,
    download: Arc<DownloadMedia<S, M>>,
    urls: MediaUrls,
    authenticator: Authenticator,
}

impl<S, M, A> Clone for MediaState<S, M, A> {
    fn clone(&self) -> Self {
        Self {
            upload: Arc::clone(&self.upload),
            download: Arc::clone(&self.download),
            urls: self.urls.clone(),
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
    pub fn new(
        upload: UploadMedia<S, M, A>,
        download: DownloadMedia<S, M>,
        urls: MediaUrls,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            upload: Arc::new(upload),
            download: Arc::new(download),
            urls,
            authenticator,
        }
    }
}

impl<S, M, A> FromRef<MediaState<S, M, A>> for Authenticator {
    fn from_ref(state: &MediaState<S, M, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/media` dan `/api/v1/media/{media_id}`.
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
        .register(
            get("/api/v1/media/{media_id}")
                .public()
                .handler(download_media::<S, M, A>),
        )
        .with_state(state)
}

/// Media yang tersimpan, dengan URL unduhan untuk pengunggah.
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
    /// URL unduhan bertanda tangan, relatif terhadap host tenant (BE §14; Q-123).
    #[schema(example = "/api/v1/media/0193c6a0-0000-7000-8000-000000000000?exp=1800003600&sig=…")]
    pub url: String,
    /// Batas berlaku `url` (60 menit).
    #[schema(format = DateTime)]
    pub url_expires_at: String,
}

impl MediaResponse {
    fn new(asset: MediaAsset, signed: SignedMediaUrl) -> Self {
        Self {
            id: asset.id.to_string(),
            kind: asset.format.kind.as_str(),
            content_type: asset.format.content_type,
            size_bytes: asset.size_bytes,
            original_name: asset.original_name,
            created_at: timestamp(asset.created_at),
            url: signed.url,
            url_expires_at: timestamp(signed.expires_at),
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
            let original_name = field.file_name().map(str::to_owned);
            let asset = permit
                .store(MediaUpload {
                    original_name,
                    body: FieldSource(field),
                })
                .await?;
            let signed = state
                .urls
                .for_staff(who.tenant, asset.id, OffsetDateTime::now_utc());
            return Ok((StatusCode::CREATED, Json(MediaResponse::new(asset, signed))));
        }
    }
}

/// Query URL media bertanda tangan. Nilai yang hilang diperlakukan sebagai tanda tangan salah.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct MediaUrlQuery {
    /// Batas berlaku, detik Unix.
    pub exp: Option<String>,
    /// HMAC-SHA256 base64url tanpa padding.
    pub sig: Option<String>,
}

/// Isi media lewat URL bertanda tangan dari DTO (BE §14; Q-123).
#[utoipa::path(
    get,
    path = "/api/v1/media/{media_id}",
    tag = "media",
    params(("media_id" = String, Path, description = "ID media."), MediaUrlQuery),
    responses(
        (status = 200, description = "Berkas utuh. Header: `Content-Type`, `Content-Length`, `Accept-Ranges: bytes`, `Content-Security-Policy: sandbox`, `X-Content-Type-Options: nosniff`, `Cache-Control: private, max-age=<sisa masa berlaku>`. Header `Range` yang tidak bisa diurai atau berisi beberapa rentang diabaikan.", content_type = "application/octet-stream", body = Vec<u8>),
        (status = 206, description = "Satu rentang dari header `Range` (`bytes=a-b`, `bytes=a-`, `bytes=-n`), dengan `Content-Range`.", content_type = "application/octet-stream", body = Vec<u8>),
        (status = 416, description = "Rentang di luar ukuran berkas; `Content-Range: bytes */<ukuran>`, tanpa isi."),
        (status = "default", description = "Galat (BE §7.1): `not_found` (`media`) untuk tanda tangan atau `exp` yang hilang, salah, atau kedaluwarsa, URL tenant lain, host bukan tenant, dan media yang tidak ada atau sudah dihapus.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn download_media<S, M, A>(
    State(state): State<MediaState<S, M, A>>,
    Extension(ctx): Extension<RequestContext>,
    Path(media_id): Path<String>,
    query: Result<Query<MediaUrlQuery>, QueryRejection>,
    headers: HeaderMap,
) -> Result<Response, ApiError>
where
    S: ObjectStorage,
    M: MediaAssetStore,
    A: Authorizer,
{
    let not_found = || ApiError::from(AppError::not_found("media"));
    let RequestContext::Tenant(tenant) = ctx else {
        return Err(not_found());
    };
    let media = Uuid::parse_str(&media_id)
        .map(MediaAssetId::from_uuid)
        .map_err(|_| not_found())?;
    let Query(query) = query.map_err(|_| not_found())?;
    let now = OffsetDateTime::now_utc();
    let download = state
        .download
        .open(
            tenant.tenant_id,
            media,
            MediaQuery {
                exp: query.exp.as_deref().unwrap_or_default(),
                sig: query.sig.as_deref().unwrap_or_default(),
                range: headers.get(RANGE).and_then(|value| value.to_str().ok()),
            },
            now,
        )
        .await?;

    let max_age = (download.expires_at - now).whole_seconds().max(0);
    let size = download.size_bytes;
    let builder = Response::builder()
        .header(CONTENT_SECURITY_POLICY, "sandbox")
        .header(X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(CACHE_CONTROL, format!("private, max-age={max_age}"))
        .header(ACCEPT_RANGES, "bytes");
    let response = match download.body {
        MediaBody::Full(reader) => builder
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, download.format.content_type)
            .header(CONTENT_LENGTH, size)
            .body(body_from(reader)),
        MediaBody::Partial(range, reader) => builder
            .status(StatusCode::PARTIAL_CONTENT)
            .header(CONTENT_TYPE, download.format.content_type)
            .header(CONTENT_LENGTH, range.byte_count())
            .header(
                CONTENT_RANGE,
                format!("bytes {}-{}/{size}", range.start, range.end),
            )
            .body(body_from(reader)),
        MediaBody::Unsatisfiable => builder
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(CONTENT_RANGE, format!("bytes */{size}"))
            .body(Body::empty()),
    };
    response.map_err(|error| ApiError::from(AppError::internal(error)))
}
