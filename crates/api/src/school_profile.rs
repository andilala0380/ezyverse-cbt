//! F3-08.1: profil sekolah, logo, dan tanda tangan kepala sekolah di
//! `/api/v1/admin/settings/school-profile` (PRD SET-01; BE §14; Q-184 opsi a). Profil terbatas untuk
//! Guru dan Pengawas menyusul di F3-06.1.

use std::sync::Arc;

use application::media::{FILE_FIELD, MediaUpload, file_rejected};
use application::media_url::MediaUrls;
use application::ports::authz::{Authorizer, Principal as Actor};
use application::ports::school_profile::{SchoolProfile, SchoolProfileStore};
use application::ports::storage::ObjectStorage;
use application::school_profile::ManageSchoolProfile;
use axum::Json;
use axum::extract::{FromRef, FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{SETTINGS_UPDATE, SETTINGS_VIEW};
use domain::media::MediaAssetId;
use domain::school_profile::{MAX_PROFILE_IMAGE_BYTES, ProfileImage, ProfileText};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::media::MediaUploadForm;
use crate::routing::{RouteTable, delete, get, put};
use crate::upload::{
    FieldSource, MULTIPART_OVERHEAD_BYTES, declared_too_large, multipart_rejected,
};

/// Batas body unggahan gambar: gambar terbesar ditambah kerangka multipart.
pub const IMAGE_BODY_LIMIT_BYTES: u64 = MAX_PROFILE_IMAGE_BYTES + MULTIPART_OVERHEAD_BYTES;

/// Dependensi rute profil sekolah.
pub struct SchoolProfileState<P, S, A> {
    profile: Arc<ManageSchoolProfile<P, S, A>>,
    urls: MediaUrls,
    authenticator: Authenticator,
}

impl<P, S, A> Clone for SchoolProfileState<P, S, A> {
    fn clone(&self) -> Self {
        Self {
            profile: Arc::clone(&self.profile),
            urls: self.urls.clone(),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<P, S, A> SchoolProfileState<P, S, A> {
    pub fn new(
        profile: ManageSchoolProfile<P, S, A>,
        urls: MediaUrls,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            profile: Arc::new(profile),
            urls,
            authenticator,
        }
    }
}

impl<P, S, A> FromRef<SchoolProfileState<P, S, A>> for Authenticator {
    fn from_ref(state: &SchoolProfileState<P, S, A>) -> Self {
        state.authenticator.clone()
    }
}

pub fn routes<P, S, A>(state: SchoolProfileState<P, S, A>) -> RouteTable
where
    P: SchoolProfileStore + 'static,
    S: ObjectStorage + 'static,
    A: Authorizer + 'static,
{
    let image_limit = usize::try_from(IMAGE_BODY_LIMIT_BYTES).unwrap_or(usize::MAX);
    RouteTable::new()
        .register(
            get("/api/v1/admin/settings/school-profile")
                .perm(SETTINGS_VIEW)
                .handler(get_school_profile::<P, S, A>),
        )
        .register(
            put("/api/v1/admin/settings/school-profile")
                .perm(SETTINGS_UPDATE)
                .handler(update_school_profile::<P, S, A>),
        )
        .register(
            put("/api/v1/admin/settings/school-profile/logo")
                .perm(SETTINGS_UPDATE)
                .handler(put_school_logo::<P, S, A>)
                .body_limit(image_limit),
        )
        .register(
            delete("/api/v1/admin/settings/school-profile/logo")
                .perm(SETTINGS_UPDATE)
                .handler(delete_school_logo::<P, S, A>),
        )
        .register(
            put("/api/v1/admin/settings/school-profile/signature")
                .perm(SETTINGS_UPDATE)
                .handler(put_principal_signature::<P, S, A>)
                .body_limit(image_limit),
        )
        .register(
            delete("/api/v1/admin/settings/school-profile/signature")
                .perm(SETTINGS_UPDATE)
                .handler(delete_principal_signature::<P, S, A>),
        )
        .with_state(state)
}

/// Isian selain `name` berupa teks kosong bila belum diisi.
#[derive(Debug, Serialize, ToSchema)]
pub struct SchoolProfileResponse {
    /// Nama sekolah di kop: nama yang terdaftar di platform sampai sekolah menyimpan nama lain.
    pub name: String,
    pub address: String,
    pub city: String,
    pub phone: String,
    pub principal_name: String,
    pub principal_nip: String,
    /// URL bertanda tangan yang berlaku 60 menit; `null` bila belum ada logo.
    pub logo_url: Option<String>,
    /// Tanda tangan atau stempel kepala sekolah, seperti `logo_url`.
    pub signature_url: Option<String>,
}

impl<P, S, A> SchoolProfileState<P, S, A> {
    fn response(&self, who: &Actor, profile: SchoolProfile) -> Json<SchoolProfileResponse> {
        let now = OffsetDateTime::now_utc();
        let url =
            |id: Option<MediaAssetId>| id.map(|id| self.urls.for_staff(who.tenant, id, now).url);
        Json(SchoolProfileResponse {
            name: profile.text.name,
            address: profile.text.address,
            city: profile.text.city,
            phone: profile.text.phone,
            principal_name: profile.text.principal_name,
            principal_nip: profile.text.principal_nip,
            logo_url: url(profile.logo),
            signature_url: url(profile.signature),
        })
    }
}

/// Body `PUT /admin/settings/school-profile`: semua isian wajib dikirim; teks kosong mengosongkan
/// isian selain `name`. Spasi di kedua ujung dibuang.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSchoolProfileRequest {
    /// 1–200 karakter.
    pub name: String,
    /// Paling panjang 300 karakter.
    pub address: String,
    /// Paling panjang 100 karakter.
    pub city: String,
    /// Paling panjang 30 karakter.
    pub phone: String,
    /// Paling panjang 150 karakter.
    pub principal_name: String,
    /// NIP atau nomor lain, paling panjang 30 karakter.
    pub principal_nip: String,
}

/// Profil sekolah dan kepala sekolah.
#[utoipa::path(
    get,
    path = "/api/v1/admin/settings/school-profile",
    tag = "settings",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Profil sekolah.", body = SchoolProfileResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_school_profile<P, S, A>(
    State(state): State<SchoolProfileState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<SchoolProfileResponse>, ApiError>
where
    P: SchoolProfileStore,
    S: ObjectStorage,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let profile = state.profile.get(&who).await?;
    Ok(state.response(&who, profile))
}

/// Mengganti isian teks profil. Gambar tidak berubah. Perubahannya masuk audit dengan nilai lama dan
/// baru.
#[utoipa::path(
    put,
    path = "/api/v1/admin/settings/school-profile",
    tag = "settings",
    security(("bearer" = [])),
    request_body = UpdateSchoolProfileRequest,
    responses(
        (status = 200, description = "Profil sesudah diubah.", body = SchoolProfileResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:update`, `tenant_suspended`, `validation_failed` (`required` untuk `name`; `invalid` untuk isian yang terlalu panjang atau memuat karakter kontrol).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_school_profile<P, S, A>(
    State(state): State<SchoolProfileState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<UpdateSchoolProfileRequest>,
) -> Result<Json<SchoolProfileResponse>, ApiError>
where
    P: SchoolProfileStore,
    S: ObjectStorage,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let text = ProfileText {
        name: body.name,
        address: body.address,
        city: body.city,
        phone: body.phone,
        principal_name: body.principal_name,
        principal_nip: body.principal_nip,
    };
    let profile = state.profile.save_text(&who, text).await?;
    Ok(state.response(&who, profile))
}

async fn put_image<P, S, A>(
    state: &SchoolProfileState<P, S, A>,
    who: &Actor,
    image: ProfileImage,
    request: Request,
) -> Result<Json<SchoolProfileResponse>, ApiError>
where
    P: SchoolProfileStore,
    S: ObjectStorage,
    A: Authorizer,
{
    let permit = state.profile.permit_image(who, image).await?;
    if declared_too_large(&request, IMAGE_BODY_LIMIT_BYTES) {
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
            let profile = permit
                .store(MediaUpload {
                    original_name: field.file_name().map(str::to_owned),
                    body: FieldSource(field),
                })
                .await?;
            return Ok(state.response(who, profile));
        }
    }
}

/// Memasang atau mengganti logo sekolah: satu gambar png, jpg, atau webp, maks. 2 MB. Jenis diperiksa
/// dari isi berkas.
#[utoipa::path(
    put,
    path = "/api/v1/admin/settings/school-profile/logo",
    tag = "settings",
    security(("bearer" = [])),
    request_body(content = MediaUploadForm, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "Profil dengan logo baru.", body = SchoolProfileResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:update`, `tenant_suspended`, `validation_failed` (`required`, `too_large`, `type_not_allowed` untuk `file`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn put_school_logo<P, S, A>(
    State(state): State<SchoolProfileState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    request: Request,
) -> Result<Json<SchoolProfileResponse>, ApiError>
where
    P: SchoolProfileStore,
    S: ObjectStorage,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    put_image(&state, &who, ProfileImage::Logo, request).await
}

/// Memasang atau mengganti tanda tangan atau stempel kepala sekolah, dengan syarat berkas yang sama
/// dengan logo.
#[utoipa::path(
    put,
    path = "/api/v1/admin/settings/school-profile/signature",
    tag = "settings",
    security(("bearer" = [])),
    request_body(content = MediaUploadForm, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "Profil dengan tanda tangan baru.", body = SchoolProfileResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:update`, `tenant_suspended`, `validation_failed` (`required`, `too_large`, `type_not_allowed` untuk `file`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn put_principal_signature<P, S, A>(
    State(state): State<SchoolProfileState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    request: Request,
) -> Result<Json<SchoolProfileResponse>, ApiError>
where
    P: SchoolProfileStore,
    S: ObjectStorage,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    put_image(&state, &who, ProfileImage::Signature, request).await
}

/// Menghapus logo sekolah. Tanpa logo, tidak ada yang berubah.
#[utoipa::path(
    delete,
    path = "/api/v1/admin/settings/school-profile/logo",
    tag = "settings",
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Logo terhapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:update`, `tenant_suspended`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_school_logo<P, S, A>(
    State(state): State<SchoolProfileState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<StatusCode, ApiError>
where
    P: SchoolProfileStore,
    S: ObjectStorage,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    state.profile.remove_image(&who, ProfileImage::Logo).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Menghapus tanda tangan kepala sekolah. Tanpa tanda tangan, tidak ada yang berubah.
#[utoipa::path(
    delete,
    path = "/api/v1/admin/settings/school-profile/signature",
    tag = "settings",
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Tanda tangan terhapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:update`, `tenant_suspended`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_principal_signature<P, S, A>(
    State(state): State<SchoolProfileState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<StatusCode, ApiError>
where
    P: SchoolProfileStore,
    S: ObjectStorage,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    state
        .profile
        .remove_image(&who, ProfileImage::Signature)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
