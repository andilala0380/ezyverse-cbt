//! F1-11.1, F1-11.2, dan F1-14.1: `/api/v1/student/exams` (PRD STU-01, 04, EXM-03, 04, AC-02,
//! AC-03, AC-04, AC-06, 9, SEC-001; BE §13.1, §13.6, §14; Q-131, Q-132, dan Q-134 opsi a). Rute
//! dideklarasikan dengan izin `exams:take` (BE §9.9); use case memutuskan siapa peserta, batas
//! percobaan token, jendela sesi, perpindahan status, siapa boleh membuka paper, serta strike dan
//! rate limit laporan anti-cheat.

pub mod dto;

use std::sync::Arc;

use application::media_url::MediaUrls;
use application::ports::authz::Authorizer;
use application::ports::participants::ParticipantStore;
use application::ports::realtime::EventPublisher;
use application::ports::student_exams::{ReportRateLimiter, StudentExamStore, TokenAttempts};
use application::student_exams::TakeExams;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use domain::anticheat::REPORT_BODY_LIMIT;
use domain::authz::catalog::perm::EXAMS_TAKE;
use domain::exam::ExamId;
use time::OffsetDateTime;
use uuid::Uuid;

use self::dto::{
    ExamStateResponse, IndicatorRequest, IndicatorResponse, PaperResponse, StartExamRequest,
    StartExamResponse, StudentExamsResponse, ViolationRequest, ViolationResponse,
};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, get, post};

/// Dependensi rute ujian siswa.
pub struct StudentExamState<S, P, T, R, E, A> {
    exams: Arc<TakeExams<S, P, T, R, E, A>>,
    urls: MediaUrls,
    authenticator: Authenticator,
}

impl<S, P, T, R, E, A> Clone for StudentExamState<S, P, T, R, E, A> {
    fn clone(&self) -> Self {
        Self {
            exams: Arc::clone(&self.exams),
            urls: self.urls.clone(),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, P, T, R, E, A> StudentExamState<S, P, T, R, E, A> {
    pub fn new(
        exams: TakeExams<S, P, T, R, E, A>,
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

impl<S, P, T, R, E, A> FromRef<StudentExamState<S, P, T, R, E, A>> for Authenticator {
    fn from_ref(state: &StudentExamState<S, P, T, R, E, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/student/exams`.
pub fn routes<S, P, T, R, E, A>(state: StudentExamState<S, P, T, R, E, A>) -> RouteTable
where
    S: StudentExamStore + 'static,
    P: ParticipantStore + 'static,
    T: TokenAttempts + 'static,
    R: ReportRateLimiter + 'static,
    E: EventPublisher + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/student/exams")
                .perm(EXAMS_TAKE)
                .handler(list_student_exams::<S, P, T, R, E, A>),
        )
        .register(
            post("/api/v1/student/exams/{id}/start")
                .perm(EXAMS_TAKE)
                .handler(start_exam::<S, P, T, R, E, A>),
        )
        .register(
            get("/api/v1/student/exams/{id}/paper")
                .perm(EXAMS_TAKE)
                .handler(exam_paper::<S, P, T, R, E, A>),
        )
        .register(
            get("/api/v1/student/exams/{id}/state")
                .perm(EXAMS_TAKE)
                .handler(exam_state::<S, P, T, R, E, A>),
        )
        .register(
            post("/api/v1/student/exams/{id}/violations")
                .perm(EXAMS_TAKE)
                .handler(report_violation::<S, P, T, R, E, A>)
                .body_limit(REPORT_BODY_LIMIT),
        )
        .register(
            post("/api/v1/student/exams/{id}/indicators")
                .perm(EXAMS_TAKE)
                .handler(report_indicator::<S, P, T, R, E, A>)
                .body_limit(REPORT_BODY_LIMIT),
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
pub async fn list_student_exams<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<StudentExamsResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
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
pub async fn start_exam<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<StartExamRequest>,
) -> Result<Json<StartExamResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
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
pub async fn exam_paper<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<PaperResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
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
pub async fn exam_state<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<ExamStateResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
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

/// Melaporkan pelanggaran (keluar layar penuh, tab tersembunyi, jendela kehilangan fokus).
#[utoipa::path(
    post,
    path = "/api/v1/student/exams/{id}/violations",
    tag = "student",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    request_body = ViolationRequest,
    responses(
        (status = 200, description = "Pelanggaran tercatat sebagai strike, atau `recorded: false` bila `client_event_id` sudah tercatat. Strike mencapai batas sekolah memblokir peserta dalam transaksi yang sama (`status` = `diblokir`).", body = ViolationResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:take`; `not_found` (`exam`) bila bukan peserta; `validation_failed` bila body tidak valid atau lebih dari 4 KB; `invalid_transition` (`details.status`) bila peserta tidak sedang mengerjakan; `quota_exceeded` (429, `Retry-After`, `details.scope` = `violation`) setelah 60 laporan pelanggaran dan indikasi dalam 60 detik.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn report_violation<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<ViolationRequest>,
) -> Result<Json<ViolationResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
    E: EventPublisher,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let report = body.report()?;
    let receipt = state
        .exams
        .report_violation(&who, exam_id(&id), report)
        .await?;
    Ok(Json(receipt.into()))
}

/// Melaporkan indikasi fokus untuk pengawas; bukan strike.
#[utoipa::path(
    post,
    path = "/api/v1/student/exams/{id}/indicators",
    tag = "student",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    request_body = IndicatorRequest,
    responses(
        (status = 200, description = "Indikasi tercatat, atau `recorded: false` bila `client_event_id` sudah tercatat atau peserta sudah punya 100 indikasi.", body = IndicatorResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:take`; `not_found` (`exam`) bila bukan peserta; `validation_failed` bila body tidak valid atau lebih dari 4 KB; `invalid_transition` (`details.status`) bila peserta tidak sedang mengerjakan; `quota_exceeded` (429, `Retry-After`, `details.scope` = `violation`) setelah 60 laporan pelanggaran dan indikasi dalam 60 detik.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn report_indicator<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<IndicatorRequest>,
) -> Result<Json<IndicatorResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
    E: EventPublisher,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let report = body.report()?;
    let receipt = state
        .exams
        .report_indicator(&who, exam_id(&id), report)
        .await?;
    Ok(Json(receipt.into()))
}
