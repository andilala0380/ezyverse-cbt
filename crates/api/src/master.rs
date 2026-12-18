//! Data master (PRD 6.3, 9: `master:*`). F1-01.1: `/api/v1/admin/academic-years` (MST-07, Q-110).
//! Rute dideklarasikan `.perm(master:view)` untuk baca dan `.perm(master:manage)` untuk ubah
//! (BE §9.9); use case tetap memutuskan lewat `Authorizer`. F1-01.2: kelas di [`classes`].
//! F1-01.3: mata pelajaran dan jenis ujian di [`coded`]. F1-01.4: sesi dan ruang ujian di [`slots`].
//! F1-02.1: siswa di [`students`].

use std::sync::Arc;

use application::master::{CreateYearInput, ManageAcademicYears, UpdateYearInput};
use application::ports::authz::Authorizer;
use application::ports::master::{AcademicYear, AcademicYearStore};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{MASTER_MANAGE, MASTER_VIEW};
use domain::master::{AcademicYearId, MasterEntity, format_date};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, delete, get, patch, post};

pub mod classes;
pub mod coded;
pub mod slots;
pub mod students;

/// Dependensi rute data master.
pub struct MasterState<S, A> {
    years: Arc<ManageAcademicYears<S, A>>,
    authenticator: Authenticator,
}

