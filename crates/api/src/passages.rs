//! F1-05.3: `/api/v1/admin/passages` (PRD QB-05, 9; Q-127 opsi a). Wacana milik satu paket soal;
//! rute dideklarasikan dengan izin `questions:*` (BE §9.9) dan use case memutuskan lewat
//! `Authorizer` pada paket induk (ABAC-02). Respons menerbitkan URL media bertanda tangan 60 menit
//! (BE §14).

use std::collections::BTreeMap;
use std::sync::Arc;

use application::media_url::MediaUrls;
use application::ports::authz::Authorizer;
use application::ports::passages::PassageStore;
use application::ports::question_packages::QuestionPackageStore;
use application::question_bank::passages::{
    CreatePassageInput, ListPassagesInput, ManagePassages, PassageView, UpdatePassageInput,
};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{
    QUESTIONS_CREATE, QUESTIONS_DELETE, QUESTIONS_UPDATE, QUESTIONS_VIEW,
};
use domain::question_bank::PassageId;
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{parse_limit, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, delete, get, post, put};

/// Dependensi rute wacana.
pub struct PassageState<P, S, A> {
    passages: Arc<ManagePassages<P, S, A>>,
    urls: MediaUrls,
    authenticator: Authenticator,
}

impl<P, S, A> Clone for PassageState<P, S, A> {
    fn clone(&self) -> Self {
        Self {
            passages: Arc::clone(&self.passages),
            urls: self.urls.clone(),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<P, S, A> PassageState<P, S, A>
where
    P: QuestionPackageStore,
    S: PassageStore,
    A: Authorizer,
{
    pub fn new(
        passages: ManagePassages<P, S, A>,
        urls: MediaUrls,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            passages: Arc::new(passages),
            urls,
            authenticator,
        }
    }
}

impl<P, S, A> FromRef<PassageState<P, S, A>> for Authenticator {
    fn from_ref(state: &PassageState<P, S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/passages`.
pub fn routes<P, S, A>(state: PassageState<P, S, A>) -> RouteTable
where
    P: QuestionPackageStore + 'static,
    S: PassageStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/passages")
                .perm(QUESTIONS_VIEW)
                .handler(list_passages::<P, S, A>),
        )
        .register(
            post("/api/v1/admin/passages")
                .perm(QUESTIONS_CREATE)
                .handler(create_passage::<P, S, A>),
        )
        .register(
            get("/api/v1/admin/passages/{id}")
                .perm(QUESTIONS_VIEW)
                .handler(get_passage::<P, S, A>),
        )
        .register(
            put("/api/v1/admin/passages/{id}")
                .perm(QUESTIONS_UPDATE)
                .handler(update_passage::<P, S, A>),
        )
        .register(
            delete("/api/v1/admin/passages/{id}")
                .perm(QUESTIONS_DELETE)
                .handler(delete_passage::<P, S, A>),
        )
        .with_state(state)
}

/// ID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn passage_id(text: &str) -> PassageId {
    PassageId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Jumlah media unik yang dirujuk wacana per jenis.
#[derive(Debug, Serialize, ToSchema)]
pub struct MediaStatsResponse {
    pub image: u32,
    pub audio: u32,
    pub video: u32,
}

/// Satu wacana.
#[derive(Debug, Serialize, ToSchema)]
pub struct PassageResponse {
    pub id: String,
    pub package_id: String,
    pub title: String,
    /// Markdown; media dirujuk sebagai `media:{media_id}`, lebar gambar `![alt|lebar](media:{id})`.
    pub content: String,
    /// URL bertanda tangan (berlaku 60 menit) per `media_id` yang dirujuk dan masih ada (BE §14).
    pub media: BTreeMap<String, String>,
    pub media_stats: MediaStatsResponse,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl PassageResponse {
    fn new(view: PassageView, urls: &MediaUrls, tenant: TenantId, now: OffsetDateTime) -> Self {
        let stats = view.media_stats();
        let media = view
            .media
            .iter()
            .map(|(id, _)| (id.to_string(), urls.for_staff(tenant, *id, now).url))
            .collect();
        let passage = view.passage;
        Self {
            id: passage.id.to_string(),
            package_id: passage.package_id.to_string(),
            title: passage.title,
            content: passage.content,
            media,
            media_stats: MediaStatsResponse {
                image: stats.image,
                audio: stats.audio,
                video: stats.video,
            },
            created_at: timestamp(passage.created_at),
            updated_at: timestamp(passage.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PassagesResponse {
    /// Wacana paket, urut waktu dibuat.
    pub items: Vec<PassageResponse>,
    /// `null` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
}

/// Saringan `GET /admin/passages`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct PassageListQuery {
    /// Wajib: paket yang wacananya didaftar.
    pub package_id: Option<String>,
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
}

/// Body `POST /admin/passages`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct CreatePassageRequest {
    /// Wajib: paket pemilik wacana; tidak dapat dipindah.
    #[serde(default)]
    pub package_id: Option<String>,
    /// Wajib, 1–200 karakter setelah dipangkas.
    #[serde(default)]
    pub title: String,
    /// Wajib, Markdown, 1–50.000 karakter setelah dipangkas.
    #[serde(default)]
    pub content: String,
}

/// Body `PUT /admin/passages/{id}`: mengganti judul dan konten.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct UpdatePassageRequest {
    /// Wajib, 1–200 karakter setelah dipangkas.
    #[serde(default)]
    pub title: String,
    /// Wajib, Markdown, 1–50.000 karakter setelah dipangkas.
    #[serde(default)]
    pub content: String,
}

/// Wacana satu paket yang terlihat, satu halaman.
#[utoipa::path(
    get,
    path = "/api/v1/admin/passages",
    tag = "question_bank",
    security(("bearer" = [])),
    params(PassageListQuery),
    responses(
        (status = 200, description = "Wacana paket, urut waktu dibuat.", body = PassagesResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:view`, `not_found` (`question_package`) untuk paket yang tidak terlihat, `validation_failed` (`required`/`invalid` untuk `package_id`, `invalid` untuk `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_passages<P, S, A>(
    State(state): State<PassageState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<PassageListQuery>,
) -> Result<Json<PassagesResponse>, ApiError>
where
    P: QuestionPackageStore,
    S: PassageStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let input = ListPassagesInput {
        package_id: query.package_id,
        cursor: query.cursor,
        limit: parse_limit(query.limit.as_deref())?,
    };
    let page = state.passages.list(&who, input).await?;
    let now = OffsetDateTime::now_utc();
    Ok(Json(PassagesResponse {
        items: page
            .items
            .into_iter()
            .map(|view| PassageResponse::new(view, &state.urls, who.tenant, now))
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

/// Membuat wacana di paket.
#[utoipa::path(
    post,
    path = "/api/v1/admin/passages",
    tag = "question_bank",
    security(("bearer" = [])),
    request_body = CreatePassageRequest,
    responses(
        (status = 201, description = "Wacana dibuat.", body = PassageResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:create` atau bila bukan pemilik paket (ABAC-02), `not_found` (`question_package`) untuk paket yang tidak terlihat, `validation_failed` (`required`/`invalid` untuk `package_id`, `title`, `content`; `content` tidak sah bila merujuk media yang tidak ada), `package_locked` bila paket sudah dikerjakan peserta (QB-12, Q-135).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_passage<P, S, A>(
    State(state): State<PassageState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreatePassageRequest>,
) -> Result<(StatusCode, Json<PassageResponse>), ApiError>
where
    P: QuestionPackageStore,
    S: PassageStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let input = CreatePassageInput {
        package_id: body.package_id,
        title: body.title,
        content: body.content,
    };
    let view = state.passages.create(&who, input).await?;
    let response = PassageResponse::new(view, &state.urls, who.tenant, OffsetDateTime::now_utc());
    Ok((StatusCode::CREATED, Json(response)))
}

/// Satu wacana di paket yang terlihat.
#[utoipa::path(
    get,
    path = "/api/v1/admin/passages/{id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID wacana.")),
    responses(
        (status = 200, description = "Wacana.", body = PassageResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:view`, `not_found` (`passage`) bila wacana tidak ada atau paketnya tidak terlihat.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_passage<P, S, A>(
    State(state): State<PassageState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<PassageResponse>, ApiError>
where
    P: QuestionPackageStore,
    S: PassageStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let view = state.passages.get(&who, passage_id(&id)).await?;
    Ok(Json(PassageResponse::new(
        view,
        &state.urls,
        who.tenant,
        OffsetDateTime::now_utc(),
    )))
}

/// Mengganti judul dan konten wacana.
#[utoipa::path(
    put,
    path = "/api/v1/admin/passages/{id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID wacana.")),
    request_body = UpdatePassageRequest,
    responses(
        (status = 200, description = "Wacana diganti.", body = PassageResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:update` atau bila bukan pemilik paket (ABAC-02), `not_found` (`passage`), `validation_failed` (`required`/`invalid` untuk `title`, `content`), `package_locked` bila paket sudah dikerjakan peserta (QB-12, Q-135).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_passage<P, S, A>(
    State(state): State<PassageState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdatePassageRequest>,
) -> Result<Json<PassageResponse>, ApiError>
where
    P: QuestionPackageStore,
    S: PassageStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let input = UpdatePassageInput {
        title: body.title,
        content: body.content,
    };
    let view = state.passages.update(&who, passage_id(&id), input).await?;
    Ok(Json(PassageResponse::new(
        view,
        &state.urls,
        who.tenant,
        OffsetDateTime::now_utc(),
    )))
}

/// Menghapus wacana (soft delete); wacana yang masih dipakai soal ditolak.
#[utoipa::path(
    delete,
    path = "/api/v1/admin/passages/{id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID wacana.")),
    responses(
        (status = 204, description = "Wacana dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:delete` atau bila bukan pemilik paket (ABAC-02), `not_found` (`passage`), `validation_failed` (`in_use` untuk `id` bila masih dipakai soal), `package_locked` bila paket sudah dikerjakan peserta (QB-12, Q-135).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_passage<P, S, A>(
    State(state): State<PassageState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    P: QuestionPackageStore,
    S: PassageStore,
    A: Authorizer,
{
    state
        .passages
        .delete(&principal.actor(client.ip), passage_id(&id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
