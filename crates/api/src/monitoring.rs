//! F2-02.1: daftar peserta Live Monitoring (PRD PRC-01, 9; Q-161 opsi a, ADR-0025).

use std::sync::Arc;

use application::monitoring::{
    ListParticipantsInput, MonitorExam, MonitoredParticipant, ParticipantList, StatusSummary,
};
use application::ports::authz::Authorizer;
use application::ports::exams::ExamStore;
use application::ports::monitoring::{MonitoringStore, PresenceReader};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use domain::authz::catalog::perm::EXAMS_MONITOR;
use domain::exam::ExamId;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::query::QueryParams;
use crate::routing::{RouteTable, get};

/// Dependensi rute Live Monitoring.
pub struct MonitoringState<E, M, L, A> {
    monitor: Arc<MonitorExam<E, M, L, A>>,
    authenticator: Authenticator,
}

impl<E, M, L, A> Clone for MonitoringState<E, M, L, A> {
    fn clone(&self) -> Self {
        Self {
            monitor: Arc::clone(&self.monitor),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<E, M, L, A> MonitoringState<E, M, L, A> {
    pub fn new(monitor: MonitorExam<E, M, L, A>, authenticator: Authenticator) -> Self {
        Self {
            monitor: Arc::new(monitor),
            authenticator,
        }
    }
}

impl<E, M, L, A> FromRef<MonitoringState<E, M, L, A>> for Authenticator {
    fn from_ref(state: &MonitoringState<E, M, L, A>) -> Self {
        state.authenticator.clone()
    }
}

pub fn routes<E, M, L, A>(state: MonitoringState<E, M, L, A>) -> RouteTable
where
    E: ExamStore + 'static,
    M: MonitoringStore + 'static,
    L: PresenceReader + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/exams/{id}/participants")
                .perm(EXAMS_MONITOR)
                .handler(list_participants::<E, M, L, A>),
        )
        .with_state(state)
}

/// Saringan `GET /admin/exams/{id}/participants`; semuanya opsional.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct ParticipantListQuery {
    /// `terjadwal`, `sudah_login`, `berlangsung`, `diblokir`, atau `selesai`. Tidak memengaruhi
    /// `summary`.
    pub status: Option<String>,
    pub class_id: Option<String>,
    /// Potongan nama, NISN, atau nama pengguna, paling banyak 100 karakter.
    pub q: Option<String>,
}

/// Seorang peserta di layar pengawas.
#[derive(Debug, Serialize, ToSchema)]
pub struct MonitoredParticipantResponse {
    pub student_id: String,
    /// `null` bila siswa belum punya baris peserta; event dicocokkan lewat `student_id`.
    pub participant_id: Option<String>,
    pub name: String,
    pub username: String,
    pub nisn: Option<String>,
    pub class_id: String,
    /// Kode kelas.
    pub class_name: String,
    pub room_name: Option<String>,
    pub session_slot_name: Option<String>,
    /// `terjadwal` (belum masuk), `sudah_login`, `berlangsung`, `diblokir`, atau `selesai`.
    #[schema(value_type = String, example = "berlangsung")]
    pub status: &'static str,
    /// Sedang tersambung; `null` bila tidak diketahui (`presence_available` = `false`).
    pub online: Option<bool>,
    #[schema(format = DateTime)]
    pub started_at: Option<String>,
    #[schema(format = DateTime)]
    pub finished_at: Option<String>,
    /// Tenggat yang sama dengan layar siswa, hanya selama `berlangsung` atau `diblokir`.
    #[schema(format = DateTime)]
    pub deadline: Option<String>,
    /// Soal yang jawabannya tidak kosong.
    pub answered: u32,
    /// Soal bertanda ragu-ragu.
    pub doubtful: u32,
    pub question_count: u32,
    /// Strike sejak buka blokir terakhir.
    pub strikes: i64,
    pub focus_indicators: i64,
}

