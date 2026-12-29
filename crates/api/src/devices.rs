//! F2-11.2: permintaan perangkat siswa dan *Keluarkan sesi lama* bagi pengawas (PRD PRC-09, PRC-12,
//! AUTH-04..07, 9; Q-158 opsi a, ADR-0022).

use std::sync::Arc;

use application::devices::{DecideInput, ListDeviceRequestsInput, ManageDevices};
use application::ports::authz::Authorizer;
use application::ports::devices::{Decided, DeviceRequestRow, DeviceRequestStore};
use application::ports::exams::ExamStore;
use application::ports::realtime::EventPublisher;
use application::ports::students::StudentSessions;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::{HeaderMap, StatusCode};
use domain::authz::catalog::perm::{DEVICES_DECIDE, STUDENTS_END_SESSION};
use domain::exam::ExamId;
use domain::student::StudentId;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{parse_limit, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, get, post};
use crate::student_import::idempotency_key;

/// Dependensi rute perangkat siswa.
pub struct DeviceState<E, D, X, P, A> {
    devices: Arc<ManageDevices<E, D, X, P, A>>,
    authenticator: Authenticator,
}

impl<E, D, X, P, A> Clone for DeviceState<E, D, X, P, A> {
    fn clone(&self) -> Self {
        Self {
            devices: Arc::clone(&self.devices),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<E, D, X, P, A> DeviceState<E, D, X, P, A> {
    pub fn new(devices: ManageDevices<E, D, X, P, A>, authenticator: Authenticator) -> Self {
        Self {
            devices: Arc::new(devices),
            authenticator,
        }
    }
}

impl<E, D, X, P, A> FromRef<DeviceState<E, D, X, P, A>> for Authenticator {
    fn from_ref(state: &DeviceState<E, D, X, P, A>) -> Self {
        state.authenticator.clone()
    }
}

pub fn routes<E, D, X, P, A>(state: DeviceState<E, D, X, P, A>) -> RouteTable
where
    E: ExamStore + 'static,
    D: DeviceRequestStore + 'static,
    X: StudentSessions + 'static,
    P: EventPublisher + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/exams/{id}/device-requests")
                .perm(DEVICES_DECIDE)
                .handler(list_device_requests::<E, D, X, P, A>),
        )
        .register(
            post("/api/v1/admin/exams/{id}/device-requests/decide")
                .perm(DEVICES_DECIDE)
                .handler(decide_device_requests::<E, D, X, P, A>),
        )
        .register(
            post("/api/v1/admin/students/{id}/end-session")
                .perm(STUDENTS_END_SESSION)
                .handler(end_student_session::<E, D, X, P, A>),
        )
        .with_state(state)
}

/// ID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn path_id(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_default()
}

/// Satu permintaan pindah perangkat atau reset login.
#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceRequestResponse {
    pub id: String,
    /// `device_change` (pindah perangkat saat ujian) atau `login_reset` (siswa minta reset login).
    #[schema(value_type = String, example = "device_change")]
    pub kind: &'static str,
    /// `pending`, `approved`, atau `rejected`. Izin yang sudah dipakai tetap `approved` dengan
    /// `used_at` terisi.
    #[schema(value_type = String, example = "pending")]
    pub status: &'static str,
    pub student_id: String,
    pub student_name: String,
    pub nisn: Option<String>,
    /// Kode kelas.
    pub class_name: String,
    /// Perangkat yang meminta izin.
    pub device_label: Option<String>,
    /// Perangkat yang sedang memegang akun.
    pub previous_device_label: Option<String>,
    pub ip: Option<String>,
    #[schema(format = DateTime)]
    pub requested_at: String,
    /// Menunggu lebih dari 15 menit; dilewati setujui massal.
    pub stale: bool,
    #[schema(format = DateTime)]
    pub decided_at: Option<String>,
    /// Nama staf yang memutuskan; username bila profilnya belum bernama.
    pub decided_by_name: Option<String>,
    /// Alasan penolakan.
    pub reason: Option<String>,
    /// Batas pemakaian izin: 15 menit sejak disetujui.
    #[schema(format = DateTime)]
    pub expires_at: Option<String>,
    #[schema(format = DateTime)]
    pub used_at: Option<String>,
}

