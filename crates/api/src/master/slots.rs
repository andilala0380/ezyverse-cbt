//! F1-01.4: `/api/v1/admin/session-slots` dan `/api/v1/admin/rooms` (PRD MST-06, 9; Q-113).
//! Rute dideklarasikan `.perm(master:view)` untuk baca dan `.perm(master:manage)` untuk ubah
//! (BE §9.9); use case tetap memutuskan lewat `Authorizer`. Kedua entitas memakai skema yang sama;
//! handler per entitas hanya meneruskan ke fungsi generik agar dokumen OpenAPI punya path tetap.

use std::sync::Arc;

use application::master::slots::{CreateSlotInput, ManageSlots, UpdateSlotInput};
use application::ports::authz::{Authorizer, Principal as Actor};
use application::ports::master::{SlotRecord, SlotStore};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{MASTER_MANAGE, MASTER_VIEW};
use domain::master::{MasterEntity, Room, SessionSlot, SlotCapacity};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{entity_id, nullable};
use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, delete, get, patch, post};

/// Dependensi rute sesi atau ruang ujian.
pub struct SlotState<E, S, A> {
    manage: Arc<ManageSlots<E, S, A>>,
    authenticator: Authenticator,
}

impl<E, S, A> Clone for SlotState<E, S, A> {
    fn clone(&self) -> Self {
        Self {
            manage: Arc::clone(&self.manage),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<E, S, A> SlotState<E, S, A>
where
    E: MasterEntity,
    S: SlotStore<E>,
    A: Authorizer,
{
    pub fn new(manage: ManageSlots<E, S, A>, authenticator: Authenticator) -> Self {
        Self {
            manage: Arc::new(manage),
            authenticator,
        }
    }
}

impl<E, S, A> FromRef<SlotState<E, S, A>> for Authenticator {
    fn from_ref(state: &SlotState<E, S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/session-slots`.
pub fn session_slot_routes<S, A>(state: SlotState<SessionSlot, S, A>) -> RouteTable
where
    S: SlotStore<SessionSlot> + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/session-slots")
                .perm(MASTER_VIEW)
                .handler(list_session_slots::<S, A>),
        )
        .register(
            post("/api/v1/admin/session-slots")
                .perm(MASTER_MANAGE)
                .handler(create_session_slot::<S, A>),
        )
        .register(
            patch("/api/v1/admin/session-slots/{id}")
                .perm(MASTER_MANAGE)
                .handler(update_session_slot::<S, A>),
        )
        .register(
            delete("/api/v1/admin/session-slots/{id}")
                .perm(MASTER_MANAGE)
                .handler(delete_session_slot::<S, A>),
        )
        .with_state(state)
}

/// Rute `/api/v1/admin/rooms`.
pub fn room_routes<S, A>(state: SlotState<Room, S, A>) -> RouteTable
where
    S: SlotStore<Room> + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/rooms")
                .perm(MASTER_VIEW)
                .handler(list_rooms::<S, A>),
        )
        .register(
            post("/api/v1/admin/rooms")
                .perm(MASTER_MANAGE)
                .handler(create_room::<S, A>),
        )
        .register(
            patch("/api/v1/admin/rooms/{id}")
                .perm(MASTER_MANAGE)
                .handler(update_room::<S, A>),
        )
        .register(
            delete("/api/v1/admin/rooms/{id}")
                .perm(MASTER_MANAGE)
                .handler(delete_room::<S, A>),
        )
        .with_state(state)
}

/// Satu sesi atau ruang ujian.
#[derive(Debug, Serialize, ToSchema)]
pub struct SlotItemResponse {
    pub id: String,
    pub name: String,
    /// 1–9999, atau `null` bila tidak ditentukan.
    pub capacity: Option<u16>,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl<E: MasterEntity> From<SlotRecord<E>> for SlotItemResponse {
    fn from(record: SlotRecord<E>) -> Self {
        Self {
            id: record.id.to_string(),
            name: record.name,
            capacity: record.capacity.map(SlotCapacity::get),
            created_at: timestamp(record.created_at),
            updated_at: timestamp(record.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SlotItemsResponse {
    /// Belum dihapus, urut alami menurut `name` ("Sesi 2" sebelum "Sesi 10").
    pub items: Vec<SlotItemResponse>,
}

/// Body `POST`. Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct CreateSlotItemRequest {
    /// Wajib, 1–64 karakter setelah dipangkas, unik per tenant tanpa membedakan huruf besar/kecil.
    #[schema(example = "Sesi 1")]
    pub name: String,
    /// Opsional, 1–9999; `null` atau tidak dikirim = tidak ditentukan.
    #[schema(example = 36)]
    pub capacity: Option<i64>,
}

/// Body `PATCH`. Field yang tidak dikirim tidak diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdateSlotItemRequest {
    pub name: Option<String>,
    /// `null` mengosongkan kapasitas.
    #[serde(deserialize_with = "nullable")]
    #[schema(value_type = Option<i64>)]
    pub capacity: Option<Option<i64>>,
}

async fn list<E, S, A>(
    state: &SlotState<E, S, A>,
    who: &Actor,
) -> Result<Json<SlotItemsResponse>, ApiError>
where
    E: MasterEntity,
    S: SlotStore<E>,
    A: Authorizer,
{
    let records = state.manage.list(who).await?;
    Ok(Json(SlotItemsResponse {
        items: records.into_iter().map(Into::into).collect(),
    }))
}

async fn create<E, S, A>(
    state: &SlotState<E, S, A>,
    who: &Actor,
    body: CreateSlotItemRequest,
) -> Result<(StatusCode, Json<SlotItemResponse>), ApiError>
where
    E: MasterEntity,
    S: SlotStore<E>,
    A: Authorizer,
{
    let input = CreateSlotInput {
        name: body.name,
        capacity: body.capacity,
    };
    let record = state.manage.create(who, input).await?;
    Ok((StatusCode::CREATED, Json(record.into())))
}

async fn update<E, S, A>(
    state: &SlotState<E, S, A>,
    who: &Actor,
    id_text: &str,
    body: UpdateSlotItemRequest,
) -> Result<Json<SlotItemResponse>, ApiError>
where
    E: MasterEntity,
    S: SlotStore<E>,
    A: Authorizer,
{
    let input = UpdateSlotInput {
        name: body.name,
        capacity: body.capacity,
    };
    let record = state
        .manage
        .update(who, entity_id::<E>(id_text), input)
        .await?;
    Ok(Json(record.into()))
}

async fn remove<E, S, A>(
    state: &SlotState<E, S, A>,
    who: &Actor,
    id_text: &str,
) -> Result<StatusCode, ApiError>
where
    E: MasterEntity,
    S: SlotStore<E>,
    A: Authorizer,
{
    state.manage.delete(who, entity_id::<E>(id_text)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Sesi ujian tenant.
#[utoipa::path(
    get,
    path = "/api/v1/admin/session-slots",
    tag = "master",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Sesi ujian.", body = SlotItemsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_session_slots<S, A>(
    State(state): State<SlotState<SessionSlot, S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<SlotItemsResponse>, ApiError>
where
    S: SlotStore<SessionSlot>,
    A: Authorizer,
{
    list(&state, &principal.actor(client.ip)).await
}

/// Membuat sesi ujian; nama unik per tenant tanpa membedakan huruf besar/kecil (Q-113).
#[utoipa::path(
    post,
    path = "/api/v1/admin/session-slots",
    tag = "master",
    security(("bearer" = [])),
    request_body = CreateSlotItemRequest,
    responses(
        (status = 201, description = "Sesi ujian dibuat.", body = SlotItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `validation_failed` (`required`, `invalid`, `taken` untuk `name`; `invalid` untuk `capacity`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_session_slot<S, A>(
    State(state): State<SlotState<SessionSlot, S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateSlotItemRequest>,
) -> Result<(StatusCode, Json<SlotItemResponse>), ApiError>
where
    S: SlotStore<SessionSlot>,
    A: Authorizer,
{
    create(&state, &principal.actor(client.ip), body).await
}

/// Mengubah nama atau kapasitas sesi ujian.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/session-slots/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID sesi ujian.")),
    request_body = UpdateSlotItemRequest,
    responses(
        (status = 200, description = "Sesi ujian setelah diubah.", body = SlotItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`session_slot`), `validation_failed` (`required`, `invalid`, `taken` untuk `name`; `invalid` untuk `capacity`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_session_slot<S, A>(
    State(state): State<SlotState<SessionSlot, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateSlotItemRequest>,
) -> Result<Json<SlotItemResponse>, ApiError>
where
    S: SlotStore<SessionSlot>,
    A: Authorizer,
{
    update(&state, &principal.actor(client.ip), &id, body).await
}

/// Menghapus sesi ujian (soft delete, BE §10.5).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/session-slots/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID sesi ujian.")),
    responses(
        (status = 204, description = "Sesi ujian dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`session_slot`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_session_slot<S, A>(
    State(state): State<SlotState<SessionSlot, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: SlotStore<SessionSlot>,
    A: Authorizer,
{
    remove(&state, &principal.actor(client.ip), &id).await
}

/// Ruang ujian tenant.
#[utoipa::path(
    get,
    path = "/api/v1/admin/rooms",
    tag = "master",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Ruang ujian.", body = SlotItemsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_rooms<S, A>(
    State(state): State<SlotState<Room, S, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<SlotItemsResponse>, ApiError>
where
    S: SlotStore<Room>,
    A: Authorizer,
{
    list(&state, &principal.actor(client.ip)).await
}

/// Membuat ruang ujian; nama unik per tenant tanpa membedakan huruf besar/kecil (Q-113).
#[utoipa::path(
    post,
    path = "/api/v1/admin/rooms",
    tag = "master",
    security(("bearer" = [])),
    request_body = CreateSlotItemRequest,
    responses(
        (status = 201, description = "Ruang ujian dibuat.", body = SlotItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `validation_failed` (`required`, `invalid`, `taken` untuk `name`; `invalid` untuk `capacity`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_room<S, A>(
    State(state): State<SlotState<Room, S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateSlotItemRequest>,
) -> Result<(StatusCode, Json<SlotItemResponse>), ApiError>
where
    S: SlotStore<Room>,
    A: Authorizer,
{
    create(&state, &principal.actor(client.ip), body).await
}

/// Mengubah nama atau kapasitas ruang ujian.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/rooms/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ruang ujian.")),
    request_body = UpdateSlotItemRequest,
    responses(
        (status = 200, description = "Ruang ujian setelah diubah.", body = SlotItemResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`room`), `validation_failed` (`required`, `invalid`, `taken` untuk `name`; `invalid` untuk `capacity`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_room<S, A>(
    State(state): State<SlotState<Room, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateSlotItemRequest>,
) -> Result<Json<SlotItemResponse>, ApiError>
where
    S: SlotStore<Room>,
    A: Authorizer,
{
    update(&state, &principal.actor(client.ip), &id, body).await
}

/// Menghapus ruang ujian (soft delete, BE §10.5).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/rooms/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ruang ujian.")),
    responses(
        (status = 204, description = "Ruang ujian dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`room`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_room<S, A>(
    State(state): State<SlotState<Room, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: SlotStore<Room>,
    A: Authorizer,
{
    remove(&state, &principal.actor(client.ip), &id).await
}
