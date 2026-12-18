//! F1-01.3: `/api/v1/admin/subjects` dan `/api/v1/admin/exam-types` (PRD MST-09, 9; Q-112).
//! Rute dideklarasikan `.perm(master:view)` untuk baca dan `.perm(master:manage)` untuk ubah
//! (BE §9.9); use case tetap memutuskan lewat `Authorizer`. Kedua entitas memakai skema yang sama;
//! handler per entitas hanya meneruskan ke fungsi generik agar dokumen OpenAPI punya path tetap.

use std::sync::Arc;

use application::master::coded::{CreateCodedInput, ManageCoded, UpdateCodedInput};
use application::ports::authz::{Authorizer, Principal as Actor};
use application::ports::master::{CodedRecord, CodedStore};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{MASTER_MANAGE, MASTER_VIEW};
use domain::master::{CodedEntity, ExamType, Subject};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, delete, get, patch, post};

/// Dependensi rute satu entitas berkode.
pub struct CodedState<E, S, A> {
    manage: Arc<ManageCoded<E, S, A>>,
    authenticator: Authenticator,
}

impl<E, S, A> Clone for CodedState<E, S, A> {
    fn clone(&self) -> Self {
        Self {
            manage: Arc::clone(&self.manage),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<E, S, A> CodedState<E, S, A>
where
    E: CodedEntity,
    S: CodedStore<E>,
    A: Authorizer,
{
    pub fn new(manage: ManageCoded<E, S, A>, authenticator: Authenticator) -> Self {
        Self {
            manage: Arc::new(manage),
            authenticator,
        }
    }
}

impl<E, S, A> FromRef<CodedState<E, S, A>> for Authenticator {
    fn from_ref(state: &CodedState<E, S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/subjects`.
pub fn subject_routes<S, A>(state: CodedState<Subject, S, A>) -> RouteTable
where
    S: CodedStore<Subject> + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/subjects")
                .perm(MASTER_VIEW)
                .handler(list_subjects::<S, A>),
        )
        .register(
            post("/api/v1/admin/subjects")
                .perm(MASTER_MANAGE)
                .handler(create_subject::<S, A>),
        )
        .register(
            patch("/api/v1/admin/subjects/{id}")
                .perm(MASTER_MANAGE)
                .handler(update_subject::<S, A>),
        )
        .register(
            delete("/api/v1/admin/subjects/{id}")
                .perm(MASTER_MANAGE)
                .handler(delete_subject::<S, A>),
        )
        .with_state(state)
}

/// Rute `/api/v1/admin/exam-types`.
pub fn exam_type_routes<S, A>(state: CodedState<ExamType, S, A>) -> RouteTable
where
    S: CodedStore<ExamType> + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/exam-types")
                .perm(MASTER_VIEW)
                .handler(list_exam_types::<S, A>),
        )
        .register(
            post("/api/v1/admin/exam-types")
                .perm(MASTER_MANAGE)
                .handler(create_exam_type::<S, A>),
        )
        .register(
            patch("/api/v1/admin/exam-types/{id}")
                .perm(MASTER_MANAGE)
                .handler(update_exam_type::<S, A>),
        )
        .register(
            delete("/api/v1/admin/exam-types/{id}")
                .perm(MASTER_MANAGE)
                .handler(delete_exam_type::<S, A>),
        )
        .with_state(state)
}

/// ID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn id<E: CodedEntity>(text: &str) -> E::Id {
    E::id_from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Satu mata pelajaran atau jenis ujian.
#[derive(Debug, Serialize, ToSchema)]
pub struct CodedItemResponse {
    pub id: String,
    /// Kapital, `A–Z` dan `0–9`, misalnya `BING` atau `PSAT`.
    pub code: String,
    pub name: String,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl<E: CodedEntity> From<CodedRecord<E>> for CodedItemResponse {
    fn from(record: CodedRecord<E>) -> Self {
        Self {
            id: record.id.to_string(),
            code: record.code,
            name: record.name,
            created_at: timestamp(record.created_at),
            updated_at: timestamp(record.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CodedItemsResponse {
    /// Belum dihapus, urut `code`.
    pub items: Vec<CodedItemResponse>,
}

/// Body `POST`. Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct CreateCodedItemRequest {
    /// Dipangkas lalu dikapitalkan; hanya `A–Z` dan `0–9`, 1–10 karakter, unik per tenant.
    #[schema(example = "bing")]
    pub code: String,
    /// Wajib, 1–100 karakter setelah dipangkas.
    #[schema(example = "Bahasa Inggris")]
    pub name: String,
}

/// Body `PATCH`. Field yang tidak dikirim tidak diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdateCodedItemRequest {
    /// Kode paket soal yang sudah terbentuk tidak ikut berubah.
    pub code: Option<String>,
    pub name: Option<String>,
}

async fn list<E, S, A>(
    state: &CodedState<E, S, A>,
    who: &Actor,
) -> Result<Json<CodedItemsResponse>, ApiError>
where
    E: CodedEntity,
    S: CodedStore<E>,
    A: Authorizer,
{
    let records = state.manage.list(who).await?;
    Ok(Json(CodedItemsResponse {
        items: records.into_iter().map(Into::into).collect(),
    }))
}

async fn create<E, S, A>(
    state: &CodedState<E, S, A>,
    who: &Actor,
    body: CreateCodedItemRequest,
) -> Result<(StatusCode, Json<CodedItemResponse>), ApiError>
where
    E: CodedEntity,
    S: CodedStore<E>,
    A: Authorizer,
{
    let input = CreateCodedInput {
        code: body.code,
        name: body.name,
    };
    let record = state.manage.create(who, input).await?;
    Ok((StatusCode::CREATED, Json(record.into())))
}

async fn update<E, S, A>(
    state: &CodedState<E, S, A>,
    who: &Actor,
    id_text: &str,
    body: UpdateCodedItemRequest,
) -> Result<Json<CodedItemResponse>, ApiError>
where
    E: CodedEntity,
    S: CodedStore<E>,
    A: Authorizer,
{
    let input = UpdateCodedInput {
        code: body.code,
        name: body.name,
    };
    let record = state.manage.update(who, id::<E>(id_text), input).await?;
    Ok(Json(record.into()))
}

async fn remove<E, S, A>(
    state: &CodedState<E, S, A>,
    who: &Actor,
    id_text: &str,
) -> Result<StatusCode, ApiError>
where
    E: CodedEntity,
    S: CodedStore<E>,
    A: Authorizer,
{
    state.manage.delete(who, id::<E>(id_text)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Mata pelajaran tenant.
#[utoipa::path(
    get,
    path = "/api/v1/admin/subjects",
    tag = "master",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Mata pelajaran.", body = CodedItemsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_subjects<S, A>(
    State(state): State<CodedState<Subject, S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<CodedItemsResponse>, ApiError>
where
    S: CodedStore<Subject>,
    A: Authorizer,
{
    list(&state, &principal.actor(client.ip)).await
}

/// Membuat mata pelajaran; kode dikapitalkan sebelum disimpan dan diperiksa keunikannya (Q-112).
#[utoipa::path(
    post,
    path = "/api/v1/admin/subjects",
    tag = "master",
    security(("bearer" = [])),
    request_body = CreateCodedItemRequest,
    responses(
        (status = 201, description = "Mata pelajaran dibuat.", body = CodedItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `validation_failed` (`required`, `invalid` untuk `code`, `name`; `taken` untuk `code`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_subject<S, A>(
    State(state): State<CodedState<Subject, S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateCodedItemRequest>,
) -> Result<(StatusCode, Json<CodedItemResponse>), ApiError>
where
    S: CodedStore<Subject>,
    A: Authorizer,
{
    create(&state, &principal.actor(client.ip), body).await
}

/// Mengubah kode atau nama mata pelajaran.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/subjects/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID mata pelajaran.")),
    request_body = UpdateCodedItemRequest,
    responses(
        (status = 200, description = "Mata pelajaran setelah diubah.", body = CodedItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`subject`), `validation_failed` (`required`, `invalid` untuk `code`, `name`; `taken` untuk `code`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_subject<S, A>(
    State(state): State<CodedState<Subject, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateCodedItemRequest>,
) -> Result<Json<CodedItemResponse>, ApiError>
where
    S: CodedStore<Subject>,
    A: Authorizer,
{
    update(&state, &principal.actor(client.ip), &id, body).await
}

/// Menghapus mata pelajaran (soft delete, BE §10.5).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/subjects/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID mata pelajaran.")),
    responses(
        (status = 204, description = "Mata pelajaran dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`subject`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_subject<S, A>(
    State(state): State<CodedState<Subject, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: CodedStore<Subject>,
    A: Authorizer,
{
    remove(&state, &principal.actor(client.ip), &id).await
}

/// Jenis ujian tenant.
#[utoipa::path(
    get,
    path = "/api/v1/admin/exam-types",
    tag = "master",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Jenis ujian.", body = CodedItemsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_exam_types<S, A>(
    State(state): State<CodedState<ExamType, S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<CodedItemsResponse>, ApiError>
where
    S: CodedStore<ExamType>,
    A: Authorizer,
{
    list(&state, &principal.actor(client.ip)).await
}

/// Membuat jenis ujian; kode dikapitalkan sebelum disimpan dan diperiksa keunikannya (Q-112).
#[utoipa::path(
    post,
    path = "/api/v1/admin/exam-types",
    tag = "master",
    security(("bearer" = [])),
    request_body = CreateCodedItemRequest,
    responses(
        (status = 201, description = "Jenis ujian dibuat.", body = CodedItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `validation_failed` (`required`, `invalid` untuk `code`, `name`; `taken` untuk `code`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_exam_type<S, A>(
    State(state): State<CodedState<ExamType, S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateCodedItemRequest>,
) -> Result<(StatusCode, Json<CodedItemResponse>), ApiError>
where
    S: CodedStore<ExamType>,
    A: Authorizer,
{
    create(&state, &principal.actor(client.ip), body).await
}

/// Mengubah kode atau nama jenis ujian.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/exam-types/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID jenis ujian.")),
    request_body = UpdateCodedItemRequest,
    responses(
        (status = 200, description = "Jenis ujian setelah diubah.", body = CodedItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`exam_type`), `validation_failed` (`required`, `invalid` untuk `code`, `name`; `taken` untuk `code`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_exam_type<S, A>(
    State(state): State<CodedState<ExamType, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateCodedItemRequest>,
) -> Result<Json<CodedItemResponse>, ApiError>
where
    S: CodedStore<ExamType>,
    A: Authorizer,
{
    update(&state, &principal.actor(client.ip), &id, body).await
}

/// Menghapus jenis ujian (soft delete, BE §10.5).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/exam-types/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID jenis ujian.")),
    responses(
        (status = 204, description = "Jenis ujian dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`exam_type`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_exam_type<S, A>(
    State(state): State<CodedState<ExamType, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: CodedStore<ExamType>,
    A: Authorizer,
{
    remove(&state, &principal.actor(client.ip), &id).await
}
