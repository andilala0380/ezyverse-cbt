//! F1-05.1: `/api/v1/admin/question-packages` (PRD QB-01, QB-02, QB-15, ABAC-02, 9; Q-125 opsi
//! a). F1-05.2: `/api/v1/admin/question-packages/{id}/questions` (PRD QB-03, QB-07, QB-12; Q-126
//! opsi a). Rute dideklarasikan dengan izin `questions:*` (BE §9.9); use case tetap memutuskan
//! lewat `Authorizer` (ABAC-02) dan menyaring paket yang terlihat. DTO soal di sini hanya untuk staf
//! dan memuat kunci jawaban; DTO siswa terpisah (BE §6.3, SEC-001).

use std::collections::BTreeMap;
use std::sync::Arc;

use application::media_url::MediaUrls;
use application::ports::authz::Authorizer;
use application::ports::question_packages::{
    QuestionPackage, QuestionPackageStore, ShareRecipient,
};
use application::ports::questions::{Question, QuestionStore, QuestionSummary};
use application::question_bank::packages::{
    CreatePackageInput, ListPackagesInput, ListRecipientsInput, ManagePackages, ShareInput,
    UpdatePackageInput,
};
use application::question_bank::questions::{
    ListQuestionsInput, ManageQuestions, OptionInput, PairInput, QuestionInput, StatementInput,
};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{
    QUESTIONS_CREATE, QUESTIONS_DELETE, QUESTIONS_UPDATE, QUESTIONS_VIEW,
};
use domain::question_bank::{QuestionId, QuestionPackageId, QuestionType, media_refs};
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use shared::pagination::Page;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{parse_limit, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, delete, get, patch, post, put};

/// Dependensi rute paket soal.
pub struct PackageState<S, A> {
    packages: Arc<ManagePackages<S, A>>,
    authenticator: Authenticator,
}

