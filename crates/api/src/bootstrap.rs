//! `GET /api/v1/bootstrap` (publik): hasil resolusi host untuk frontend (BE §5.2, FE §4).
//! Tidak memuat data pribadi apa pun.

use application::ports::tenancy::TenantDirectory;
use application::tenancy::GetTenantProfile;
use axum::extract::State;
use axum::{Extension, Json};
use serde::Serialize;
use shared::error::AppError;
use utoipa::ToSchema;

use crate::error::ApiError;
use crate::routing::{RouteTable, get};
use crate::tenancy::{RequestContext, normalize_host};

/// State rute bootstrap: profil tenant dan host konsol platform (Q-107).
#[derive(Clone)]
pub struct BootstrapState<D> {
    profile: GetTenantProfile<D>,
    console_host: Option<String>,
}

/// Rute bootstrap. `console_host` = `PLATFORM_CONSOLE_HOST` (BE §4).
pub fn routes<D: TenantDirectory + Clone + 'static>(
    profile: GetTenantProfile<D>,
    console_host: &str,
) -> RouteTable {
    RouteTable::new()
        .register(get("/api/v1/bootstrap").public().handler(bootstrap::<D>))
        .with_state(BootstrapState {
            profile,
            console_host: normalize_host(console_host),
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    Tenant,
    Platform,
    Signup,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BootstrapResponse {
    pub kind: HostKind,
    /// Versi build backend.
    pub build_version: String,
    /// Hanya untuk `kind` = `tenant`.
    pub tenant: Option<TenantBootstrap>,
    /// Hanya untuk `kind` = `tenant`: host konsol platform (huruf kecil, tanpa port), asal yang
    /// sah untuk pesan serah token impersonasi (PLT-04, Q-107).
    pub console_host: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TenantBootstrap {
    pub name: String,
    /// Selalu `null` sampai logo ditambahkan SET-01/SET-07 (Q-033).
    pub logo_url: Option<String>,
    /// `Asia/Jakarta` | `Asia/Makassar` | `Asia/Jayapura`.
    pub timezone: String,
    /// `id` | `en`.
    pub default_language: String,
    /// `#rrggbb`; `null` = aksen bawaan.
    pub accent_color: Option<String>,
}

/// Hasil resolusi host (BE §5.2, FE §4).
#[utoipa::path(
    get,
    path = "/api/v1/bootstrap",
    tag = "bootstrap",
    responses(
        (status = 200, description = "Jenis host dan profil tenant.", body = BootstrapResponse),
        (status = "default", description = "Galat (BE §7.1).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn bootstrap<D: TenantDirectory>(
    State(state): State<BootstrapState<D>>,
    Extension(ctx): Extension<RequestContext>,
) -> Result<Json<BootstrapResponse>, ApiError> {
    let (kind, tenant) = match ctx {
        RequestContext::Platform => (HostKind::Platform, None),
        RequestContext::Signup => (HostKind::Signup, None),
        RequestContext::Tenant(ctx) => {
            let found = state
                .profile
                .execute(&ctx)
                .await
                .map_err(AppError::internal)?;
            let tenant = TenantBootstrap {
                name: found.name,
                logo_url: None,
                timezone: ctx.timezone.as_str().to_owned(),
                default_language: found.default_language,
                accent_color: found.accent_color,
            };
            (HostKind::Tenant, Some(tenant))
        }
    };
    let console_host = tenant.as_ref().and(state.console_host);
    Ok(Json(BootstrapResponse {
        kind,
        build_version: env!("CARGO_PKG_VERSION").to_owned(),
        tenant,
        console_host,
    }))
}