impl<S, A> Clone for MasterState<S, A> {
    fn clone(&self) -> Self {
        Self {
            years: Arc::clone(&self.years),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, A> MasterState<S, A>
where
    S: AcademicYearStore,
    A: Authorizer,
{
    pub fn new(years: ManageAcademicYears<S, A>, authenticator: Authenticator) -> Self {
        Self {
            years: Arc::new(years),
            authenticator,
        }
    }
}

impl<S, A> FromRef<MasterState<S, A>> for Authenticator {
    fn from_ref(state: &MasterState<S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/academic-years`.
pub fn routes<S, A>(state: MasterState<S, A>) -> RouteTable
where
    S: AcademicYearStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/academic-years")
                .perm(MASTER_VIEW)
                .handler(list_years::<S, A>),
        )
        .register(
            post("/api/v1/admin/academic-years")
                .perm(MASTER_MANAGE)
                .handler(create_year::<S, A>),
        )
        .register(
            patch("/api/v1/admin/academic-years/{id}")
                .perm(MASTER_MANAGE)
                .handler(update_year::<S, A>),
        )
        .register(
            delete("/api/v1/admin/academic-years/{id}")
                .perm(MASTER_MANAGE)
                .handler(delete_year::<S, A>),
        )
        .with_state(state)
}

/// ID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
/// ID entitas master dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn entity_id<E: MasterEntity>(text: &str) -> E::Id {
    E::id_from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Field body `PATCH` yang boleh dikosongkan: tidak dikirim = `None` (lewat `#[serde(default)]`),
/// `null` = `Some(None)`.
fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

fn year_id(text: &str) -> AcademicYearId {
    AcademicYearId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Satu tahun ajaran.
#[derive(Debug, Serialize, ToSchema)]
pub struct AcademicYearResponse {
    pub id: String,
    /// `YYYY/YYYY`, misalnya `2026/2027`.
    pub name: String,
    #[schema(format = Date, example = "2026-07-13")]
    pub start_date: String,
    #[schema(format = Date, example = "2027-06-30")]
    pub end_date: String,
    /// Tepat satu tahun ajaran aktif per tenant (PRD MST-07).
    pub is_active: bool,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl From<AcademicYear> for AcademicYearResponse {
    fn from(year: AcademicYear) -> Self {
        Self {
            id: year.id.to_string(),
            name: year.name,
            start_date: format_date(year.start_date),
            end_date: format_date(year.end_date),
            is_active: year.is_active,
            created_at: timestamp(year.created_at),
            updated_at: timestamp(year.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AcademicYearsResponse {
    /// Belum dihapus, nama menurun (terbaru dulu).
    pub items: Vec<AcademicYearResponse>,
}

/// Body `POST /admin/academic-years`. Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct CreateAcademicYearRequest {
    /// `YYYY/YYYY`, tahun kedua = tahun pertama + 1.
    pub name: String,
    #[schema(format = Date, example = "2026-07-13")]
    pub start_date: String,
    /// Setelah `start_date`.
    #[schema(format = Date, example = "2027-06-30")]
    pub end_date: String,
}

/// Body `PATCH /admin/academic-years/{id}`. Field yang tidak dikirim tidak diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdateAcademicYearRequest {
    pub name: Option<String>,
    #[schema(format = Date)]
    pub start_date: Option<String>,
    #[schema(format = Date)]
    pub end_date: Option<String>,
    /// Hanya `true`: mengaktifkan tahun ini dan menonaktifkan yang lain. `false` ditolak.
    pub is_active: Option<bool>,
}

/// Tahun ajaran tenant.
#[utoipa::path(
    get,
    path = "/api/v1/admin/academic-years",
    tag = "master",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Tahun ajaran.", body = AcademicYearsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_years<S, A>(
    State(state): State<MasterState<S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<AcademicYearsResponse>, ApiError>
where
    S: AcademicYearStore,
    A: Authorizer,
{
    let years = state.years.list(&principal.actor(client.ip)).await?;
    Ok(Json(AcademicYearsResponse {
        items: years.into_iter().map(Into::into).collect(),
    }))
}

/// Membuat tahun ajaran; yang pertama di tenant otomatis aktif (Q-110).
#[utoipa::path(
    post,
    path = "/api/v1/admin/academic-years",
    tag = "master",
    security(("bearer" = [])),
    request_body = CreateAcademicYearRequest,
    responses(
        (status = 201, description = "Tahun ajaran dibuat.", body = AcademicYearResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `validation_failed` (`required`, `invalid` untuk `name`, `start_date`, `end_date`; `taken` untuk `name`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_year<S, A>(
    State(state): State<MasterState<S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateAcademicYearRequest>,
) -> Result<(StatusCode, Json<AcademicYearResponse>), ApiError>
where
    S: AcademicYearStore,
    A: Authorizer,
{
    let input = CreateYearInput {
        name: body.name,
        start_date: body.start_date,
        end_date: body.end_date,
    };
    let year = state
        .years
        .create(&principal.actor(client.ip), input)
        .await?;
    Ok((StatusCode::CREATED, Json(year.into())))
}

/// Mengubah tahun ajaran; `is_active: true` mengaktifkannya dan menonaktifkan yang lain (Q-110).
#[utoipa::path(
    patch,
    path = "/api/v1/admin/academic-years/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID tahun ajaran.")),
    request_body = UpdateAcademicYearRequest,
    responses(
        (status = 200, description = "Tahun ajaran setelah diubah.", body = AcademicYearResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`academic_year`), `validation_failed` (`required`, `invalid` untuk `name`, `start_date`, `end_date`; `taken` untuk `name`; `invalid` untuk `is_active: false`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_year<S, A>(
    State(state): State<MasterState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateAcademicYearRequest>,
) -> Result<Json<AcademicYearResponse>, ApiError>
where
    S: AcademicYearStore,
    A: Authorizer,
{
    let input = UpdateYearInput {
        name: body.name,
        start_date: body.start_date,
        end_date: body.end_date,
        is_active: body.is_active,
    };
    let year = state
        .years
        .update(&principal.actor(client.ip), year_id(&id), input)
        .await?;
    Ok(Json(year.into()))
}

/// Menghapus tahun ajaran (soft delete, BE §10.5). Tahun aktif ditolak (Q-110).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/academic-years/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID tahun ajaran.")),
    responses(
        (status = 204, description = "Tahun ajaran dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`academic_year`), `validation_failed` (`invalid` untuk `is_active`: tahun aktif).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_year<S, A>(
    State(state): State<MasterState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: AcademicYearStore,
    A: Authorizer,
{
    state
        .years
        .delete(&principal.actor(client.ip), year_id(&id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