impl<S, A> Clone for PackageState<S, A> {
    fn clone(&self) -> Self {
        Self {
            packages: Arc::clone(&self.packages),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, A> PackageState<S, A>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    pub fn new(packages: ManagePackages<S, A>, authenticator: Authenticator) -> Self {
        Self {
            packages: Arc::new(packages),
            authenticator,
        }
    }
}

impl<S, A> FromRef<PackageState<S, A>> for Authenticator {
    fn from_ref(state: &PackageState<S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/question-packages`.
pub fn routes<S, A>(state: PackageState<S, A>) -> RouteTable
where
    S: QuestionPackageStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/question-packages")
                .perm(QUESTIONS_VIEW)
                .handler(list_packages::<S, A>),
        )
        .register(
            post("/api/v1/admin/question-packages")
                .perm(QUESTIONS_CREATE)
                .handler(create_package::<S, A>),
        )
        .register(
            get("/api/v1/admin/question-packages/{id}")
                .perm(QUESTIONS_VIEW)
                .handler(get_package::<S, A>),
        )
        .register(
            patch("/api/v1/admin/question-packages/{id}")
                .perm(QUESTIONS_UPDATE)
                .handler(update_package::<S, A>),
        )
        .register(
            delete("/api/v1/admin/question-packages/{id}")
                .perm(QUESTIONS_DELETE)
                .handler(delete_package::<S, A>),
        )
        .register(
            put("/api/v1/admin/question-packages/{id}/shares")
                .perm(QUESTIONS_UPDATE)
                .handler(set_package_shares::<S, A>),
        )
        .register(
            get("/api/v1/admin/question-packages/{id}/share-recipients")
                .perm(QUESTIONS_UPDATE)
                .handler(list_share_recipients::<S, A>),
        )
        .register(
            post("/api/v1/admin/question-packages/{id}/copy")
                .perm(QUESTIONS_CREATE)
                .handler(copy_package::<S, A>),
        )
        .with_state(state)
}

/// ID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn package_id(text: &str) -> QuestionPackageId {
    QuestionPackageId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Satu penerima berbagi.
#[derive(Debug, Serialize, ToSchema)]
pub struct PackageShareResponse {
    pub user_id: String,
    /// `view` (lihat) atau `copy` (lihat dan salin). Keduanya tidak memberi hak mengubah.
    #[schema(example = "copy")]
    pub mode: String,
}

/// Satu paket soal.
#[derive(Debug, Serialize, ToSchema)]
pub struct PackageResponse {
    pub id: String,
    /// `MAPEL-TINGKAT-JENIS-NNN`, dibentuk saat paket dibuat dan tidak pernah berubah.
    #[schema(example = "BING-X-PSAT-001")]
    pub code: String,
    #[schema(example = "PSAT Bahasa Inggris Kelas X")]
    pub name: String,
    pub subject_id: String,
    #[schema(example = 10)]
    pub grade_level: u8,
    pub exam_type_id: String,
    /// Pembuat dan pemilik paket.
    pub owner_id: String,
    pub owner_username: String,
    /// Nama guru pemilik; `null` bila akunnya belum punya nama.
    pub owner_name: Option<String>,
    /// Urut `user_id`.
    pub shares: Vec<PackageShareResponse>,
    /// `true` bila paket sudah dikerjakan peserta (ada peserta yang pernah mulai ujian dengan paket
    /// ini, termasuk ujian yang sudah dihapus): soal dan wacananya tidak dapat diubah lagi dan
    /// mutasinya ditolak `package_locked`. Permanen; salin paket untuk menyunting.
    pub locked: bool,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl From<QuestionPackage> for PackageResponse {
    fn from(package: QuestionPackage) -> Self {
        Self {
            id: package.id.to_string(),
            code: package.code,
            name: package.name,
            subject_id: package.subject_id.to_string(),
            grade_level: package.grade_level,
            exam_type_id: package.exam_type_id.to_string(),
            owner_id: package.owner_id.to_string(),
            owner_username: package.owner_username,
            owner_name: package.owner_name,
            shares: package
                .shares
                .into_iter()
                .map(|share| PackageShareResponse {
                    user_id: share.user_id.to_string(),
                    mode: share.mode.as_str().to_owned(),
                })
                .collect(),
            locked: package.locked,
            created_at: timestamp(package.created_at),
            updated_at: timestamp(package.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PackagesResponse {
    /// Paket yang terlihat, urut `code`.
    pub items: Vec<PackageResponse>,
    /// `null` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
}

impl From<Page<QuestionPackage>> for PackagesResponse {
    fn from(page: Page<QuestionPackage>) -> Self {
        Self {
            items: page.items.into_iter().map(Into::into).collect(),
            next_cursor: page.next_cursor,
        }
    }
}

/// Saringan `GET /admin/question-packages`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct PackageListQuery {
    /// Mencari di kode dan nama (tanpa membedakan huruf besar/kecil), maks. 200 karakter.
    pub q: Option<String>,
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
}

/// Body `POST`. Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct CreatePackageRequest {
    /// Wajib, 1–200 karakter setelah dipangkas; tidak harus unik.
    #[schema(example = "PSAT Bahasa Inggris Kelas X")]
    pub name: String,
    /// Wajib; mata pelajaran yang belum dihapus.
    pub subject_id: String,
    /// Wajib; harus termasuk tingkat tenant.
    #[schema(example = 10)]
    pub grade_level: Option<i64>,
    /// Wajib; jenis ujian yang belum dihapus.
    pub exam_type_id: String,
}

/// Body `PATCH`. Hanya nama yang dapat diubah; field yang tidak dikirim tidak diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdatePackageRequest {
    pub name: Option<String>,
}

/// Satu penerima di body `PUT .../shares`.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct PackageShareRequest {
    /// Guru aktif tenant yang sama, bukan pemilik; satu entri per orang.
    pub user_id: String,
    /// `view` atau `copy`.
    #[schema(example = "view")]
    pub mode: String,
}

/// Body `PUT .../shares`: daftar penerima pengganti seluruh daftar lama.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SetPackageSharesRequest {
    /// Kosong atau tidak dikirim = tidak dibagikan ke siapa pun.
    #[serde(default)]
    pub shares: Vec<PackageShareRequest>,
}

/// Satu guru yang dapat dipilih sebagai penerima berbagi.
#[derive(Debug, Serialize, ToSchema)]
pub struct ShareRecipientResponse {
    pub user_id: String,
    /// `null` bila akunnya belum punya nama.
    pub name: Option<String>,
    pub username: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareRecipientsResponse {
    /// Urut nama lalu username; akun tanpa nama di akhir.
    pub items: Vec<ShareRecipientResponse>,
    /// `null` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
}

impl From<Page<ShareRecipient>> for ShareRecipientsResponse {
    fn from(page: Page<ShareRecipient>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(|recipient| ShareRecipientResponse {
                    user_id: recipient.user_id.to_string(),
                    name: recipient.name,
                    username: recipient.username,
                })
                .collect(),
            next_cursor: page.next_cursor,
        }
    }
}

/// Paginasi `GET .../share-recipients`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct ShareRecipientsQuery {
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
}

/// Paket soal yang terlihat, satu halaman.
#[utoipa::path(
    get,
    path = "/api/v1/admin/question-packages",
    tag = "question_bank",
    security(("bearer" = [])),
    params(PackageListQuery),
    responses(
        (status = 200, description = "Paket milik pelaku dan yang dibagikan kepadanya; semua paket bagi Koordinator Kurikulum, Operator, dan Admin Sekolah.", body = PackagesResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:view`, `validation_failed` (`invalid` untuk `q`, `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_packages<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<PackageListQuery>,
) -> Result<Json<PackagesResponse>, ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    let input = ListPackagesInput {
        limit: parse_limit(query.limit.as_deref())?,
        q: query.q,
        cursor: query.cursor,
    };
    let page = state
        .packages
        .list(&principal.actor(client.ip), input)
        .await?;
    Ok(Json(page.into()))
}

/// Membuat paket soal milik pelaku dengan kode `MAPEL-TINGKAT-JENIS-NNN`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/question-packages",
    tag = "question_bank",
    security(("bearer" = [])),
    request_body = CreatePackageRequest,
    responses(
        (status = 201, description = "Paket dibuat.", body = PackageResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:create` pada tenant, `validation_failed` (`required`, `invalid` untuk `name`, `subject_id`, `grade_level`, `exam_type_id`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_package<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreatePackageRequest>,
) -> Result<(StatusCode, Json<PackageResponse>), ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    let input = CreatePackageInput {
        name: body.name,
        subject_id: body.subject_id,
        grade_level: body.grade_level,
        exam_type_id: body.exam_type_id,
    };
    let package = state
        .packages
        .create(&principal.actor(client.ip), input)
        .await?;
    Ok((StatusCode::CREATED, Json(package.into())))
}

/// Satu paket soal yang terlihat.
#[utoipa::path(
    get,
    path = "/api/v1/admin/question-packages/{id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal.")),
    responses(
        (status = 200, description = "Paket soal.", body = PackageResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:view`, `not_found` (`question_package`) juga untuk paket yang tidak terlihat.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_package<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<PackageResponse>, ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    let package = state
        .packages
        .get(&principal.actor(client.ip), package_id(&id))
        .await?;
    Ok(Json(package.into()))
}

/// Mengganti nama paket. Mapel, tingkat, dan jenis tidak dapat diubah.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/question-packages/{id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal.")),
    request_body = UpdatePackageRequest,
    responses(
        (status = 200, description = "Paket diubah.", body = PackageResponse),
        (status = "default", description = "Galat (BE §7.1): `not_found` (`question_package`) untuk paket yang tidak terlihat, `forbidden` tanpa `questions:update` atau bila bukan pemilik (ABAC-02), `validation_failed` (`required`, `invalid` untuk `name`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_package<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdatePackageRequest>,
) -> Result<Json<PackageResponse>, ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    let package = state
        .packages
        .update(
            &principal.actor(client.ip),
            package_id(&id),
            UpdatePackageInput { name: body.name },
        )
        .await?;
    Ok(Json(package.into()))
}

/// Menghapus paket (soft delete, BE §10.5).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/question-packages/{id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal.")),
    responses(
        (status = 204, description = "Paket dihapus."),
        (status = "default", description = "Galat (BE §7.1): `not_found` (`question_package`) untuk paket yang tidak terlihat, `forbidden` tanpa `questions:delete` atau bila bukan pemilik (ABAC-02), `validation_failed` (`in_use` untuk `id` bila masih dipakai ujian).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_package<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    state
        .packages
        .delete(&principal.actor(client.ip), package_id(&id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Mengganti seluruh daftar berbagi paket (QB-15).
#[utoipa::path(
    put,
    path = "/api/v1/admin/question-packages/{id}/shares",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal.")),
    request_body = SetPackageSharesRequest,
    responses(
        (status = 200, description = "Daftar berbagi diganti.", body = PackageResponse),
        (status = "default", description = "Galat (BE §7.1): `not_found` (`question_package`) untuk paket yang tidak terlihat, `forbidden` tanpa `questions:update` atau bila bukan pemilik (ABAC-02), `validation_failed` (`required`, `invalid` untuk `shares[i].user_id`; `invalid` untuk `shares[i].mode`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn set_package_shares<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<SetPackageSharesRequest>,
) -> Result<Json<PackageResponse>, ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    let shares = body
        .shares
        .into_iter()
        .map(|share| ShareInput {
            user_id: share.user_id,
            mode: share.mode,
        })
        .collect();
    let package = state
        .packages
        .set_shares(&principal.actor(client.ip), package_id(&id), shares)
        .await?;
    Ok(Json(package.into()))
}

/// Guru yang dapat menerima berbagi paket ini, satu halaman (ADR-0020).
#[utoipa::path(
    get,
    path = "/api/v1/admin/question-packages/{id}/share-recipients",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal."), ShareRecipientsQuery),
    responses(
        (status = 200, description = "Akun aktif berperan guru di tenant yang sama, selain pemilik paket.", body = ShareRecipientsResponse),
        (status = "default", description = "Galat (BE §7.1): `not_found` (`question_package`) untuk paket yang tidak terlihat, `forbidden` tanpa `questions:update` atau bila bukan pemilik (ABAC-02), `validation_failed` (`invalid` untuk `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_share_recipients<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    QueryParams(query): QueryParams<ShareRecipientsQuery>,
) -> Result<Json<ShareRecipientsResponse>, ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    let input = ListRecipientsInput {
        limit: parse_limit(query.limit.as_deref())?,
        cursor: query.cursor,
    };
    let page = state
        .packages
        .recipients(&principal.actor(client.ip), package_id(&id), input)
        .await?;
    Ok(Json(page.into()))
}

/// Menyalin paket menjadi milik pelaku dengan kode baru.
#[utoipa::path(
    post,
    path = "/api/v1/admin/question-packages/{id}/copy",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal sumber.")),
    responses(
        (status = 201, description = "Salinan dibuat.", body = PackageResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:create` pada tenant atau bila paket tidak dibagikan dengan mode `copy`, `not_found` (`question_package`) untuk paket yang tidak terlihat.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn copy_package<S, A>(
    State(state): State<PackageState<S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<(StatusCode, Json<PackageResponse>), ApiError>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    let package = state
        .packages
        .copy(&principal.actor(client.ip), package_id(&id))
        .await?;
    Ok((StatusCode::CREATED, Json(package.into())))
}

/// Dependensi rute soal.
pub struct QuestionState<P, Q, A> {
    questions: Arc<ManageQuestions<P, Q, A>>,
    urls: MediaUrls,
    authenticator: Authenticator,
}

impl<P, Q, A> Clone for QuestionState<P, Q, A> {
    fn clone(&self) -> Self {
        Self {
            questions: Arc::clone(&self.questions),
            urls: self.urls.clone(),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<P, Q, A> QuestionState<P, Q, A>
where
    P: QuestionPackageStore,
    Q: QuestionStore,
    A: Authorizer,
{
    pub fn new(
        questions: ManageQuestions<P, Q, A>,
        urls: MediaUrls,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            questions: Arc::new(questions),
            urls,
            authenticator,
        }
    }
}

impl<P, Q, A> FromRef<QuestionState<P, Q, A>> for Authenticator {
    fn from_ref(state: &QuestionState<P, Q, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/question-packages/{id}/questions`.
pub fn question_routes<P, Q, A>(state: QuestionState<P, Q, A>) -> RouteTable
where
    P: QuestionPackageStore + 'static,
    Q: QuestionStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/question-packages/{id}/questions")
                .perm(QUESTIONS_VIEW)
                .handler(list_questions::<P, Q, A>),
        )
        .register(
            post("/api/v1/admin/question-packages/{id}/questions")
                .perm(QUESTIONS_CREATE)
                .handler(create_question::<P, Q, A>),
        )
        .register(
            get("/api/v1/admin/question-packages/{id}/questions/{question_id}")
                .perm(QUESTIONS_VIEW)
                .handler(get_question::<P, Q, A>),
        )
        .register(
            put("/api/v1/admin/question-packages/{id}/questions/{question_id}")
                .perm(QUESTIONS_UPDATE)
                .handler(update_question::<P, Q, A>),
        )
        .register(
            delete("/api/v1/admin/question-packages/{id}/questions/{question_id}")
                .perm(QUESTIONS_DELETE)
                .handler(delete_question::<P, Q, A>),
        )
        .with_state(state)
}

/// ID soal dari path; yang bukan UUID tidak pernah ada.
fn question_id(text: &str) -> QuestionId {
    QuestionId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Opsi PG, PG Kompleks, atau Benar/Salah beserta kuncinya.
#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionOptionResponse {
    pub id: String,
    pub content: String,
    pub is_correct: bool,
}

/// Pernyataan Benar/Salah Majemuk beserta kuncinya.
#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionStatementResponse {
    pub id: String,
    pub content: String,
    pub is_true: bool,
}

/// Pasangan Menjodohkan beserta kuncinya.
#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionPairResponse {
    pub id: String,
    pub left_content: String,
    pub right_content: String,
}

