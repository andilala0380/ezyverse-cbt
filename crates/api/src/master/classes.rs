//! F1-01.2: `/api/v1/admin/classes` (PRD MST-04, 9; Q-111). Rute dideklarasikan
//! `.perm(master:view)` untuk baca dan `.perm(master:manage)` untuk ubah (BE §9.9); use case tetap
//! memutuskan lewat `Authorizer`.

use std::sync::Arc;

use application::master::classes::{CreateClassInput, ManageClasses, UpdateClassInput};
use application::ports::authz::Authorizer;
use application::ports::master::{Class, ClassStore};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{MASTER_MANAGE, MASTER_VIEW};
use domain::master::ClassId;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, delete, get, patch, post};

/// Dependensi rute kelas.
pub struct ClassState<S, A> {
    classes: Arc<ManageClasses<S, A>>,
    authenticator: Authenticator,
}

impl<S, A> Clone for ClassState<S, A> {
    fn clone(&self) -> Self {
        Self {
            classes: Arc::clone(&self.classes),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, A> ClassState<S, A>
where
    S: ClassStore,
    A: Authorizer,
{
    pub fn new(classes: ManageClasses<S, A>, authenticator: Authenticator) -> Self {
        Self {
            classes: Arc::new(classes),
            authenticator,
        }
    }
}

impl<S, A> FromRef<ClassState<S, A>> for Authenticator {
    fn from_ref(state: &ClassState<S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/classes`.
pub fn routes<S, A>(state: ClassState<S, A>) -> RouteTable
where
    S: ClassStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/classes")
                .perm(MASTER_VIEW)
                .handler(list_classes::<S, A>),
        )
        .register(
            post("/api/v1/admin/classes")
                .perm(MASTER_MANAGE)
                .handler(create_class::<S, A>),
        )
        .register(
            patch("/api/v1/admin/classes/{id}")
                .perm(MASTER_MANAGE)
                .handler(update_class::<S, A>),
        )
        .register(
            delete("/api/v1/admin/classes/{id}")
                .perm(MASTER_MANAGE)
                .handler(delete_class::<S, A>),
        )
        .with_state(state)
}

/// ID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn class_id(text: &str) -> ClassId {
    ClassId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Satu kelas.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClassResponse {
    pub id: String,
    /// Sudah dinormalisasi: `A–Z`, `0–9`, dan `-`, misalnya `X-IPA-1`.
    pub class_code: String,
    /// `null` = tanpa jurusan.
    pub major: Option<String>,
    /// Termasuk tingkat tenant (PRD 4.6).
    #[schema(example = 10)]
    pub grade_level: u8,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl From<Class> for ClassResponse {
    fn from(class: Class) -> Self {
        Self {
            id: class.id.to_string(),
            class_code: class.class_code,
            major: class.major,
            grade_level: class.grade_level,
            created_at: timestamp(class.created_at),
            updated_at: timestamp(class.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClassesResponse {
    /// Belum dihapus, urut `grade_level` lalu `class_code`.
    pub items: Vec<ClassResponse>,
}

/// Body `POST /admin/classes`. Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct CreateClassRequest {
    /// Dinormalisasi sebelum disimpan: dipangkas, kapital, deret spasi atau garis bawah menjadi
    /// satu `-`. Hasilnya 1–32 karakter `A–Z`, `0–9`, `-`, unik per tenant.
    #[schema(example = "x ipa 1")]
    pub class_code: String,
    /// Opsional, paling banyak 64 karakter setelah dipangkas.
    pub major: Option<String>,
    /// Wajib; harus termasuk tingkat tenant (`tenant_settings.grade_levels` atau bawaan jenjang).
    #[schema(example = 10)]
    pub grade_level: Option<i64>,
}

/// Body `PATCH /admin/classes/{id}`. Field yang tidak dikirim tidak diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdateClassRequest {
    pub class_code: Option<String>,
    /// String kosong mengosongkan jurusan.
    pub major: Option<String>,
    pub grade_level: Option<i64>,
}

/// Kelas tenant.
#[utoipa::path(
    get,
    path = "/api/v1/admin/classes",
    tag = "master",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Kelas.", body = ClassesResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_classes<S, A>(
    State(state): State<ClassState<S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<ClassesResponse>, ApiError>
where
    S: ClassStore,
    A: Authorizer,
{
    let classes = state.classes.list(&principal.actor(client.ip)).await?;
    Ok(Json(ClassesResponse {
        items: classes.into_iter().map(Into::into).collect(),
    }))
}

/// Membuat kelas; kode dinormalisasi sebelum disimpan dan diperiksa keunikannya (Q-111).
#[utoipa::path(
    post,
    path = "/api/v1/admin/classes",
    tag = "master",
    security(("bearer" = [])),
    request_body = CreateClassRequest,
    responses(
        (status = 201, description = "Kelas dibuat.", body = ClassResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `validation_failed` (`required`, `invalid` untuk `class_code`, `grade_level`; `invalid` untuk `major`; `taken` untuk `class_code`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_class<S, A>(
    State(state): State<ClassState<S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateClassRequest>,
) -> Result<(StatusCode, Json<ClassResponse>), ApiError>
where
    S: ClassStore,
    A: Authorizer,
{
    let input = CreateClassInput {
        class_code: body.class_code,
        major: body.major,
        grade_level: body.grade_level,
    };
    let class = state
        .classes
        .create(&principal.actor(client.ip), input)
        .await?;
    Ok((StatusCode::CREATED, Json(class.into())))
}

/// Mengubah kode, jurusan, atau tingkat kelas.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/classes/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID kelas.")),
    request_body = UpdateClassRequest,
    responses(
        (status = 200, description = "Kelas setelah diubah.", body = ClassResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`class`), `validation_failed` (`required`, `invalid`, `taken` untuk `class_code`; `invalid` untuk `major`, `grade_level`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_class<S, A>(
    State(state): State<ClassState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateClassRequest>,
) -> Result<Json<ClassResponse>, ApiError>
where
    S: ClassStore,
    A: Authorizer,
{
    let input = UpdateClassInput {
        class_code: body.class_code,
        major: body.major,
        grade_level: body.grade_level,
    };
    let class = state
        .classes
        .update(&principal.actor(client.ip), class_id(&id), input)
        .await?;
    Ok(Json(class.into()))
}

/// Menghapus kelas (soft delete, BE §10.5).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/classes/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID kelas.")),
    responses(
        (status = 204, description = "Kelas dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`class`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_class<S, A>(
    State(state): State<ClassState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: ClassStore,
    A: Authorizer,
{
    state
        .classes
        .delete(&principal.actor(client.ip), class_id(&id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
