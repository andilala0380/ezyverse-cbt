//! Laporan Pelanggaran per ujian (PRD AUD-01, 9; Q-175 opsi a) dan ekspor Excel-nya (Q-176 opsi a).

use std::sync::Arc;

use application::ports::audit::AuditLog;
use application::ports::authz::Authorizer;
use application::ports::exams::ExamStore;
use application::ports::sheets::SheetWriter;
use application::ports::violation_report::{
    Mark, TimelineActor, TimelineDetail, TimelineEntry, TimelineStudent, ViolationReportStore,
};
use application::violation_report::export::{ExportInput, ExportViolationReport};
use application::violation_report::{ReadViolationReport, TimelineInput};
use axum::extract::{FromRef, Path, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use domain::authz::catalog::perm::{EXPORTS_CREATE, VIOLATIONS_VIEW};
use domain::exam::ExamId;
use domain::violation_report::TimelineKind;
use serde::{Deserialize, Serialize};
use shared::error::AppError;
use shared::pagination::Page;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::timestamp;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, get, post};
use crate::tenancy::RequestContext;

/// Dependensi rute Laporan Pelanggaran.
pub struct ViolationReportState<E, R, A, W, L> {
    report: Arc<ReadViolationReport<E, R, A>>,
    export: Arc<ExportViolationReport<E, R, A, W, L>>,
    authenticator: Authenticator,
}

impl<E, R, A, W, L> Clone for ViolationReportState<E, R, A, W, L> {
    fn clone(&self) -> Self {
        Self {
            report: Arc::clone(&self.report),
            export: Arc::clone(&self.export),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<E, R, A, W, L> ViolationReportState<E, R, A, W, L> {
    pub fn new(
        report: ReadViolationReport<E, R, A>,
        export: ExportViolationReport<E, R, A, W, L>,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            report: Arc::new(report),
            export: Arc::new(export),
            authenticator,
        }
    }
}

impl<E, R, A, W, L> FromRef<ViolationReportState<E, R, A, W, L>> for Authenticator {
    fn from_ref(state: &ViolationReportState<E, R, A, W, L>) -> Self {
        state.authenticator.clone()
    }
}

pub fn routes<E, R, A, W, L>(state: ViolationReportState<E, R, A, W, L>) -> RouteTable
where
    E: ExamStore + 'static,
    R: ViolationReportStore + 'static,
    A: Authorizer + 'static,
    W: SheetWriter + 'static,
    L: AuditLog + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/exams/{id}/violations")
                .perm(VIOLATIONS_VIEW)
                .handler(list_violations::<E, R, A, W, L>),
        )
        .register(
            get("/api/v1/admin/exams/{id}/focus-indicators")
                .perm(VIOLATIONS_VIEW)
                .handler(list_focus_indicators::<E, R, A, W, L>),
        )
        .register(
            post("/api/v1/admin/exams/{id}/violations/export")
                .perm(EXPORTS_CREATE)
                .handler(export_violations::<E, R, A, W, L>),
        )
        .with_state(state)
}

/// Saringan `GET /admin/exams/{id}/violations`; semuanya opsional.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct TimelineListQuery {
    /// Satu jenis atau lebih, dipisah koma: `violation`, `focus_indicator`, `warning`,
    /// `force_submit`, `time_extension`, `device_request`. Bawaan: semuanya.
    pub kind: Option<String>,
    /// Tambahan waktu satu sesi ikut bila kelas ini punya peserta di sesi itu.
    pub class_id: Option<String>,
    /// Tambahan waktu satu sesi ikut bila siswa ini peserta di sesi itu.
    pub student_id: Option<String>,
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1–200, bawaan 50.
    pub limit: Option<u32>,
}

/// Saringan `GET /admin/exams/{id}/focus-indicators`; semuanya opsional.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct FocusIndicatorListQuery {
    pub class_id: Option<String>,
    pub student_id: Option<String>,
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1–200, bawaan 50.
    pub limit: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineStudentResponse {
    pub id: String,
    pub name: String,
    pub nisn: Option<String>,
    pub class_name: String,
}

impl From<TimelineStudent> for TimelineStudentResponse {
    fn from(student: TimelineStudent) -> Self {
        Self {
            id: student.id.to_string(),
            name: student.name,
            nisn: student.nisn,
            class_name: student.class_name,
        }
    }
}

/// Pelaku selain siswanya sendiri.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TimelineActorResponse {
    Staff {
        /// Nama staf; username bila profilnya belum bernama.
        name: String,
    },
    System,
}

impl From<TimelineActor> for TimelineActorResponse {
    fn from(actor: TimelineActor) -> Self {
        match actor {
            TimelineActor::Staff { name } => Self::Staff { name },
            TimelineActor::System => Self::System,
        }
    }
}

/// Kapan dan oleh staf siapa sebuah pelanggaran ditandai.
#[derive(Debug, Serialize, ToSchema)]
pub struct ViolationMarkResponse {
    /// RFC 3339, UTC.
    pub at: String,
    pub by_name: String,
}