impl From<DeviceRequestRow> for DeviceRequestResponse {
    fn from(row: DeviceRequestRow) -> Self {
        Self {
            id: row.id.to_string(),
            kind: row.kind.as_str(),
            status: row.status.as_str(),
            student_id: row.student.to_string(),
            student_name: row.student_name,
            nisn: row.nisn,
            class_name: row.class_name,
            device_label: row.device_label,
            previous_device_label: row.previous_device_label,
            ip: row.ip,
            requested_at: timestamp(row.requested_at),
            stale: row.stale,
            decided_at: row.decided_at.map(timestamp),
            decided_by_name: row.decided_by_name,
            reason: row.reason,
            expires_at: row.expires_at.map(timestamp),
            used_at: row.used_at.map(timestamp),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceRequestsResponse {
    /// Yang menunggu lebih dulu, lalu urut waktu permintaan.
    pub items: Vec<DeviceRequestResponse>,
    /// `null` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
}

/// Saringan `GET /admin/exams/{id}/device-requests`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct DeviceRequestListQuery {
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
}

/// Body `POST /admin/exams/{id}/device-requests/decide`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct DecideDeviceRequestsRequest {
    /// Wajib, 1 s.d. 200 ID. ID ganda dihitung sekali.
    #[serde(default)]
    pub request_ids: Vec<String>,
    /// Wajib: `true` menyetujui, `false` menolak.
    #[serde(default)]
    pub approve: Option<bool>,
    /// Alasan penolakan untuk siswa, paling banyak 200 karakter setelah dipangkas. Hanya bila
    /// `approve` = `false`.
    #[serde(default)]
    pub reason: Option<String>,
}

/// Permintaan yang tidak diputuskan.
#[derive(Debug, Serialize, ToSchema)]
pub struct SkippedDeviceRequest {
    pub id: String,
    /// `not_found`, `not_pending` (sudah diputuskan), atau `stale` (menunggu lebih dari 15 menit
    /// dan disetujui bersama permintaan lain).
    #[schema(value_type = String, example = "not_pending")]
    pub reason: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DecideDeviceRequestsResponse {
    /// ID yang diputuskan.
    pub processed: Vec<String>,
    pub skipped: Vec<SkippedDeviceRequest>,
}

impl From<Decided> for DecideDeviceRequestsResponse {
    fn from(decided: Decided) -> Self {
        Self {
            processed: decided.processed.iter().map(ToString::to_string).collect(),
            skipped: decided
                .skipped
                .iter()
                .map(|(id, reason)| SkippedDeviceRequest {
                    id: id.to_string(),
                    reason: reason.as_str(),
                })
                .collect(),
        }
    }
}

/// Permintaan pindah perangkat dan reset login satu ujian (PRC-09).
#[utoipa::path(
    get,
    path = "/api/v1/admin/exams/{id}/device-requests",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian."), DeviceRequestListQuery),
    responses(
        (status = 200, description = "Satu halaman permintaan.", body = DeviceRequestsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `devices:decide` pada ujian ini, `not_found` (`exam`), `validation_failed` (`cursor`, `limit`: `invalid`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_device_requests<E, D, X, P, A>(
    State(state): State<DeviceState<E, D, X, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    QueryParams(query): QueryParams<DeviceRequestListQuery>,
) -> Result<Json<DeviceRequestsResponse>, ApiError>
where
    E: ExamStore,
    D: DeviceRequestStore,
    X: StudentSessions,
    P: EventPublisher,
    A: Authorizer,
{
    let input = ListDeviceRequestsInput {
        cursor: query.cursor,
        limit: parse_limit(query.limit.as_deref())?,
    };
    let exam = ExamId::from_uuid(path_id(&id));
    let page = state
        .devices
        .list(&principal.actor(client.ip), exam, input)
        .await?;
    Ok(Json(DeviceRequestsResponse {
        items: page.items.into_iter().map(Into::into).collect(),
        next_cursor: page.next_cursor,
    }))
}

/// Menyetujui atau menolak satu atau banyak permintaan (AUTH-04, AUTH-05, PRC-09). Izin berlaku 15
/// menit dan sekali pakai. Permintaan yang menunggu lebih dari 15 menit hanya bisa disetujui bila
/// dikirim sendirian.
#[utoipa::path(
    post,
    path = "/api/v1/admin/exams/{id}/device-requests/decide",
    tag = "exams",
    security(("bearer" = [])),
    params(
        ("id" = String, Path, description = "ID ujian."),
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan isi yang sama dalam 24 jam mengembalikan hasil pertama tanpa mengubah apa pun."),
    ),
    request_body = DecideDeviceRequestsRequest,
    responses(
        (status = 200, description = "Hasil per permintaan.", body = DecideDeviceRequestsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `devices:decide` pada ujian ini, `not_found` (`exam`), `validation_failed` (`request_ids`, `approve`, `Idempotency-Key`: `required` atau `invalid`; `reason`: `invalid`), `idempotency_conflict` bila kunci sudah dipakai untuk isi lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn decide_device_requests<E, D, X, P, A>(
    State(state): State<DeviceState<E, D, X, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<DecideDeviceRequestsRequest>,
) -> Result<Json<DecideDeviceRequestsResponse>, ApiError>
where
    E: ExamStore,
    D: DeviceRequestStore,
    X: StudentSessions,
    P: EventPublisher,
    A: Authorizer,
{
    let key = idempotency_key(&headers)?;
    let input = DecideInput {
        request_ids: body.request_ids,
        approve: body.approve,
        reason: body.reason,
    };
    let exam = ExamId::from_uuid(path_id(&id));
    let decided = state
        .devices
        .decide(&principal.actor(client.ip), exam, key, input)
        .await?;
    Ok(Json(decided.into()))
}

/// *Keluarkan sesi lama* (AUTH-07): semua perangkat siswa diputus dan ia dapat masuk dari perangkat
/// mana pun. Status ujiannya tidak berubah.
#[utoipa::path(
    post,
    path = "/api/v1/admin/students/{id}/end-session",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID siswa.")),
    responses(
        (status = 204, description = "Sesi siswa diakhiri, atau memang tidak ada."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `students:end_session`, `not_found` (`student`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn end_student_session<E, D, X, P, A>(
    State(state): State<DeviceState<E, D, X, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    E: ExamStore,
    D: DeviceRequestStore,
    X: StudentSessions,
    P: EventPublisher,
    A: Authorizer,
{
    let student = StudentId::from_uuid(path_id(&id));
    state
        .devices
        .end_session(&principal.actor(client.ip), student)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
