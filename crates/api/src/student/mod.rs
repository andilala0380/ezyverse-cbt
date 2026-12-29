//! F1-11.1, F1-11.2, F1-12.1, F1-12.2, F1-14.1, dan F2-03.1: `/api/v1/student/exams` (PRD STU-01, 04, 05, 12,
//! EXM-03, 04, 10, RES-01, 02, AC-02, AC-03, AC-04, AC-06, 9, SEC-001; BE §13.1, §13.3, §13.4, §13.6,
//! §14, §16; Q-131, Q-132, Q-134, Q-145, dan Q-146 opsi a). Rute dideklarasikan dengan izin
//! `exams:take`, `answers:save` untuk simpan jawaban, dan `exams:submit` untuk submit (BE §9.9); use
//! case memutuskan siapa peserta, batas percobaan token, jendela sesi, perpindahan status, siapa boleh
//! membuka paper dan melihat nilai, serta strike dan rate limit laporan anti-cheat.

pub mod dto;

use std::sync::Arc;
use std::time::Instant;

use application::media_url::MediaUrls;
use application::ports::authz::Authorizer;
use application::ports::participants::ParticipantStore;
use application::ports::realtime::EventPublisher;
use application::ports::student_exams::{
    AnswerResult, ReportRateLimiter, StudentExamStore, TokenAttempts,
};
use application::student_exams::TakeExams;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::HeaderMap;
use domain::answer::ANSWER_BODY_LIMIT;
use domain::anticheat::REPORT_BODY_LIMIT;
use domain::authz::catalog::perm::{ANSWERS_SAVE, EXAMS_SUBMIT, EXAMS_TAKE};
use domain::exam::ExamId;
use domain::tenant::TenantId;
use domain::warning::WarningId;
use shared::metrics::{ANSWER_SAVE_DURATION_SECONDS, ANSWER_STALE_WRITES_TOTAL};
use time::OffsetDateTime;
use uuid::Uuid;

use self::dto::{
    AcknowledgeWarningResponse, ExamStateResponse, IndicatorRequest, IndicatorResponse,
    PaperResponse, SaveAnswerRequest, SaveAnswerResponse, StartExamRequest, StartExamResponse,
    StudentExamsResponse, SubmitExamResponse, SyncAnswersRequest, SyncAnswersResponse,
    ViolationRequest, ViolationResponse,
};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, get, post, put};
use crate::student_import::idempotency_key;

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
            put("/api/v1/student/exams/{id}/answers/{qid}")
                .perm(ANSWERS_SAVE)
                .handler(save_answer::<S, P, T, R, E, A>)
                .body_limit(ANSWER_BODY_LIMIT),
        )
        .register(
            post("/api/v1/student/exams/{id}/answers/sync")
                .perm(ANSWERS_SAVE)
                .handler(sync_answers::<S, P, T, R, E, A>)
                .body_limit(ANSWER_BODY_LIMIT),
        )
        .register(
            post("/api/v1/student/exams/{id}/submit")
                .perm(EXAMS_SUBMIT)
                .handler(submit_exam::<S, P, T, R, E, A>),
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
        .register(
            post("/api/v1/student/exams/{id}/warnings/{wid}/ack")
                .perm(EXAMS_TAKE)
                .handler(acknowledge_warning::<S, P, T, R, E, A>),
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
        (status = 200, description = "Nama dan foto siswa, soal, wacana, dan URL media bertanda tangan (berlaku sampai tenggat + 60 menit). Tanpa `is_correct`, `is_true`, pasangan menjodohkan, pembahasan, dan bobot.", body = PaperResponse),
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
        (status = 200, description = "State peserta. `participant_id`, `started_at`, `deadline` bernilai `null` bila belum pernah mulai. `answers` berisi jawaban tersimpan dan `warnings` teguran yang belum dikonfirmasi selama `berlangsung` atau `diblokir`.", body = ExamStateResponse),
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

/// Metrik simpan jawaban (BE §16): lama simpan per request dan jumlah versi lama yang diabaikan.
fn record_save(tenant: TenantId, started: Instant, stale: usize) {
    metrics::histogram!(ANSWER_SAVE_DURATION_SECONDS, "tenant" => tenant.to_string())
        .record(started.elapsed().as_secs_f64());
    if stale > 0 {
        metrics::counter!(ANSWER_STALE_WRITES_TOTAL, "tenant" => tenant.to_string())
            .increment(stale as u64);
    }
}

/// Menyimpan satu jawaban berversi. Versi yang tidak lebih baru diabaikan tanpa galat.
#[utoipa::path(
    put,
    path = "/api/v1/student/exams/{id}/answers/{qid}",
    tag = "student",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("qid" = String, Path, description = "ID soal dari paper."),
    ),
    request_body = SaveAnswerRequest,
    responses(
        (status = 200, description = "Jawaban tersimpan, atau `applied: false` bila versi tersimpan sama atau lebih baru.", body = SaveAnswerResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `answers:save`; `not_found` (`exam`) bila bukan peserta, (`question`) bila soal tidak ada di paper; `validation_failed` bila `version` atau `value` tidak sah, atau body lebih dari 2 MB; `invalid_transition` (`details.status`) bila peserta tidak sedang mengerjakan; `time_over` di luar batas simpan.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn save_answer<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, question)): Path<(String, String)>,
    JsonBody(body): JsonBody<SaveAnswerRequest>,
) -> Result<Json<SaveAnswerResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
    E: EventPublisher,
    A: Authorizer,
{
    let started = Instant::now();
    let now = OffsetDateTime::now_utc();
    let who = principal.actor(client.ip);
    let draft = body.draft(&question)?;
    let saved = state
        .exams
        .save_answer(&who, exam_id(&id), draft, now)
        .await?;
    record_save(who.tenant, started, usize::from(!saved.applied));
    Ok(Json(saved.into()))
}

