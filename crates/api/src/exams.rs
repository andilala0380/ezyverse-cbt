//! F1-08.1, F1-08.2: `/api/v1/admin/exams` (PRD EXM-01..03, 05..08, 9; Q-128, Q-129 opsi a). Jadwal
//! per sesi, kelas peserta, filter agama, dan potong keterlambatan ikut di isian ujian. Rute dideklarasikan dengan
//! izin `exams:*` (BE §9.9); use case memutuskan lewat `Authorizer` pada ujian (ABAC-02) dan
//! menyaring ujian menurut cakupan grant `exams:view`. Token dikembalikan kepada staf yang boleh
//! melihat ujian; endpoint siswa yang memakai `hide_token` dibuat F1-11.1.

use std::sync::Arc;

use application::exams::{ExamInput, ListExamsInput, ManageExams, WindowDraft};
use application::ports::authz::Authorizer;
use application::ports::exams::{Exam, ExamStore};
use application::ports::question_packages::QuestionPackageStore;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{EXAMS_CREATE, EXAMS_DELETE, EXAMS_UPDATE, EXAMS_VIEW};
use domain::exam::ExamId;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{parse_limit, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, delete, get, post, put};

/// Dependensi rute ujian.
pub struct ExamState<P, S, A> {
    exams: Arc<ManageExams<P, S, A>>,
    authenticator: Authenticator,
}