impl From<Mark> for ViolationMarkResponse {
    fn from(mark: Mark) -> Self {
        Self {
            at: timestamp(mark.at),
            by_name: mark.by_name,
        }
    }
}

/// Jenis dan isi kejadian.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum TimelineContent {
    /// Pelanggaran siswa.
    Violation {
        /// `fullscreen_exit`, `tab_hidden`, atau `window_blur`.
        r#type: &'static str,
        /// Waktu perangkat siswa.
        occurred_at: String,
        /// *Buka Blokir* atas pelanggaran penyebab blokir.
        unblocked: Option<ViolationMarkResponse>,
        /// *Buka Kembali* sesudah pelanggaran ini.
        resolved: Option<ViolationMarkResponse>,
    },
    /// Indikasi fokus; bukan strike.
    FocusIndicator {
        /// `focus_api_spoofed`, `focus_lost_without_blur`, atau `render_stalled`.
        r#type: &'static str,
        /// Waktu perangkat siswa.
        occurred_at: String,
    },
    /// Teguran pengawas.
    Warning {
        message: String,
        /// Siswa menekan *Saya Mengerti*.
        acknowledged_at: Option<String>,
    },
    /// Paksa kumpul oleh staf atau sistem.
    ForceSubmit {
        /// `berlangsung` atau `diblokir`.
        previous_status: &'static str,
        /// `time_over`; hanya bila oleh sistem.
        reason: Option<String>,
    },
    /// Tambahan waktu.
    TimeExtension {
        minutes: i32,
        reason: Option<String>,
        /// Terisi bila tambahannya untuk semua peserta sesi itu; `student` kosong.
        session_slot_name: Option<String>,
    },
    /// Permintaan pindah perangkat atau reset login.
    DeviceRequest {
        /// `device_change` atau `login_reset`.
        kind: &'static str,
        /// `pending`, `approved`, atau `rejected`.
        status: &'static str,
        device_label: Option<String>,
        previous_device_label: Option<String>,
        /// Alasan penolakan.
        reason: Option<String>,
        decided_at: Option<String>,
        /// Izinnya dipakai: siswa sudah pindah perangkat.
        used_at: Option<String>,
    },
}

impl From<TimelineDetail> for TimelineContent {
    fn from(detail: TimelineDetail) -> Self {
        match detail {
            TimelineDetail::Violation {
                kind,
                occurred_at,
                unblocked,
                resolved,
            } => Self::Violation {
                r#type: kind.as_str(),
                occurred_at: timestamp(occurred_at),
                unblocked: unblocked.map(Into::into),
                resolved: resolved.map(Into::into),
            },
            TimelineDetail::FocusIndicator { kind, occurred_at } => Self::FocusIndicator {
                r#type: kind.as_str(),
                occurred_at: timestamp(occurred_at),
            },
            TimelineDetail::Warning {
                message,
                acknowledged_at,
            } => Self::Warning {
                message,
                acknowledged_at: acknowledged_at.map(timestamp),
            },
            TimelineDetail::ForceSubmit {
                previous_status,
                reason,
            } => Self::ForceSubmit {
                previous_status: previous_status.as_str(),
                reason,
            },
            TimelineDetail::TimeExtension {
                minutes,
                reason,
                session_slot_name,
            } => Self::TimeExtension {
                minutes,
                reason,
                session_slot_name,
            },
            TimelineDetail::DeviceRequest {
                kind,
                status,
                device_label,
                previous_device_label,
                reason,
                decided_at,
                used_at,
            } => Self::DeviceRequest {
                kind: kind.as_str(),
                status: status.as_str(),
                device_label,
                previous_device_label,
                reason,
                decided_at: decided_at.map(timestamp),
                used_at: used_at.map(timestamp),
            },
        }
    }
}

/// Satu kejadian di linimasa.
#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineEntryResponse {
    pub id: String,
    /// Waktu server, RFC 3339, UTC; kunci urutnya.
    pub at: String,
    /// `null` untuk tambahan waktu satu sesi.
    pub student: Option<TimelineStudentResponse>,
    /// `null` bila kejadiannya dari siswa atau permintaannya belum diputuskan.
    pub actor: Option<TimelineActorResponse>,
    #[serde(flatten)]
    pub content: TimelineContent,
}

impl From<TimelineEntry> for TimelineEntryResponse {
    fn from(entry: TimelineEntry) -> Self {
        Self {
            id: entry.id.to_string(),
            at: timestamp(entry.at),
            student: entry.student.map(Into::into),
            actor: entry.actor.map(Into::into),
            content: entry.detail.into(),
        }
    }
}

/// Satu halaman linimasa, terlama lebih dulu.
#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineResponse {
    pub items: Vec<TimelineEntryResponse>,
    /// `null` di halaman terakhir.
    pub next_cursor: Option<String>,
}

impl From<Page<TimelineEntry>> for TimelineResponse {
    fn from(page: Page<TimelineEntry>) -> Self {
        Self {
            items: page.items.into_iter().map(Into::into).collect(),
            next_cursor: page.next_cursor,
        }
    }
}