/// Satu soal (DTO staf, memuat kunci).
#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionResponse {
    pub id: String,
    pub package_id: String,
    /// Wacana paket yang sama (`/admin/passages`), `null` bila tanpa wacana.
    pub passage_id: Option<String>,
    /// Posisi di antara soal paket yang belum dihapus, mulai 1; tetap saat soal disunting.
    #[schema(example = 1)]
    pub number: u32,
    /// `multiple_choice`, `complex_multiple_choice`, `true_false`, `multiple_true_false`,
    /// `matching`, atau `essay`.
    #[serde(rename = "type")]
    #[schema(example = "multiple_choice")]
    pub kind: String,
    /// Markdown; media dirujuk sebagai `media:{media_id}`.
    pub content: String,
    /// Pembahasan atau rubrik (Markdown).
    pub explanation: Option<String>,
    /// Bobot skor, dua desimal.
    #[schema(example = 1.0)]
    pub weight: f64,
    /// Urut tampil; kosong kecuali PG, PG Kompleks, dan Benar/Salah.
    pub options: Vec<QuestionOptionResponse>,
    /// Kosong kecuali Benar/Salah Majemuk.
    pub statements: Vec<QuestionStatementResponse>,
    /// Kosong kecuali Menjodohkan.
    pub pairs: Vec<QuestionPairResponse>,
    /// `true` untuk PG, PG Kompleks, atau Benar/Salah tanpa satu pun opsi benar (badge *Tanpa
    /// Kunci*; hanya data lama atau hasil migrasi).
    pub missing_key: bool,
    /// URL bertanda tangan (berlaku 60 menit) per `media_id` yang dirujuk isi soal (BE §14).
    pub media: BTreeMap<String, String>,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl QuestionResponse {
    fn new(question: Question, urls: &MediaUrls, tenant: TenantId, now: OffsetDateTime) -> Self {
        let missing_key = question.missing_key();
        let body = question.body;
        let texts = std::iter::once(body.content.as_str())
            .chain(body.explanation.as_deref())
            .chain(body.options.iter().map(|o| o.content.as_str()))
            .chain(body.statements.iter().map(|s| s.content.as_str()))
            .chain(
                body.pairs
                    .iter()
                    .flat_map(|p| [p.left_content.as_str(), p.right_content.as_str()]),
            );
        let media = texts
            .flat_map(media_refs)
            .map(|id| (id.to_string(), urls.for_staff(tenant, id, now).url))
            .collect();
        Self {
            id: question.id.to_string(),
            package_id: question.package_id.to_string(),
            passage_id: body.passage_id.map(|id| id.to_string()),
            number: question.number,
            kind: question.kind.as_str().to_owned(),
            weight: body.weight.as_decimal(),
            options: body
                .options
                .into_iter()
                .map(|o| QuestionOptionResponse {
                    id: o.id.to_string(),
                    content: o.content,
                    is_correct: o.is_correct,
                })
                .collect(),
            statements: body
                .statements
                .into_iter()
                .map(|s| QuestionStatementResponse {
                    id: s.id.to_string(),
                    content: s.content,
                    is_true: s.is_true,
                })
                .collect(),
            pairs: body
                .pairs
                .into_iter()
                .map(|p| QuestionPairResponse {
                    id: p.id.to_string(),
                    left_content: p.left_content,
                    right_content: p.right_content,
                })
                .collect(),
            missing_key,
            content: body.content,
            explanation: body.explanation,
            media,
            created_at: timestamp(question.created_at),
            updated_at: timestamp(question.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionsResponse {
    /// Soal paket, urut nomor.
    pub items: Vec<QuestionResponse>,
    /// `null` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
    /// Jumlah seluruh soal paket yang belum dihapus, tanpa saringan dan halaman.
    pub summary: QuestionSummaryResponse,
}

/// Jumlah soal paket untuk banner (QB-11).
#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionSummaryResponse {
    pub total: u32,
    /// Soal *Tanpa Kunci* (lihat `missing_key` soal).
    pub missing_key: u32,
    pub by_type: QuestionTypeCountsResponse,
}

/// Jumlah soal per tipe, termasuk yang nol.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct QuestionTypeCountsResponse {
    pub multiple_choice: u32,
    pub complex_multiple_choice: u32,
    pub true_false: u32,
    pub multiple_true_false: u32,
    pub matching: u32,
    pub essay: u32,
}

impl From<QuestionSummary> for QuestionSummaryResponse {
    fn from(summary: QuestionSummary) -> Self {
        let mut by_type = QuestionTypeCountsResponse::default();
        for (kind, count) in summary.by_type {
            let slot = match kind {
                QuestionType::MultipleChoice => &mut by_type.multiple_choice,
                QuestionType::ComplexMultipleChoice => &mut by_type.complex_multiple_choice,
                QuestionType::TrueFalse => &mut by_type.true_false,
                QuestionType::MultipleTrueFalse => &mut by_type.multiple_true_false,
                QuestionType::Matching => &mut by_type.matching,
                QuestionType::Essay => &mut by_type.essay,
            };
            *slot = count;
        }
        Self {
            total: summary.total,
            missing_key: summary.missing_key,
            by_type,
        }
    }
}

/// Saringan `GET .../questions`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct QuestionListQuery {
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
    /// Hanya soal tipe ini: `multiple_choice`, `complex_multiple_choice`, `true_false`,
    /// `multiple_true_false`, `matching`, atau `essay`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// `true`: hanya soal *Tanpa Kunci*; `false`: hanya yang berkunci.
    pub missing_key: Option<String>,
}

/// Satu opsi di body. Saat menyunting, kirim `id` opsi lama agar ID-nya tetap.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct QuestionOptionRequest {
    pub id: Option<String>,
    /// Wajib, 1–5.000 karakter setelah dipangkas.
    pub content: String,
    /// Bawaan `false`.
    pub is_correct: bool,
}

