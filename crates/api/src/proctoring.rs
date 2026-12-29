//! F2-03.1: tindakan pengawas pada seorang peserta (PRD PRC-03, PRC-12, 9; Q-165 opsi a, ADR-0028).

use std::sync::Arc;

use application::ports::authz::Authorizer;
use application::ports::exams::ExamStore;
use application::ports::proctoring::{ProctorStore, SentWarning};
use application::ports::realtime::EventPublisher;
use application::proctoring::ProctorParticipants;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::PARTICIPANTS_WARN;
use domain::exam::ExamId;
use domain::participant::ParticipantId;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, post};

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