/// Yang bukan UUID tidak pernah ada.
fn exam_id(id: &str) -> ExamId {
    ExamId::from_uuid(Uuid::parse_str(id).unwrap_or_default())
}

/// Linimasa pelanggaran, indikasi fokus, teguran, paksa kumpul, tambahan waktu, dan permintaan
/// perangkat satu ujian (AUD-01).
#[utoipa::path(
    get,
    path = "/api/v1/admin/exams/{id}/violations",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian."), TimelineListQuery),
    responses(
        (status = 200, description = "Kejadian yang lolos saringan, terlama lebih dulu.", body = TimelineResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `violations:view` pada ujian ini, `not_found` (`exam`), `validation_failed` (`kind`, `class_id`, `student_id`, `cursor`, `limit`: `invalid`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_violations<E, R, A, W, L>(
    State(state): State<ViolationReportState<E, R, A, W, L>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    QueryParams(query): QueryParams<TimelineListQuery>,
) -> Result<Json<TimelineResponse>, ApiError>
where
    E: ExamStore,
    R: ViolationReportStore,
    A: Authorizer,
{
    let input = TimelineInput {
        kind: query.kind,
        class_id: query.class_id,
        student_id: query.student_id,
        cursor: query.cursor,
        limit: query.limit,
    };
    let page = state
        .report
        .timeline(&principal.actor(client.ip), exam_id(&id), input)
        .await?;
    Ok(Json(page.into()))
}

/// Linimasa yang sama, hanya indikasi fokusnya.
#[utoipa::path(
    get,
    path = "/api/v1/admin/exams/{id}/focus-indicators",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian."), FocusIndicatorListQuery),
    responses(
        (status = 200, description = "Indikasi fokus yang lolos saringan, terlama lebih dulu; `kind` selalu `focus_indicator`.", body = TimelineResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `violations:view` pada ujian ini, `not_found` (`exam`), `validation_failed` (`class_id`, `student_id`, `cursor`, `limit`: `invalid`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_focus_indicators<E, R, A, W, L>(
    State(state): State<ViolationReportState<E, R, A, W, L>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    QueryParams(query): QueryParams<FocusIndicatorListQuery>,
) -> Result<Json<TimelineResponse>, ApiError>
where
    E: ExamStore,
    R: ViolationReportStore,
    A: Authorizer,
{
    let input = TimelineInput {
        kind: Some(TimelineKind::FocusIndicator.as_str().to_owned()),
        class_id: query.class_id,
        student_id: query.student_id,
        cursor: query.cursor,
        limit: query.limit,
    };
    let page = state
        .report
        .timeline(&principal.actor(client.ip), exam_id(&id), input)
        .await?;
    Ok(Json(page.into()))
}

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Saringan `POST /admin/exams/{id}/violations/export`, sama dengan saringan daftarnya; semuanya
/// opsional.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct ExportViolationsRequest {
    /// Satu jenis atau lebih, dipisah koma. Bawaan: semuanya.
    pub kind: Option<String>,
    pub class_id: Option<String>,
    pub student_id: Option<String>,
}

/// Seluruh linimasa yang lolos saringan sebagai berkas Excel satu lembar, dalam bahasa Indonesia dan
/// zona waktu sekolah (AUD-01). Setiap pemakaian dicatat di audit (AUD-02) dan ditolak saat
/// impersonasi (ABAC-04).
#[utoipa::path(
    post,
    path = "/api/v1/admin/exams/{id}/violations/export",
    tag = "exams",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID ujian.")),
    request_body = ExportViolationsRequest,
    responses(
        (status = 200, description = "Berkas `.xlsx`; namanya di `Content-Disposition`.", content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `exports:create` atau `violations:view` pada ujian ini, atau saat impersonasi; `not_found` (`exam`); `validation_failed` (`kind`, `class_id`, `student_id`: `invalid`; `kind`: `too_large` bila barisnya melebihi satu lembar Excel).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn export_violations<E, R, A, W, L>(
    State(state): State<ViolationReportState<E, R, A, W, L>>,
    principal: Principal,
    Client(client): Client,
    Extension(ctx): Extension<RequestContext>,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<ExportViolationsRequest>,
) -> Result<Response, ApiError>
where
    E: ExamStore,
    R: ViolationReportStore,
    A: Authorizer,
    W: SheetWriter,
    L: AuditLog,
{
    let RequestContext::Tenant(tenant) = ctx else {
        return Err(AppError::not_found("exam").into());
    };
    let input = ExportInput {
        kind: body.kind,
        class_id: body.class_id,
        student_id: body.student_id,
    };
    let report = state
        .export
        .execute(
            &principal.actor(client.ip),
            exam_id(&id),
            input,
            tenant.timezone,
            OffsetDateTime::now_utc(),
        )
        .await?;
    let name = format!("attachment; filename=\"{}\"", report.file_name);
    let headers = [(CONTENT_TYPE, XLSX.to_owned()), (CONTENT_DISPOSITION, name)];
    Ok((headers, report.bytes).into_response())
}
