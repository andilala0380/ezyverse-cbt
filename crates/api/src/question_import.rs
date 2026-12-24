//! F1-06.1: `POST /api/v1/admin/question-packages/{id}/questions/bulk` (PRD QB-08, QB-09, 9;
//! Q-136 opsi a). Soal diparse di browser dan dikirim sebagai JSON (FE §18); server memvalidasi
//! ulang setiap soal, memeriksa duplikat, lalu menyerahkan penyimpanan ke job `import_questions`.
//! Rute dideklarasikan dengan `questions:create`; use case juga memeriksa `questions:update` pada
//! paket (ABAC-02).

use std::sync::Arc;

use application::ports::authz::Authorizer;
use application::ports::job_runs::TenantJobs;
use application::ports::question_packages::QuestionPackageStore;
use application::ports::questions::QuestionStore;
use application::ports::storage::ObjectStorage;
use application::question_bank::import::{QuestionImportInput, StartQuestionImport};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::{HeaderMap, StatusCode};
use domain::authz::catalog::perm::QUESTIONS_CREATE;
use domain::question_bank::QuestionPackageId;
use domain::question_import::MAX_IMPORT_BODY_BYTES;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::question_bank::QuestionRequest;
use crate::routing::{RouteTable, post};
use crate::student_import::{JobAccepted, idempotency_key};

/// Dependensi rute import soal.
pub struct QuestionImportState<S, P, Q, J, A> {
    start: Arc<StartQuestionImport<S, P, Q, J, A>>,
    authenticator: Authenticator,
}

impl<S, P, Q, J, A> Clone for QuestionImportState<S, P, Q, J, A> {
    fn clone(&self) -> Self {
        Self {
            start: Arc::clone(&self.start),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, P, Q, J, A> QuestionImportState<S, P, Q, J, A>
where
    S: ObjectStorage,
    P: QuestionPackageStore,
    Q: QuestionStore,
    J: TenantJobs,
    A: Authorizer,
{
    pub fn new(start: StartQuestionImport<S, P, Q, J, A>, authenticator: Authenticator) -> Self {
        Self {
            start: Arc::new(start),
            authenticator,
        }
    }
}

impl<S, P, Q, J, A> FromRef<QuestionImportState<S, P, Q, J, A>> for Authenticator {
    fn from_ref(state: &QuestionImportState<S, P, Q, J, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/question-packages/{id}/questions/bulk`.
pub fn routes<S, P, Q, J, A>(state: QuestionImportState<S, P, Q, J, A>) -> RouteTable
where
    S: ObjectStorage + 'static,
    P: QuestionPackageStore + 'static,
    Q: QuestionStore + 'static,
    J: TenantJobs + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/question-packages/{id}/questions/bulk")
                .perm(QUESTIONS_CREATE)
                .handler(import_questions::<S, P, Q, J, A>)
                .body_limit(MAX_IMPORT_BODY_BYTES),
        )
        .with_state(state)
}

/// Body import. Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct BulkQuestionsRequest {
    /// Wajib: format berkas asal di browser, `docx` atau `xlsx`; hanya dicatat.
    #[serde(default)]
    #[schema(example = "docx")]
    pub format: Option<String>,
    /// `""` (bawaan) = tolak dengan 409 `duplicates` bila ada duplikat; `skip` = lewati duplikat;
    /// `all` = simpan semua.
    #[serde(default)]
    #[schema(example = "")]
    pub duplicate_mode: Option<String>,
    /// 1–500 soal, urut berkas; nomor soal = posisi mulai 1. Body tiap soal sama dengan membuat
    /// satu soal, tanpa ID opsi, pernyataan, atau pasangan.
    #[serde(default)]
    pub questions: Vec<QuestionRequest>,
}

/// Mengimpor soal ke akhir paket lewat job latar.
#[utoipa::path(
    post,
    path = "/api/v1/admin/question-packages/{id}/questions/bulk",
    tag = "question_bank",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID paket soal."),
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan body yang sama dalam 24 jam mengembalikan job yang sama."),
    ),
    request_body = BulkQuestionsRequest,
    responses(
        (status = 202, description = "Soal lolos validasi; disimpan job `import_questions` dalam satu transaksi dengan duplikat dicek ulang. Hasilnya di `GET /api/v1/admin/jobs/{id}`: `created` soal tersimpan, `failed` duplikat yang dilewati atau penyebab gagal, `errors` berisi `{row: nomor soal (0 = seluruh import), field, code, constraint}` dengan kode `duplicates` (`constraint` `exact`/`similar`), `package_locked`, `not_found`, atau galat validasi ulang.", body = JobAccepted),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `questions:create` atau bila bukan pemilik paket (ABAC-02), `not_found` (`question_package`) untuk paket yang tidak terlihat, `validation_failed` (`required`, `invalid` untuk `Idempotency-Key`; `required`, `invalid` untuk `format`; `invalid` untuk `duplicate_mode`; `required`, `too_large` (lebih dari 500) untuk `questions`; galat field soal sebagai `questions[i].<field>` dengan i mulai 0; body di atas 10 MiB atau bukan JSON tanpa field), `missing_answer_key` dan `duplicate_options` (`details.numbers` berisi nomor soal di berkas), `package_locked` bila paket sudah dikerjakan peserta, `duplicates` bila `duplicate_mode` kosong dan ada duplikat (`details.duplicates`: `[{number, match: exact|similar, existing_question_id, existing_number, file_number}]`, urut `number`), `idempotency_conflict` bila kunci sudah dipakai dengan body atau paket lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn import_questions<S, P, Q, J, A>(
    State(state): State<QuestionImportState<S, P, Q, J, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<BulkQuestionsRequest>,
) -> Result<(StatusCode, Json<JobAccepted>), ApiError>
where
    S: ObjectStorage,
    P: QuestionPackageStore,
    Q: QuestionStore,
    J: TenantJobs,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let package = QuestionPackageId::from_uuid(Uuid::parse_str(&id).unwrap_or_default());
    let permit = state.start.permit(&who, package).await?;
    let key = idempotency_key(&headers)?;
    let input = QuestionImportInput {
        format: body.format.unwrap_or_default(),
        duplicate_mode: body.duplicate_mode.unwrap_or_default(),
        questions: body.questions.into_iter().map(Into::into).collect(),
    };
    let job = permit.start(key, input).await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(JobAccepted {
            job_id: job.to_string(),
        }),
    ))
}
