//! F2-06.2, F2-09.4: pengaturan tenant (PRD PRC-11, 3.3, SET-02, 9; Q-172 opsi a; ADR-0037). Isinya
//! baru sakelar *Kumpulkan otomatis saat waktu habis* dan cakupan pengawas; F3-08 menambah pengaturan
//! lain di rute yang sama.

use std::sync::Arc;

use application::ports::authz::Authorizer;
use application::ports::auto_submit::{ExpiredExam, ExpiredExams};
use application::ports::realtime::EventPublisher;
use application::ports::settings::{SettingsChange, SettingsStore, TenantSettings};
use application::ports::tenancy::TenantHostCache;
use application::settings::ManageSettings;
use axum::Json;
use axum::extract::{FromRef, State};
use domain::authz::catalog::perm::{SETTINGS_SECURITY, SETTINGS_VIEW};
use domain::authz::policy::ProctorScope;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::access::invalid;
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, get, put};

/// Dependensi rute pengaturan.
pub struct SettingsState<S, E, C, P, A> {
    settings: Arc<ManageSettings<S, E, C, P, A>>,
    authenticator: Authenticator,
}

impl<S, E, C, P, A> Clone for SettingsState<S, E, C, P, A> {
    fn clone(&self) -> Self {
        Self {
            settings: Arc::clone(&self.settings),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, E, C, P, A> SettingsState<S, E, C, P, A> {
    pub fn new(settings: ManageSettings<S, E, C, P, A>, authenticator: Authenticator) -> Self {
        Self {
            settings: Arc::new(settings),
            authenticator,
        }
    }
}

impl<S, E, C, P, A> FromRef<SettingsState<S, E, C, P, A>> for Authenticator {
    fn from_ref(state: &SettingsState<S, E, C, P, A>) -> Self {
        state.authenticator.clone()
    }
}

pub fn routes<S, E, C, P, A>(state: SettingsState<S, E, C, P, A>) -> RouteTable
where
    S: SettingsStore + 'static,
    E: ExpiredExams + 'static,
    C: TenantHostCache + 'static,
    P: EventPublisher + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/settings")
                .perm(SETTINGS_VIEW)
                .handler(get_settings::<S, E, C, P, A>),
        )
        .register(
            // Semua field saat ini adalah pengaturan keamanan (SET-02).
            put("/api/v1/admin/settings")
                .perm(SETTINGS_SECURITY)
                .handler(update_settings::<S, E, C, P, A>),
        )
        .register(
            get("/api/v1/admin/settings/auto-submit-preview")
                .perm(SETTINGS_SECURITY)
                .handler(preview_auto_submit::<S, E, C, P, A>),
        )
        .with_state(state)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsResponse {
    /// Kumpulkan otomatis saat waktu habis: tiap menit, peserta yang lewat waktu lebih dari 2 menit
    /// dikumpulkan sistem.
    pub auto_submit_expired: bool,
    /// Ujian yang diawasi Pengawas dan Proktor bercakupan sekolah: `all_exams`, atau
    /// `assigned_only` (hanya ujian, sesi, atau ruang yang ditugaskan; ditegakkan sesuai mode
    /// ABAC-05).
    pub proctor_scope: &'static str,
}

impl From<TenantSettings> for SettingsResponse {
    fn from(settings: TenantSettings) -> Self {
        Self {
            auto_submit_expired: settings.auto_submit_expired,
            proctor_scope: settings.proctor_scope.as_str(),
        }
    }
}

/// Body `PUT /admin/settings`. Field yang tidak dikirim tidak diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct UpdateSettingsRequest {
    #[serde(default)]
    pub auto_submit_expired: Option<bool>,
    /// `all_exams` atau `assigned_only`.
    #[serde(default)]
    pub proctor_scope: Option<String>,
}

/// Ujian yang punya peserta lewat waktu.
#[derive(Debug, Serialize, ToSchema)]
pub struct AutoSubmitPreviewExam {
    pub exam_id: String,
    pub title: String,
    pub count: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AutoSubmitPreviewResponse {
    /// Jumlah `count` semua ujian.
    pub total: usize,
    pub exams: Vec<AutoSubmitPreviewExam>,
}

impl From<Vec<ExpiredExam>> for AutoSubmitPreviewResponse {
    fn from(expired: Vec<ExpiredExam>) -> Self {
        Self {
            total: expired.iter().map(|exam| exam.participants.len()).sum(),
            exams: expired
                .into_iter()
                .map(|exam| AutoSubmitPreviewExam {
                    exam_id: exam.exam.to_string(),
                    count: exam.participants.len(),
                    title: exam.title,
                })
                .collect(),
        }
    }
}

/// Pengaturan sekolah saat ini.
#[utoipa::path(
    get,
    path = "/api/v1/admin/settings",
    tag = "settings",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Pengaturan sekolah.", body = SettingsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:view`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_settings<S, E, C, P, A>(
    State(state): State<SettingsState<S, E, C, P, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<SettingsResponse>, ApiError>
where
    S: SettingsStore,
    E: ExpiredExams,
    C: TenantHostCache,
    P: EventPublisher,
    A: Authorizer,
{
    let settings = state.settings.get(&principal.actor(client.ip)).await?;
    Ok(Json(settings.into()))
}

/// Mengubah pengaturan keamanan (SET-02). Perubahannya masuk audit dengan nilai lama dan baru.
#[utoipa::path(
    put,
    path = "/api/v1/admin/settings",
    tag = "settings",
    security(("bearer" = [])),
    request_body = UpdateSettingsRequest,
    responses(
        (status = 200, description = "Pengaturan sesudah diubah.", body = SettingsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:security`, `tenant_suspended`, `validation_failed`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_settings<S, E, C, P, A>(
    State(state): State<SettingsState<S, E, C, P, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<UpdateSettingsRequest>,
) -> Result<Json<SettingsResponse>, ApiError>
where
    S: SettingsStore,
    E: ExpiredExams,
    C: TenantHostCache,
    P: EventPublisher,
    A: Authorizer,
{
    let change = SettingsChange {
        auto_submit_expired: body.auto_submit_expired,
        proctor_scope: body
            .proctor_scope
            .map(|scope| ProctorScope::parse(&scope).map_err(|_| invalid("proctor_scope")))
            .transpose()?,
    };
    let saved = state
        .settings
        .update(&principal.actor(client.ip), change)
        .await?;
    Ok(Json(saved.into()))
}

/// Peserta yang langsung dikumpulkan bila `auto_submit_expired` dinyalakan sekarang (PRC-11),
/// dihitung dengan cara yang sama dengan putaran pertama job. Tidak mengubah apa pun.
#[utoipa::path(
    get,
    path = "/api/v1/admin/settings/auto-submit-preview",
    tag = "settings",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Jumlah peserta per ujian; kosong bila tidak ada.", body = AutoSubmitPreviewResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `settings:security`, `tenant_suspended`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn preview_auto_submit<S, E, C, P, A>(
    State(state): State<SettingsState<S, E, C, P, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<AutoSubmitPreviewResponse>, ApiError>
where
    S: SettingsStore,
    E: ExpiredExams,
    C: TenantHostCache,
    P: EventPublisher,
    A: Authorizer,
{
    let expired = state
        .settings
        .auto_submit_preview(&principal.actor(client.ip))
        .await?;
    Ok(Json(expired.into()))
}
