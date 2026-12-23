//! F1-11.1 dan F1-11.2: `/api/v1/student/exams` (PRD STU-01, 04, EXM-03, 04, 9, SEC-001; BE §13.1,
//! §14; Q-131 dan Q-132 opsi a). Rute dideklarasikan dengan izin `exams:take` (BE §9.9); use case
//! memutuskan siapa peserta, batas percobaan token, jendela sesi, perpindahan status, dan siapa
//! boleh membuka paper.

pub mod dto;

use std::sync::Arc;

use application::media_url::MediaUrls;
use application::ports::authz::Authorizer;
use application::ports::participants::ParticipantStore;
use application::ports::realtime::EventPublisher;
use application::ports::student_exams::{StudentExamStore, TokenAttempts};
use application::student_exams::TakeExams;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use domain::authz::catalog::perm::EXAMS_TAKE;
use domain::exam::ExamId;
use time::OffsetDateTime;
use uuid::Uuid;

use self::dto::{
    ExamStateResponse, PaperResponse, StartExamRequest, StartExamResponse, StudentExamsResponse,
};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, get, post};

/// Dependensi rute ujian siswa.
pub struct StudentExamState<S, P, T, E, A> {
    exams: Arc<TakeExams<S, P, T, E, A>>,
    urls: MediaUrls,
    authenticator: Authenticator,
}

impl<S, P, T, E, A> Clone for StudentExamState<S, P, T, E, A> {
    fn clone(&self) -> Self {
        Self {
            exams: Arc::clone(&self.exams),
            urls: self.urls.clone(),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, P, T, E, A> StudentExamState<S, P, T, E, A> {
    pub fn new(
        exams: TakeExams<S, P, T, E, A>,
        urls: MediaUrls,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            exams: Arc::new(exams),
            urls,
            authenticator,
        }
    }
}

impl<S, P, T, E, A> FromRef<StudentExamState<S, P, T, E, A>> for Authenticator {
    fn from_ref(state: &StudentExamState<S, P, T, E, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/student/exams`.
pub fn routes<S, P, T, E, A>(state: StudentExamState<S, P, T, E, A>) -> RouteTable
where
    S: StudentExamStore + 'static,
    P: ParticipantStore + 'static,
    T: TokenAttempts + 'static,
    E: EventPublisher + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/student/exams")
                .perm(EXAMS_TAKE)
                .handler(list_student_exams::<S, P, T, E, A>),
        )
        .register(
            post("/api/v1/student/exams/{id}/start")
                .perm(EXAMS_TAKE)
                .handler(start_exam::<S, P, T, E, A>),
        )
        .register(
            get("/api/v1/student/exams/{id}/paper")
                .perm(EXAMS_TAKE)
                .handler(exam_paper::<S, P, T, E, A>),
        )
        .register(
            get("/api/v1/student/exams/{id}/state")
                .perm(EXAMS_TAKE)
                .handler(exam_state::<S, P, T, E, A>),
        )
        .with_state(state)
}

/// Daftar ujian siswa.
#[utoipa::path(
    get,
    path = "/api/v1/student/exams",
    tag = "student",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Semua ujian tempat siswa menjadi peserta: kelasnya terdaftar, agamanya memenuhi filter, dan sesinya dijadwalkan. `token` hanya bila *Tampil Token* menyala.", body = StudentExamsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:take`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_student_exams<S, P, T, E, A>(
    State(state): State<StudentExamState<S, P, T, E, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<StudentExamsResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    E: EventPublisher,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let items = state.exams.list(&who).await?;
    Ok(Json(StudentExamsResponse::new(
        items,
        OffsetDateTime::now_utc(),
    )))
}

/// Mulai atau melanjutkan ujian dengan token. Mulai pertama membuat urutan soal dan opsi peserta.
#[utoipa::path(
    post,
    path = "/api/v1/student/exams/{id}/start",
    tag = "student",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    request_body = StartExamRequest,
    responses(
        (status = 200, description = "Peserta berstatus `berlangsung`, baru dimulai atau dilanjutkan.", body = StartExamResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:take`; `not_found` (`exam`) bila bukan peserta; `token_rate_limited` (429, `Retry-After` sisa detik) setelah 5 kali token salah, selama 15 menit; `exam_not_open` di luar jendela sesi; `token_invalid` (422) bila token salah; `invalid_transition` bila peserta diblokir atau sudah selesai.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn start_exam<S, P, T, E, A>(
    State(state): State<StudentExamState<S, P, T, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<StartExamRequest>,
) -> Result<Json<StartExamResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    E: EventPublisher,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let now = OffsetDateTime::now_utc();
    let started = state
        .exams
        .start(&who, exam_id(&id), &body.token, now)
        .await?;
    Ok(Json(StartExamResponse::new(started, now)))
}

/// ID ujian dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu oleh rute.
fn exam_id(id: &str) -> ExamId {
    ExamId::from_uuid(Uuid::parse_str(id).unwrap_or_default())
}

/// Paper peserta yang sedang mengerjakan: soal dalam urutan peserta tanpa kunci jawaban.
#[utoipa::path(
    get,
    path = "/api/v1/student/exams/{id}/paper",
    tag = "student",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    responses(
        (status = 200, description = "Soal, wacana, dan URL media bertanda tangan (berlaku sampai tenggat + 60 menit). Tanpa `is_correct`, `is_true`, pasangan menjodohkan, pembahasan, dan bobot.", body = PaperResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:take`; `not_found` (`exam`) bila bukan peserta; `invalid_transition` (`details.status`) bila peserta belum mulai, dikeluarkan, diblokir, atau sudah selesai.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn exam_paper<S, P, T, E, A>(
    State(state): State<StudentExamState<S, P, T, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<PaperResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    E: EventPublisher,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let paper = state.exams.paper(&who, exam_id(&id)).await?;
    Ok(Json(PaperResponse::new(
        paper,
        &state.urls,
        who.tenant,
        OffsetDateTime::now_utc(),
    )))
}

/// Status, saat mulai, dan tenggat peserta; untuk semua status peserta.
#[utoipa::path(
    get,
    path = "/api/v1/student/exams/{id}/state",
    tag = "student",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    responses(
        (status = 200, description = "State peserta. `participant_id`, `started_at`, `deadline` bernilai `null` bila belum pernah mulai.", body = ExamStateResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:take`; `not_found` (`exam`) bila bukan peserta.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn exam_state<S, P, T, E, A>(
    State(state): State<StudentExamState<S, P, T, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<ExamStateResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    E: EventPublisher,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let exam = state.exams.state(&who, exam_id(&id)).await?;
    Ok(Json(ExamStateResponse::new(
        exam,
        OffsetDateTime::now_utc(),
    )))
}