/// Mengirim ulang jawaban yang tertunda, paling banyak 200, dalam satu transaksi.
#[utoipa::path(
    post,
    path = "/api/v1/student/exams/{id}/answers/sync",
    tag = "student",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    request_body = SyncAnswersRequest,
    responses(
        (status = 200, description = "Satu hasil per jawaban, urut kiriman. Jawaban yang tidak sah dilewati dengan `error`; yang lain tetap tersimpan.", body = SyncAnswersResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `answers:save`; `not_found` (`exam`) bila bukan peserta; `validation_failed` bila body tidak terbaca, lebih dari 2 MB, atau tidak berisi 1–200 jawaban; `invalid_transition` (`details.status`) bila peserta tidak sedang mengerjakan; `time_over` di luar batas simpan.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn sync_answers<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<SyncAnswersRequest>,
) -> Result<Json<SyncAnswersResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
    E: EventPublisher,
    A: Authorizer,
{
    let started = Instant::now();
    let now = OffsetDateTime::now_utc();
    let who = principal.actor(client.ip);
    let mut items = Vec::new();
    let mut drafts = Vec::new();
    for (question, draft) in body.items()? {
        items.push((question, draft.is_some()));
        drafts.extend(draft);
    }
    let saved = state
        .exams
        .save_answers(&who, exam_id(&id), drafts, now)
        .await?;
    let stale = saved
        .iter()
        .filter(|result| matches!(result, AnswerResult::Saved { applied: false, .. }))
        .count();
    record_save(who.tenant, started, stale);
    Ok(Json(SyncAnswersResponse::new(items, saved)))
}

/// Mengumpulkan ujian dan menilainya dari jawaban yang sudah tersimpan. Jawaban yang belum terkirim
/// harus dikirim lewat `…/answers/sync` lebih dulu.
#[utoipa::path(
    post,
    path = "/api/v1/student/exams/{id}/submit",
    tag = "student",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan ujian yang sama dalam 24 jam mengembalikan hasil pertama tanpa mengubah apa pun."),
    ),
    responses(
        (status = 200, description = "Ujian terkumpul.", body = SubmitExamResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:submit`; `not_found` (`exam`) bila bukan peserta; `validation_failed` (`required`, `invalid` untuk `Idempotency-Key`); `idempotency_conflict` bila kunci sudah dipakai untuk ujian lain; `invalid_transition` (`details.status`) bila peserta tidak sedang mengerjakan, termasuk sudah `selesai` dengan kunci lain; `time_over` di luar jendela sesi atau lebih dari 15 menit sesudahnya. Pada `internal_error` tidak ada yang berubah; ulangi dengan kunci yang sama.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn submit_exam<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<SubmitExamResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
    E: EventPublisher,
    A: Authorizer,
{
    let now = OffsetDateTime::now_utc();
    let who = principal.actor(client.ip);
    let key = idempotency_key(&headers)?;
    let submitted = state.exams.submit(&who, exam_id(&id), key, now).await?;
    Ok(Json(SubmitExamResponse::new(submitted, now)))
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

/// *Saya Mengerti* pada teguran pengawas.
#[utoipa::path(
    post,
    path = "/api/v1/student/exams/{id}/warnings/{wid}/ack",
    tag = "student",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("wid" = String, Path, description = "ID teguran."),
    ),
    responses(
        (status = 200, description = "Waktu konfirmasi pertama; kiriman ulang tidak mengubahnya. Berlaku juga setelah ujian dikumpulkan.", body = AcknowledgeWarningResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:take`; `not_found` (`exam`) bila bukan peserta, (`warning`) bila bukan tegurannya.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn acknowledge_warning<S, P, T, R, E, A>(
    State(state): State<StudentExamState<S, P, T, R, E, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, wid)): Path<(String, String)>,
) -> Result<Json<AcknowledgeWarningResponse>, ApiError>
where
    S: StudentExamStore,
    P: ParticipantStore,
    T: TokenAttempts,
    R: ReportRateLimiter,
    E: EventPublisher,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let warning = WarningId::from_uuid(Uuid::parse_str(&wid).unwrap_or_default());
    let at = state
        .exams
        .acknowledge_warning(&who, exam_id(&id), warning)
        .await?;
    Ok(Json(AcknowledgeWarningResponse::new(at)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::tests::Keys;

    #[test]
    fn metrik_simpan_jawaban_berlabel_tenant_dan_hanya_menghitung_versi_lama() {
        let tenant = TenantId::from_uuid(uuid::Uuid::from_u128(1));
        let keys = Keys::default();
        metrics::with_local_recorder(&keys, || {
            record_save(tenant, Instant::now(), 0);
            record_save(tenant, Instant::now(), 2);
        });
        let label = "{tenant=00000000-0000-0000-0000-000000000001}";
        assert_eq!(
            keys.recorded(),
            [
                format!("answer_save_duration_seconds{label}"),
                format!("answer_save_duration_seconds{label}"),
                format!("answer_stale_writes_total{label}"),
            ]
        );
    }
}