/// Satu pernyataan di body.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct QuestionStatementRequest {
    pub id: Option<String>,
    /// Wajib, 1–5.000 karakter setelah dipangkas.
    pub content: String,
    /// Wajib.
    pub is_true: Option<bool>,
}

/// Satu pasangan di body.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct QuestionPairRequest {
    pub id: Option<String>,
    /// Wajib, 1–5.000 karakter setelah dipangkas.
    pub left_content: String,
    /// Wajib, 1–5.000 karakter setelah dipangkas.
    pub right_content: String,
}

/// Body `POST` dan `PUT`. `PUT` mengganti seluruh isi soal; turunan yang tidak dikirim dihapus.
/// Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct QuestionRequest {
    /// Wajib saat membuat; saat menyunting boleh tidak dikirim, tetapi bila dikirim harus sama.
    #[serde(default, rename = "type")]
    #[schema(example = "multiple_choice")]
    pub kind: Option<String>,
    /// Wacana paket yang sama yang belum dihapus; `null` atau tidak dikirim = tanpa wacana.
    #[serde(default)]
    pub passage_id: Option<String>,
    /// Wajib, Markdown, 1–50.000 karakter setelah dipangkas.
    #[serde(default)]
    pub content: String,
    /// Pembahasan atau rubrik, maks. 50.000 karakter.
    #[serde(default)]
    pub explanation: Option<String>,
    /// > 0, maks. 9999,99, dua desimal; bawaan 1.
    #[serde(default)]
    pub weight: Option<f64>,
    /// PG dan PG Kompleks: 2–10 opsi; Benar/Salah: tepat 2.
    #[serde(default)]
    pub options: Vec<QuestionOptionRequest>,
    /// Benar/Salah Majemuk: 1–20 pernyataan.
    #[serde(default)]
    pub statements: Vec<QuestionStatementRequest>,
    /// Menjodohkan: 2–20 pasangan.
    #[serde(default)]
    pub pairs: Vec<QuestionPairRequest>,
}