impl<P, S, A> Clone for ExamState<P, S, A> {
    fn clone(&self) -> Self {
        Self {
            exams: Arc::clone(&self.exams),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<P, S, A> ExamState<P, S, A>
where
    P: QuestionPackageStore,
    S: ExamStore,
    A: Authorizer,
{
    pub fn new(exams: ManageExams<P, S, A>, authenticator: Authenticator) -> Self {
        Self {
            exams: Arc::new(exams),
            authenticator,
        }
    }
}

impl<P, S, A> FromRef<ExamState<P, S, A>> for Authenticator {
    fn from_ref(state: &ExamState<P, S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/exams`.
pub fn routes<P, S, A>(state: ExamState<P, S, A>) -> RouteTable
where
    P: QuestionPackageStore + 'static,
    S: ExamStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/exams")
                .perm(EXAMS_VIEW)
                .handler(list_exams::<P, S, A>),
        )
        .register(
            post("/api/v1/admin/exams")
                .perm(EXAMS_CREATE)
                .handler(create_exam::<P, S, A>),
        )
        .register(
            get("/api/v1/admin/exams/{id}")
                .perm(EXAMS_VIEW)
                .handler(get_exam::<P, S, A>),
        )
        .register(
            put("/api/v1/admin/exams/{id}")
                .perm(EXAMS_UPDATE)
                .handler(update_exam::<P, S, A>),
        )
        .register(
            delete("/api/v1/admin/exams/{id}")
                .perm(EXAMS_DELETE)
                .handler(delete_exam::<P, S, A>),
        )
        .with_state(state)
}

/// ID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn exam_id(text: &str) -> ExamId {
    ExamId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Jendela waktu satu sesi ujian.
#[derive(Debug, Serialize, ToSchema)]
pub struct SessionWindowResponse {
    pub session_slot_id: String,
    pub session_slot_name: String,
    #[schema(format = DateTime)]
    pub starts_at: String,
    #[schema(format = DateTime)]
    pub ends_at: String,
}

/// Jendela waktu satu sesi ujian yang dikirim.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SessionWindowRequest {
    /// Wajib; sesi ujian yang belum dihapus, tidak boleh ganda dalam satu ujian.
    #[serde(default)]
    pub session_slot_id: Option<String>,
    /// Wajib, RFC 3339 dengan offset.
    #[serde(default)]
    #[schema(format = DateTime)]
    pub starts_at: Option<String>,
    /// Wajib, RFC 3339 dengan offset, sesudah `starts_at`.
    #[serde(default)]
    #[schema(format = DateTime)]
    pub ends_at: Option<String>,
}

fn window_drafts(windows: Vec<SessionWindowRequest>) -> Vec<WindowDraft> {
    windows
        .into_iter()
        .map(|w| WindowDraft {
            session_slot_id: w.session_slot_id,
            starts_at: w.starts_at,
            ends_at: w.ends_at,
        })
        .collect()
}

/// Satu ujian.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExamResponse {
    pub id: String,
    pub title: String,
    pub subject_id: String,
    pub exam_type_id: String,
    pub package_id: String,
    /// Menit.
    pub duration_minutes: i32,
    pub kkm: i16,
    pub shuffle_questions: bool,
    pub shuffle_options: bool,
    pub show_score: bool,
    /// `false` = token dikirim ke daftar ujian siswa (EXM-03).
    pub hide_token: bool,
    /// 6 digit angka.
    pub token: String,
    /// Jumlah soal ujian (soal paket yang belum dihapus).
    pub question_count: u32,
    /// Jadwal per sesi, urut alami nama sesi (Sesi 1, 2, … 10).
    pub session_windows: Vec<SessionWindowResponse>,
    /// Kelas peserta, urut alami kode kelas.
    pub class_ids: Vec<String>,
    /// Agama peserta berejaan daftar tenant; `null` = semua agama.
    pub religion_filter: Option<String>,
    /// Potong waktu keterlambatan sejak sesi dimulai.
    pub late_cut: bool,
    pub created_by: String,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl From<Exam> for ExamResponse {
    fn from(exam: Exam) -> Self {
        let body = exam.body;
        Self {
            id: exam.id.to_string(),
            title: body.title,
            subject_id: body.subject_id.to_string(),
            exam_type_id: body.exam_type_id.to_string(),
            package_id: body.package_id.to_string(),
            duration_minutes: body.duration_minutes,
            kkm: body.kkm,
            shuffle_questions: body.shuffle_questions,
            shuffle_options: body.shuffle_options,
            show_score: body.show_score,
            hide_token: body.hide_token,
            token: exam.token.as_str().to_owned(),
            question_count: exam.question_count,
            session_windows: body
                .session_windows
                .iter()
                .zip(exam.session_slot_names)
                .map(|(window, name)| SessionWindowResponse {
                    session_slot_id: window.session_slot_id.to_string(),
                    session_slot_name: name,
                    starts_at: timestamp(window.starts_at),
                    ends_at: timestamp(window.ends_at),
                })
                .collect(),
            class_ids: body.class_ids.iter().map(ToString::to_string).collect(),
            religion_filter: body.religion_filter,
            late_cut: body.late_cut,
            created_by: exam.created_by.to_string(),
            created_at: timestamp(exam.created_at),
            updated_at: timestamp(exam.updated_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExamsResponse {
    /// Ujian yang terlihat, urut waktu dibuat.
    pub items: Vec<ExamResponse>,
    /// `null` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
}

/// Saringan `GET /admin/exams`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct ExamListQuery {
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
}

/// Body `POST /admin/exams`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct CreateExamRequest {
    /// Wajib, 1–200 karakter setelah dipangkas.
    #[serde(default)]
    pub title: String,
    /// Wajib; sama dengan mapel paket.
    #[serde(default)]
    pub subject_id: Option<String>,
    /// Wajib; sama dengan jenis ujian paket.
    #[serde(default)]
    pub exam_type_id: Option<String>,
    /// Wajib; paket yang belum dihapus dan terlihat oleh pelaku.
    #[serde(default)]
    pub package_id: Option<String>,
    /// Wajib, 1–1440 menit.
    #[serde(default)]
    pub duration_minutes: Option<i64>,
    /// Wajib, 0–100.
    #[serde(default)]
    pub kkm: Option<i64>,
    /// Bawaan `false`.
    #[serde(default)]
    pub shuffle_questions: bool,
    /// Bawaan `false`.
    #[serde(default)]
    pub shuffle_options: bool,
    /// Bawaan `false`.
    #[serde(default)]
    pub show_score: bool,
    /// Bawaan `false` (token tampil di daftar ujian siswa).
    #[serde(default)]
    pub hide_token: bool,
    /// Jadwal per sesi; boleh kosong.
    #[serde(default)]
    pub session_windows: Vec<SessionWindowRequest>,
    /// Kelas peserta yang belum dihapus, tanpa ganda; boleh kosong.
    #[serde(default)]
    pub class_ids: Vec<String>,
    /// `null` = semua agama; selain itu salah satu daftar agama tenant (ejaan lain seperti Budha,
    /// Kong Hu Cu, Protestan dikenali).
    #[serde(default)]
    pub religion_filter: Option<String>,
    /// Bawaan `false`.
    #[serde(default)]
    pub late_cut: bool,
}

/// Body `PUT /admin/exams/{id}`: mengganti semua field yang dapat diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct UpdateExamRequest {
    /// Wajib, 1–200 karakter setelah dipangkas.
    #[serde(default)]
    pub title: String,
    /// Wajib; sama dengan mapel paket.
    #[serde(default)]
    pub subject_id: Option<String>,
    /// Wajib; sama dengan jenis ujian paket.
    #[serde(default)]
    pub exam_type_id: Option<String>,
    /// Wajib; paket yang belum dihapus dan terlihat oleh pelaku. Mengganti paket mengisi ulang
    /// daftar soal ujian.
    #[serde(default)]
    pub package_id: Option<String>,
    /// Wajib, 1–1440 menit.
    #[serde(default)]
    pub duration_minutes: Option<i64>,
    /// Wajib, 0–100.
    #[serde(default)]
    pub kkm: Option<i64>,
    #[serde(default)]
    pub shuffle_questions: bool,
    #[serde(default)]
    pub shuffle_options: bool,
    #[serde(default)]
    pub show_score: bool,
    #[serde(default)]
    pub hide_token: bool,
    /// Jadwal per sesi; boleh kosong.
    #[serde(default)]
    pub session_windows: Vec<SessionWindowRequest>,
    /// Kelas peserta yang belum dihapus, tanpa ganda; boleh kosong.
    #[serde(default)]
    pub class_ids: Vec<String>,
    /// `null` = semua agama; selain itu salah satu daftar agama tenant (ejaan lain seperti Budha,
    /// Kong Hu Cu, Protestan dikenali).
    #[serde(default)]
    pub religion_filter: Option<String>,
    /// Bawaan `false`.
    #[serde(default)]
    pub late_cut: bool,
    /// `true` membuat token 6 digit baru.
    #[serde(default)]
    pub regenerate_token: bool,
}

impl From<CreateExamRequest> for ExamInput {
    fn from(body: CreateExamRequest) -> Self {
        Self {
            title: body.title,
            subject_id: body.subject_id,
            exam_type_id: body.exam_type_id,
            package_id: body.package_id,
            duration_minutes: body.duration_minutes,
            kkm: body.kkm,
            shuffle_questions: body.shuffle_questions,
            shuffle_options: body.shuffle_options,
            show_score: body.show_score,
            hide_token: body.hide_token,
            session_windows: window_drafts(body.session_windows),
            class_ids: body.class_ids,
            religion_filter: body.religion_filter,
            late_cut: body.late_cut,
        }
    }
}

/// Ujian yang terlihat, satu halaman.
#[utoipa::path(
    get,
    path = "/api/v1/admin/exams",
    tag = "exams",
    security(("bearer" = [])),
    params(ExamListQuery),
    responses(
        (status = 200, description = "Ujian yang terlihat menurut cakupan grant `exams:view`, urut waktu dibuat.", body = ExamsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:view`, `validation_failed` (`invalid` untuk `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_exams<P, S, A>(
    State(state): State<ExamState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<ExamListQuery>,
) -> Result<Json<ExamsResponse>, ApiError>
where
    P: QuestionPackageStore,
    S: ExamStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let input = ListExamsInput {
        cursor: query.cursor,
        limit: parse_limit(query.limit.as_deref())?,
    };
    let page = state.exams.list(&who, input).await?;
    Ok(Json(ExamsResponse {
        items: page.items.into_iter().map(ExamResponse::from).collect(),
        next_cursor: page.next_cursor,
    }))
}

/// Membuat ujian dengan token 6 digit dan daftar soal dari paket.
#[utoipa::path(
    post,
    path = "/api/v1/admin/exams",
    tag = "exams",
    security(("bearer" = [])),
    request_body = CreateExamRequest,
    responses(
        (status = 201, description = "Ujian dibuat.", body = ExamResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:create`, `validation_failed` (`required`/`invalid` untuk `title`, `subject_id`, `exam_type_id`, `package_id`, `duration_minutes`, `kkm`; `package_id` tidak sah bila paket tidak terlihat atau sudah dihapus; `subject_id`/`exam_type_id` tidak sah bila berbeda dengan paket; `required`/`invalid`/`duplicate` untuk `session_windows[i].session_slot_id` (sesi tidak ada atau terhapus = `invalid`), `required`/`invalid` untuk `session_windows[i].starts_at` dan `session_windows[i].ends_at` (`ends_at` tidak sesudah `starts_at` = `invalid`), `required`/`invalid`/`duplicate` untuk `class_ids[i]` (kelas tidak ada atau terhapus = `invalid`), `invalid` untuk `religion_filter` di luar daftar agama tenant).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_exam<P, S, A>(
    State(state): State<ExamState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateExamRequest>,
) -> Result<(StatusCode, Json<ExamResponse>), ApiError>
where
    P: QuestionPackageStore,
    S: ExamStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let exam = state.exams.create(&who, body.into()).await?;
    Ok((StatusCode::CREATED, Json(exam.into())))
}

/// Satu ujian yang terlihat.
#[utoipa::path(
    get,
    path = "/api/v1/admin/exams/{id}",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    responses(
        (status = 200, description = "Ujian.", body = ExamResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:view`, `not_found` (`exam`) bila ujian tidak ada atau tidak terlihat.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_exam<P, S, A>(
    State(state): State<ExamState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<ExamResponse>, ApiError>
where
    P: QuestionPackageStore,
    S: ExamStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let exam = state.exams.get(&who, exam_id(&id)).await?;
    Ok(Json(exam.into()))
}

/// Mengganti field ujian; token dibuat ulang bila `regenerate_token`.
#[utoipa::path(
    put,
    path = "/api/v1/admin/exams/{id}",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    request_body = UpdateExamRequest,
    responses(
        (status = 200, description = "Ujian diganti.", body = ExamResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:update` atau bila bukan pemilik ujian (ABAC-02), `not_found` (`exam`), `validation_failed` (`required`/`invalid` untuk `title`, `subject_id`, `exam_type_id`, `package_id`, `duration_minutes`, `kkm`; `package_id` tidak sah bila paket tidak terlihat atau sudah dihapus; `subject_id`/`exam_type_id` tidak sah bila berbeda dengan paket; `required`/`invalid`/`duplicate` untuk `session_windows[i].session_slot_id` (sesi tidak ada atau terhapus = `invalid`), `required`/`invalid` untuk `session_windows[i].starts_at` dan `session_windows[i].ends_at` (`ends_at` tidak sesudah `starts_at` = `invalid`), `required`/`invalid`/`duplicate` untuk `class_ids[i]` (kelas tidak ada atau terhapus = `invalid`), `invalid` untuk `religion_filter` di luar daftar agama tenant), `constraint_violation` (`ssd_package_author_proctor`, dengan `constraint_id`) bila paket baru milik Pengawas ujian ini dan batasan konflik kepentingan menyala.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_exam<P, S, A>(
    State(state): State<ExamState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateExamRequest>,
) -> Result<Json<ExamResponse>, ApiError>
where
    P: QuestionPackageStore,
    S: ExamStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let regenerate_token = body.regenerate_token;
    let input = ExamInput {
        title: body.title,
        subject_id: body.subject_id,
        exam_type_id: body.exam_type_id,
        package_id: body.package_id,
        duration_minutes: body.duration_minutes,
        kkm: body.kkm,
        shuffle_questions: body.shuffle_questions,
        shuffle_options: body.shuffle_options,
        show_score: body.show_score,
        hide_token: body.hide_token,
        session_windows: window_drafts(body.session_windows),
        class_ids: body.class_ids,
        religion_filter: body.religion_filter,
        late_cut: body.late_cut,
    };
    let exam = state
        .exams
        .update(&who, exam_id(&id), input, regenerate_token)
        .await?;
    Ok(Json(exam.into()))
}

/// Menghapus ujian (soft delete).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/exams/{id}",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    responses(
        (status = 204, description = "Ujian dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:delete` atau bila bukan pemilik ujian (ABAC-02), `not_found` (`exam`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_exam<P, S, A>(
    State(state): State<ExamState<P, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    P: QuestionPackageStore,
    S: ExamStore,
    A: Authorizer,
{
    state
        .exams
        .delete(&principal.actor(client.ip), exam_id(&id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
