//! F2-02.2: detail jawaban seorang peserta bagi pengawas (PRD PRC-02, 9; Q-164 opsi a, ADR-0027).

use std::collections::BTreeMap;
use std::sync::Arc;

use application::answer_review::{AnswerReview, ReviewAnswers, ReviewedQuestion};
use application::media_url::MediaUrls;
use application::ports::authz::Authorizer;
use application::ports::exams::ExamStore;
use application::ports::monitoring::AnswerReviewStore;
use application::ports::question_packages::QuestionPackageStore;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use domain::authz::catalog::perm::EXAMS_MONITOR;
use domain::exam::ExamId;
use domain::participant::ParticipantId;
use domain::scoring::Mark;
use domain::tenant::TenantId;
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::routing::{RouteTable, get};
use crate::student::dto::{PaperPassageResponse, PaperQuestionResponse, paper_media};

/// Dependensi rute detail jawaban.
pub struct AnswerReviewState<E, R, S, A> {
    review: Arc<ReviewAnswers<E, R, S, A>>,
    urls: MediaUrls,
    authenticator: Authenticator,
}

impl<E, R, S, A> Clone for AnswerReviewState<E, R, S, A> {
    fn clone(&self) -> Self {
        Self {
            review: Arc::clone(&self.review),
            urls: self.urls.clone(),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<E, R, S, A> AnswerReviewState<E, R, S, A> {
    pub fn new(
        review: ReviewAnswers<E, R, S, A>,
        urls: MediaUrls,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            review: Arc::new(review),
            urls,
            authenticator,
        }
    }
}

impl<E, R, S, A> FromRef<AnswerReviewState<E, R, S, A>> for Authenticator {
    fn from_ref(state: &AnswerReviewState<E, R, S, A>) -> Self {
        state.authenticator.clone()
    }
}

pub fn routes<E, R, S, A>(state: AnswerReviewState<E, R, S, A>) -> RouteTable
where
    E: ExamStore + 'static,
    R: AnswerReviewStore + 'static,
    S: QuestionPackageStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/exams/{id}/participants/{pid}/answers")
                .perm(EXAMS_MONITOR)
                .handler(participant_answers::<E, R, S, A>),
        )
        .with_state(state)
}

/// Satu soal seperti di paper peserta, ditambah jawaban dan hasilnya.
#[derive(Serialize, ToSchema)]
pub struct ReviewedQuestionResponse {
    #[serde(flatten)]
    pub question: PaperQuestionResponse,
    /// Persis seperti dikirim siswa; `null` bila belum dijawab atau dikosongkan.
    pub answer: Option<Value>,
    /// Tanda ragu-ragu.
    pub doubtful: bool,
    /// `correct` (skor penuh), `partial`, `wrong` (skor 0), atau `ungraded` (uraian, dinilai
    /// guru); `null` bila belum dijawab atau dikosongkan.
    #[schema(value_type = Option<String>, example = "partial")]
    pub result: Option<&'static str>,
    /// Skor otomatis tanpa pembulatan; `null` untuk uraian dan soal yang belum dijawab.
    pub points: Option<f64>,
    pub weight: f64,
    /// Kunci dalam bentuk jawabannya, kecuali `multiple_choice` dan `true_false` yang berupa
    /// daftar ID opsi. `null` untuk uraian, dan selalu bila `keys_visible` = `false`.
    pub key: Option<Value>,
}

impl From<ReviewedQuestion> for ReviewedQuestionResponse {
    fn from(reviewed: ReviewedQuestion) -> Self {
        Self {
            question: reviewed.question.into(),
            answer: reviewed.answer.map(|answer| answer.0),
            doubtful: reviewed.doubtful,
            result: reviewed.mark.map(Mark::as_str),
            points: reviewed.points,
            weight: reviewed.weight,
            key: reviewed.key,
        }
    }
}

/// `GET /admin/exams/{id}/participants/{pid}/answers`.
#[derive(Serialize, ToSchema)]
pub struct ParticipantAnswersResponse {
    /// `true` bila paket soal ujian ini terlihat oleh pemanggil di bank soal.
    pub keys_visible: bool,
    /// Urutan peserta itu; kosong bila ia belum pernah mulai.
    pub questions: Vec<ReviewedQuestionResponse>,
    pub passages: Vec<PaperPassageResponse>,
    /// URL bertanda tangan per `media_id` yang dirujuk soal atau wacana; berlaku 60 menit
    /// (BE §14).
    pub media: BTreeMap<String, String>,
}

impl ParticipantAnswersResponse {
    fn new(review: AnswerReview, urls: &MediaUrls, tenant: TenantId, now: OffsetDateTime) -> Self {
        let questions = review.questions.iter().map(|reviewed| &reviewed.question);
        let media = paper_media(questions, &review.passages, |id| {
            urls.for_staff(tenant, id, now).url
        });
        Self {
            keys_visible: review.keys_visible,
            questions: review.questions.into_iter().map(Into::into).collect(),
            passages: review.passages.into_iter().map(Into::into).collect(),
            media,
        }
    }
}

/// Jawaban seorang peserta dalam urutan soal dan opsi miliknya, dengan hasil per soal (PRC-02).
#[utoipa::path(
    get,
    path = "/api/v1/admin/exams/{id}/participants/{pid}/answers",
    tag = "exams",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("pid" = String, Path, description = "`participant_id` dari daftar peserta."),
    ),
    responses(
        (status = 200, description = "Paper peserta dengan jawaban dan hasilnya.", body = ParticipantAnswersResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:monitor` pada ujian ini, `not_found` (`exam`, `participant`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn participant_answers<E, R, S, A>(
    State(state): State<AnswerReviewState<E, R, S, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, pid)): Path<(String, String)>,
) -> Result<Json<ParticipantAnswersResponse>, ApiError>
where
    E: ExamStore,
    R: AnswerReviewStore,
    S: QuestionPackageStore,
    A: Authorizer,
{
    // Yang bukan UUID tidak pernah ada.
    let exam = ExamId::from_uuid(Uuid::parse_str(&id).unwrap_or_default());
    let participant = ParticipantId::from_uuid(Uuid::parse_str(&pid).unwrap_or_default());
    let who = principal.actor(client.ip);
    let review = state.review.review(&who, exam, participant).await?;
    Ok(Json(ParticipantAnswersResponse::new(
        review,
        &state.urls,
        who.tenant,
        OffsetDateTime::now_utc(),
    )))
}