impl From<MonitoredParticipant> for MonitoredParticipantResponse {
    fn from(participant: MonitoredParticipant) -> Self {
        let entry = participant.entry;
        Self {
            student_id: entry.student.to_string(),
            participant_id: entry.participant.map(|id| id.to_string()),
            name: entry.name,
            username: entry.username,
            nisn: entry.nisn,
            class_id: entry.class_id.to_string(),
            class_name: entry.class_name,
            room_name: entry.room_name,
            session_slot_name: entry.session_slot_name,
            status: participant.status.as_str(),
            online: participant.online,
            started_at: entry.started_at.map(timestamp),
            finished_at: entry.finished_at.map(timestamp),
            deadline: participant.deadline.map(timestamp),
            answered: entry.answered,
            doubtful: entry.doubtful,
            question_count: entry.question_count,
            strikes: entry.strikes,
            focus_indicators: entry.focus_indicators,
        }
    }
}

/// Jumlah peserta per status setelah saringan `class_id` dan `q`, sebelum saringan `status`.
#[derive(Debug, Serialize, ToSchema)]
pub struct ParticipantSummaryResponse {
    pub total: usize,
    pub terjadwal: usize,
    pub sudah_login: usize,
    pub berlangsung: usize,
    pub diblokir: usize,
    pub selesai: usize,
}

impl From<StatusSummary> for ParticipantSummaryResponse {
    fn from(summary: StatusSummary) -> Self {
        Self {
            total: summary.total,
            terjadwal: summary.terjadwal,
            sudah_login: summary.sudah_login,
            berlangsung: summary.berlangsung,
            diblokir: summary.diblokir,
            selesai: summary.selesai,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ParticipantsResponse {
    /// Jam server; acuan sisa waktu terhadap `deadline`.
    #[schema(format = DateTime)]
    pub server_now: String,
    /// Batas strike tenant.
    pub strike_limit: i64,
    /// Preset pesan teguran sekolah (SET-06) untuk *Peringatkan*.
    pub warning_presets: Vec<String>,
    /// `false` bila status masuk siswa tidak diketahui; yang belum mulai tampil `terjadwal`.
    pub presence_available: bool,
    /// `false` bila pemanggil hanya mengawasi sebagian sesi atau ruang: `participants` dan
    /// `summary` berisi bagiannya saja.
    pub whole_exam: bool,
    pub summary: ParticipantSummaryResponse,
    /// Urut kelas lalu nama.
    pub participants: Vec<MonitoredParticipantResponse>,
}

impl From<ParticipantList> for ParticipantsResponse {
    fn from(list: ParticipantList) -> Self {
        Self {
            server_now: timestamp(list.now),
            strike_limit: list.strike_limit,
            warning_presets: list.warning_presets,
            presence_available: list.presence_available,
            whole_exam: list.whole_exam,
            summary: list.summary.into(),
            participants: list.participants.into_iter().map(Into::into).collect(),
        }
    }
}

/// Seluruh peserta satu ujian untuk Live Monitoring (PRC-01), tanpa paginasi (ADR-0025).
#[utoipa::path(
    get,
    path = "/api/v1/admin/exams/{id}/participants",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian."), ParticipantListQuery),
    responses(
        (status = 200, description = "Peserta terdaftar dan siapa pun yang sudah pernah mulai.", body = ParticipantsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exams:monitor` pada ujian ini, `not_found` (`exam`), `validation_failed` (`status`, `class_id`, `q`: `invalid`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_participants<E, M, L, A>(
    State(state): State<MonitoringState<E, M, L, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    QueryParams(query): QueryParams<ParticipantListQuery>,
) -> Result<Json<ParticipantsResponse>, ApiError>
where
    E: ExamStore,
    M: MonitoringStore,
    L: PresenceReader,
    A: Authorizer,
{
    // Yang bukan UUID tidak pernah ada.
    let exam = ExamId::from_uuid(Uuid::parse_str(&id).unwrap_or_default());
    let input = ListParticipantsInput {
        status: query.status,
        class_id: query.class_id,
        q: query.q,
    };
    let list = state
        .monitor
        .participants(&principal.actor(client.ip), exam, input)
        .await?;
    Ok(Json(list.into()))
}
