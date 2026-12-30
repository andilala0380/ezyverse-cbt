//! F2-03: tindakan pengawas pada peserta (PRD PRC-03..06, PRC-12, 9; ADR-0028, ADR-0029, ADR-0030).

use std::sync::Arc;

use application::ports::authz::Authorizer;
use application::ports::exams::ExamStore;
use application::ports::proctoring::{Extended, ProctorStore, SentWarning};
use application::ports::realtime::EventPublisher;
use application::proctoring::{ExtendInput, ProctorParticipants};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::{HeaderMap, StatusCode};
use domain::authz::catalog::perm::{
    PARTICIPANTS_EXTEND_TIME, PARTICIPANTS_REOPEN, PARTICIPANTS_UNBLOCK, PARTICIPANTS_WARN,
};
use domain::exam::ExamId;
use domain::participant::{ParticipantId, ParticipantStatus};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, post};
use crate::student_import::idempotency_key;

/// Dependensi rute tindakan pengawas.
pub struct ProctoringState<E, S, P, A> {
    proctor: Arc<ProctorParticipants<E, S, P, A>>,
    authenticator: Authenticator,
}

impl<E, S, P, A> Clone for ProctoringState<E, S, P, A> {
    fn clone(&self) -> Self {
        Self {
            proctor: Arc::clone(&self.proctor),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<E, S, P, A> ProctoringState<E, S, P, A> {
    pub fn new(proctor: ProctorParticipants<E, S, P, A>, authenticator: Authenticator) -> Self {
        Self {
            proctor: Arc::new(proctor),
            authenticator,
        }
    }
}

impl<E, S, P, A> FromRef<ProctoringState<E, S, P, A>> for Authenticator {
    fn from_ref(state: &ProctoringState<E, S, P, A>) -> Self {
        state.authenticator.clone()
    }
}

pub fn routes<E, S, P, A>(state: ProctoringState<E, S, P, A>) -> RouteTable
where
    E: ExamStore + 'static,
    S: ProctorStore + 'static,
    P: EventPublisher + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/exams/{id}/participants/{pid}/warn")
                .perm(PARTICIPANTS_WARN)
                .handler(warn_participant::<E, S, P, A>),
        )
        .register(
            post("/api/v1/admin/exams/{id}/extend-time")
                .perm(PARTICIPANTS_EXTEND_TIME)
                .handler(extend_time::<E, S, P, A>),
        )
        .register(
            post("/api/v1/admin/exams/{id}/participants/{pid}/unblock")
                .perm(PARTICIPANTS_UNBLOCK)
                .handler(unblock_participant::<E, S, P, A>),
        )
        .register(
            post("/api/v1/admin/exams/{id}/participants/{pid}/reopen")
                .perm(PARTICIPANTS_REOPEN)
                .handler(reopen_participant::<E, S, P, A>),
        )
        .with_state(state)
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct WarnRequest {
    /// Preset atau pesan bebas; 1–300 karakter setelah dipangkas.
    #[schema(min_length = 1, max_length = 300)]
    pub message: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WarnResponse {
    pub id: String,
    /// Waktu server.
    #[schema(format = DateTime)]
    pub sent_at: String,
}

impl From<SentWarning> for WarnResponse {
    fn from(sent: SentWarning) -> Self {
        Self {
            id: sent.id.to_string(),
            sent_at: timestamp(sent.sent_at),
        }
    }
}

/// *Peringatkan*: teguran tampil di layar siswa sampai ia menekan *Saya Mengerti* (PRC-03).
#[utoipa::path(
    post,
    path = "/api/v1/admin/exams/{id}/participants/{pid}/warn",
    tag = "exams",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("pid" = String, Path, description = "ID peserta (`participant_id`)."),
    ),
    request_body = WarnRequest,
    responses(
        (status = 201, description = "Teguran tercatat dengan pelakunya dan dikirim sebagai `proctor_warning`; siswa yang sedang terputus menerimanya lewat `GET /student/exams/{id}/state`.", body = WarnResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `participants:warn` atas peserta ini; `not_found` (`exam`, `participant`); `validation_failed` (`message`: `required`, `invalid`); `invalid_transition` (`details.status`) bila peserta tidak `berlangsung` atau `diblokir`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn warn_participant<E, S, P, A>(
    State(state): State<ProctoringState<E, S, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, pid)): Path<(String, String)>,
    JsonBody(body): JsonBody<WarnRequest>,
) -> Result<(StatusCode, Json<WarnResponse>), ApiError>
where
    E: ExamStore,
    S: ProctorStore,
    P: EventPublisher,
    A: Authorizer,
{
    // Yang bukan UUID tidak pernah ada.
    let exam = ExamId::from_uuid(Uuid::parse_str(&id).unwrap_or_default());
    let participant = ParticipantId::from_uuid(Uuid::parse_str(&pid).unwrap_or_default());
    let sent = state
        .proctor
        .warn(
            &principal.actor(client.ip),
            exam,
            participant,
            &body.message,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(sent.into())))
}

/// Tepat satu dari `participant_id` dan `all`.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct ExtendTimeRequest {
    /// Satu peserta yang belum `selesai`.
    pub participant_id: Option<String>,
    /// `true` = semua siswa di sesi yang sedang berjalan, juga yang belum mulai.
    pub all: bool,
    /// Tambahan dalam menit; tiap tindakan dijumlahkan.
    #[schema(minimum = 1, maximum = 120)]
    pub minutes: Option<i32>,
    /// Paling banyak 200 karakter setelah dipangkas; tampil di layar siswa.
    #[schema(max_length = 200)]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SkippedParticipant {
    /// ID peserta.
    pub id: String,
    /// `finished` (sudah `selesai`).
    pub reason: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExtendTimeResponse {
    /// ID peserta yang waktunya bertambah. Siswa yang belum pernah mulai belum punya ID peserta,
    /// sehingga tidak tercantum walaupun ikut bertambah.
    pub processed: Vec<String>,
    pub skipped: Vec<SkippedParticipant>,
}

impl From<Extended> for ExtendTimeResponse {
    fn from(extended: Extended) -> Self {
        Self {
            processed: extended.processed.iter().map(ToString::to_string).collect(),
            skipped: extended
                .finished
                .iter()
                .map(|id| SkippedParticipant {
                    id: id.to_string(),
                    reason: "finished",
                })
                .collect(),
        }
    }
}

/// *Tambah Waktu* untuk satu peserta atau semua siswa di sesi yang sedang berjalan (PRC-04).
#[utoipa::path(
    post,
    path = "/api/v1/admin/exams/{id}/extend-time",
    tag = "exams",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan isi yang sama dalam 24 jam mengembalikan hasil pertama tanpa menambah waktu lagi."),
    ),
    request_body = ExtendTimeRequest,
    responses(
        (status = 200, description = "Tambahan tercatat dengan pelakunya dan dikirim sebagai `time_extension`. Jendela sesi dan tenggat siswa ikut mundur; tenggat barunya dibaca dari `GET /student/exams/{id}/state`.", body = ExtendTimeResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `participants:extend_time` atas peserta itu, atau atas ujiannya untuk `all`; `not_found` (`exam`, `participant`); `validation_failed` (`participant_id`, `minutes`, `Idempotency-Key`: `required` atau `invalid`; `all`, `reason`: `invalid`); `invalid_transition` (`details.status`) bila peserta `selesai`; `exam_not_open` bila tidak ada sesi yang sedang berjalan; `idempotency_conflict` bila kunci sudah dipakai untuk isi lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn extend_time<E, S, P, A>(
    State(state): State<ProctoringState<E, S, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<ExtendTimeRequest>,
) -> Result<Json<ExtendTimeResponse>, ApiError>
where
    E: ExamStore,
    S: ProctorStore,
    P: EventPublisher,
    A: Authorizer,
{
    let key = idempotency_key(&headers)?;
    let input = ExtendInput {
        participant: body.participant_id,
        all: body.all,
        minutes: body.minutes,
        reason: body.reason,
    };
    let exam = ExamId::from_uuid(Uuid::parse_str(&id).unwrap_or_default());
    let extended = state
        .proctor
        .extend(&principal.actor(client.ip), exam, key, &input)
        .await?;
    Ok(Json(extended.into()))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResumedParticipant {
    pub participant_id: String,
    /// Selalu `berlangsung`.
    pub status: &'static str,
}

impl ResumedParticipant {
    fn new(participant: ParticipantId, status: ParticipantStatus) -> Self {
        Self {
            participant_id: participant.to_string(),
            status: status.as_str(),
        }
    }
}

/// *Buka Blokir* (PRC-05). Strike siswa dihitung ulang dari 0.
#[utoipa::path(
    post,
    path = "/api/v1/admin/exams/{id}/participants/{pid}/unblock",
    tag = "exams",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("pid" = String, Path, description = "ID peserta (`participant_id`)."),
    ),
    responses(
        (status = 200, description = "Peserta mengerjakan lagi; siswanya menerima `unblocked`. Pelanggaran penyebab blokirnya ditandai dengan pelaku dan waktunya. Sisa waktu tidak diperiksa.", body = ResumedParticipant),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `participants:unblock` atas peserta ini; `not_found` (`exam`, `participant`); `invalid_transition` (`details.status`) bila peserta tidak `diblokir`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn unblock_participant<E, S, P, A>(
    State(state): State<ProctoringState<E, S, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, pid)): Path<(String, String)>,
) -> Result<Json<ResumedParticipant>, ApiError>
where
    E: ExamStore,
    S: ProctorStore,
    P: EventPublisher,
    A: Authorizer,
{
    let exam = ExamId::from_uuid(Uuid::parse_str(&id).unwrap_or_default());
    let participant = ParticipantId::from_uuid(Uuid::parse_str(&pid).unwrap_or_default());
    let status = state
        .proctor
        .unblock(&principal.actor(client.ip), exam, participant)
        .await?;
    Ok(Json(ResumedParticipant::new(participant, status)))
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct ReopenRequest {
    /// Tambahan waktu dalam menit.
    #[schema(minimum = 0, maximum = 120)]
    pub minutes: i32,
}

/// *Buka Kembali* mode *Lanjutkan* (PRC-06): jawaban dipertahankan dan strike dihitung ulang dari 0.
#[utoipa::path(
    post,
    path = "/api/v1/admin/exams/{id}/participants/{pid}/reopen",
    tag = "exams",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("pid" = String, Path, description = "ID peserta (`participant_id`)."),
    ),
    request_body = ReopenRequest,
    responses(
        (status = 200, description = "Peserta mengerjakan lagi; siswanya menerima `reopened`, dan `time_extension` bila ada tambahan waktu. Nilai dan waktu selesainya dikosongkan sampai dikumpulkan lagi. Semua pelanggarannya ditandai dengan pelaku dan waktunya.", body = ResumedParticipant),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `participants:reopen` atas peserta ini; `not_found` (`exam`, `participant`); `validation_failed` (`minutes`: `invalid`); `invalid_transition` (`details.status`) bila peserta belum `selesai`; `no_time_left` bila sisa waktu sesudah ditambah tidak lebih dari 30 detik, dengan `details.needed_minutes` = `minutes` terkecil yang cukup (bisa melebihi 120); `exam_not_open` bila siswa tidak punya sesi di ujian ini.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn reopen_participant<E, S, P, A>(
    State(state): State<ProctoringState<E, S, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path((id, pid)): Path<(String, String)>,
    JsonBody(body): JsonBody<ReopenRequest>,
) -> Result<Json<ResumedParticipant>, ApiError>
where
    E: ExamStore,
    S: ProctorStore,
    P: EventPublisher,
    A: Authorizer,
{
    let exam = ExamId::from_uuid(Uuid::parse_str(&id).unwrap_or_default());
    let participant = ParticipantId::from_uuid(Uuid::parse_str(&pid).unwrap_or_default());
    let status = state
        .proctor
        .reopen(&principal.actor(client.ip), exam, participant, body.minutes)
        .await?;
    Ok(Json(ResumedParticipant::new(participant, status)))
}