impl From<QuestionRequest> for QuestionInput {
    fn from(body: QuestionRequest) -> Self {
        Self {
            kind: body.kind,
            passage_id: body.passage_id,
            content: body.content,
            explanation: body.explanation,
            weight: body.weight,
            options: body
                .options
                .into_iter()
                .map(|o| OptionInput {
                    id: o.id,
                    content: o.content,
                    is_correct: o.is_correct,
                })
                .collect(),
            statements: body
                .statements
                .into_iter()
                .map(|s| StatementInput {
                    id: s.id,
                    content: s.content,
                    is_true: s.is_true,
                })
                .collect(),
            pairs: body
                .pairs
                .into_iter()
                .map(|p| PairInput {
                    id: p.id,
                    left_content: p.left_content,
                    right_content: p.right_content,
                })
                .collect(),
        }
    }
}

/// Soal satu paket yang terlihat, satu halaman.
#[utoipa::path(
    get,
    path = "/api/v1/admin/question-packages/{id}/questions",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal."), QuestionListQuery),
    responses(
        (status = 200, description = "Soal paket, urut nomor.", body = QuestionsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:view`, `not_found` (`question_package`) untuk paket yang tidak terlihat, `validation_failed` (`invalid` untuk `cursor`, `limit`, `type`, `missing_key`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_questions<P, Q, A>(
    State(state): State<QuestionState<P, Q, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    QueryParams(query): QueryParams<QuestionListQuery>,
) -> Result<Json<QuestionsResponse>, ApiError>
where
    P: QuestionPackageStore,
    Q: QuestionStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let input = ListQuestionsInput {
        cursor: query.cursor,
        limit: parse_limit(query.limit.as_deref())?,
        kind: query.kind,
        missing_key: query.missing_key,
    };
    let list = state.questions.list(&who, package_id(&id), input).await?;
    let now = OffsetDateTime::now_utc();
    Ok(Json(QuestionsResponse {
        items: list
            .page
            .items
            .into_iter()
            .map(|question| QuestionResponse::new(question, &state.urls, who.tenant, now))
            .collect(),
        next_cursor: list.page.next_cursor,
        summary: list.summary.into(),
    }))
}

/// Membuat soal di akhir paket.
#[utoipa::path(
    post,
    path = "/api/v1/admin/question-packages/{id}/questions",
    tag = "question_bank",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID paket soal.")),
    request_body = QuestionRequest,
    responses(
        (status = 201, description = "Soal dibuat.", body = QuestionResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:create` atau bila bukan pemilik paket (ABAC-02), `not_found` (`question_package`) untuk paket yang tidak terlihat, `validation_failed` (galat field, juga `passage_id` yang bukan wacana paket ini), `missing_answer_key` dan `duplicate_options` (`details.numbers` berisi nomor soal), `package_locked` bila paket sudah dikerjakan peserta (QB-12, Q-135).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_question<P, Q, A>(
    State(state): State<QuestionState<P, Q, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<QuestionRequest>,
) -> Result<(StatusCode, Json<QuestionResponse>), ApiError>
where
    P: QuestionPackageStore,
    Q: QuestionStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let question = state
        .questions
        .create(&who, package_id(&id), body.into())
        .await?;
    let response =
        QuestionResponse::new(question, &state.urls, who.tenant, OffsetDateTime::now_utc());
    Ok((StatusCode::CREATED, Json(response)))
}

/// Satu soal di paket yang terlihat.
#[utoipa::path(
    get,
    path = "/api/v1/admin/question-packages/{id}/questions/{question_id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID paket soal."),
        ("question_id" = String, Path, description = "ID soal."),
    ),
    responses(
        (status = 200, description = "Soal.", body = QuestionResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:view`, `not_found` (`question_package` untuk paket yang tidak terlihat, `question`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_question<P, Q, A>(
    State(state): State<QuestionState<P, Q, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, question)): Path<(String, String)>,
) -> Result<Json<QuestionResponse>, ApiError>
where
    P: QuestionPackageStore,
    Q: QuestionStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let question = state
        .questions
        .get(&who, package_id(&id), question_id(&question))
        .await?;
    Ok(Json(QuestionResponse::new(
        question,
        &state.urls,
        who.tenant,
        OffsetDateTime::now_utc(),
    )))
}

/// Mengganti isi soal; tipe, nomor, dan ID turunan yang dikirim kembali tetap.
#[utoipa::path(
    put,
    path = "/api/v1/admin/question-packages/{id}/questions/{question_id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID paket soal."),
        ("question_id" = String, Path, description = "ID soal."),
    ),
    request_body = QuestionRequest,
    responses(
        (status = 200, description = "Soal diganti.", body = QuestionResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:update` atau bila bukan pemilik paket (ABAC-02), `not_found` (`question_package`, `question`), `validation_failed` (galat field, juga `type` yang diubah, `id` turunan yang bukan milik soal, dan `passage_id` yang bukan wacana paket ini), `missing_answer_key` dan `duplicate_options` (`details.numbers`), `package_locked` bila paket sudah dikerjakan peserta (QB-12, Q-135).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_question<P, Q, A>(
    State(state): State<QuestionState<P, Q, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, question)): Path<(String, String)>,
    JsonBody(body): JsonBody<QuestionRequest>,
) -> Result<Json<QuestionResponse>, ApiError>
where
    P: QuestionPackageStore,
    Q: QuestionStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let question = state
        .questions
        .update(&who, package_id(&id), question_id(&question), body.into())
        .await?;
    Ok(Json(QuestionResponse::new(
        question,
        &state.urls,
        who.tenant,
        OffsetDateTime::now_utc(),
    )))
}

/// Menghapus soal (soft delete); urutan soal lain tetap.
#[utoipa::path(
    delete,
    path = "/api/v1/admin/question-packages/{id}/questions/{question_id}",
    tag = "question_bank",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID paket soal."),
        ("question_id" = String, Path, description = "ID soal."),
    ),
    responses(
        (status = 204, description = "Soal dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:delete` atau bila bukan pemilik paket (ABAC-02), `not_found` (`question_package`, `question`), `package_locked` bila paket sudah dikerjakan peserta (QB-12, Q-135).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_question<P, Q, A>(
    State(state): State<QuestionState<P, Q, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, question)): Path<(String, String)>,
) -> Result<StatusCode, ApiError>
where
    P: QuestionPackageStore,
    Q: QuestionStore,
    A: Authorizer,
{
    state
        .questions
        .delete(
            &principal.actor(client.ip),
            package_id(&id),
            question_id(&question),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
