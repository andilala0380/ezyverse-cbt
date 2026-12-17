//! Konsol platform di host `PLATFORM_CONSOLE_HOST` (PRD 3.2, 4; PLT-01, PLT-04; F0-18,
//! Q-099 s.d. Q-106).
//!
//! - [`PlatformConsole`]: login, refresh, logout, dan `/auth/me` pengguna platform di rute
//!   `/auth/*` yang sama dengan tenant (Q-099, Q-105), serta extractor [`PlatformPrincipal`].
//! - [`routes`]: `/api/v1/platform/*`, dideklarasikan `.platform(peran)` di registri (Q-100).

use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;

use application::platform::{
    Impersonate, Impersonation, PlatformActor, PlatformAuth, PlatformLoginCmd,
    PlatformSessionSecrets, PlatformTenants, ProvisionCmd, Provisioned, UpdateTenantCmd,
};
use application::ports::audit::{AuditLog, PlatformAuditLog};
use application::ports::platform::{
    Passwords, Plan, PlatformIdentity, PlatformUser, PlatformUserStore, Tenant, TenantKeys,
    TenantProvisioner, TenantRegistry,
};
use application::ports::tenancy::TenantHostCache;
use axum::Json;
use axum::extract::{FromRequestParts, Path, State};
use axum::http::header::SET_COOKIE;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use domain::platform::{PlatformRole, PlatformSessionId, PlatformUserId};
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use shared::error::{AppError, UnauthorizedCode};
use shared::pagination::Page;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{parse_limit, timestamp};
use crate::auth::client::Client;
use crate::auth::cookie;
use crate::auth::jwt::{Issued, TokenFault, Tokens, bearer_token};
use crate::auth::routes::{LoginRequest, TokenResponse, UserResponse};
use crate::auth::session::MeResponse;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, get, patch, post};

type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, AppError>> + Send + 'a>>;

fn unauthorized(code: UnauthorizedCode) -> ApiError {
    AppError::Unauthorized { code }.into()
}

/// Pengguna platform yang sesinya aktif (Q-099). Perannya dibaca dari `platform_users` setiap
/// request. Dipasang di extension oleh middleware registri di host konsol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformPrincipal {
    pub user: PlatformUserId,
    pub session: PlatformSessionId,
    pub username: String,
    pub role: PlatformRole,
}

impl<St: Send + Sync> FromRequestParts<St> for PlatformPrincipal {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &St) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or_else(|| AppError::internal("require_platform tidak terpasang").into())
    }
}

/// [`PlatformAuth`] tanpa parameter tipe, agar [`PlatformConsole`] bertipe konkret.
trait Accounts: Send + Sync {
    fn login<'a>(
        &'a self,
        tokens: &'a Tokens,
        cmd: PlatformLoginCmd,
    ) -> Pending<'a, (PlatformUser, PlatformSessionId, Issued)>;

    fn refresh<'a>(
        &'a self,
        session: PlatformSessionId,
        presented_hash: String,
        next_hash: String,
        tokens: &'a Tokens,
    ) -> Pending<'a, PlatformUser>;

    fn logout(&self, session: PlatformSessionId) -> Pending<'_, ()>;

    fn authenticate(&self, session: PlatformSessionId) -> Pending<'_, PlatformUser>;

    fn user(&self, id: PlatformUserId) -> Pending<'_, PlatformUser>;

    fn denied<'a>(
        &'a self,
        user: PlatformUserId,
        route: &'a str,
        required: PlatformRole,
        ip: Option<IpAddr>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}

impl<I, U, L> Accounts for PlatformAuth<I, U, L>
where
    I: PlatformIdentity,
    U: PlatformUserStore,
    L: PlatformAuditLog,
{
    fn login<'a>(
        &'a self,
        tokens: &'a Tokens,
        cmd: PlatformLoginCmd,
    ) -> Pending<'a, (PlatformUser, PlatformSessionId, Issued)> {
        Box::pin(async move {
            let (user, (session, refresh)) = PlatformAuth::login(self, cmd, |user| {
                let session = PlatformSessionId::from_uuid(Uuid::now_v7());
                let refresh = tokens
                    .platform_refresh(user.id, session)
                    .map_err(AppError::internal)?;
                let secrets = PlatformSessionSecrets {
                    id: session,
                    refresh_hash: tokens
                        .refresh_hash(&refresh.token)
                        .map_err(AppError::internal)?,
                    ttl: tokens.refresh_ttl(),
                };
                Ok((secrets, (session, refresh)))
            })
            .await?;
            Ok((user, session, refresh))
        })
    }

    fn refresh<'a>(
        &'a self,
        session: PlatformSessionId,
        presented_hash: String,
        next_hash: String,
        tokens: &'a Tokens,
    ) -> Pending<'a, PlatformUser> {
        Box::pin(async move {
            PlatformAuth::refresh(
                self,
                session,
                &presented_hash,
                &next_hash,
                tokens.refresh_ttl(),
            )
            .await
        })
    }

    fn logout(&self, session: PlatformSessionId) -> Pending<'_, ()> {
        Box::pin(PlatformAuth::logout(self, session))
    }

    fn authenticate(&self, session: PlatformSessionId) -> Pending<'_, PlatformUser> {
        Box::pin(PlatformAuth::authenticate(self, session))
    }

    fn user(&self, id: PlatformUserId) -> Pending<'_, PlatformUser> {
        Box::pin(PlatformAuth::user(self, id))
    }

    fn denied<'a>(
        &'a self,
        user: PlatformUserId,
        route: &'a str,
        required: PlatformRole,
        ip: Option<IpAddr>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.record_denied(user, route, required, ip))
    }
}

/// Autentikasi pengguna platform di rute `/auth/*` host konsol (Q-099, Q-105) dan di middleware
/// registri.
#[derive(Clone)]
pub struct PlatformConsole {
    accounts: Arc<dyn Accounts>,
    tokens: Arc<Tokens>,
}

fn platform_user_response(user: &PlatformUser) -> UserResponse {
    UserResponse {
        id: user.id.to_string(),
        username: user.username.clone(),
        role: user.role.as_str(),
    }
}

impl PlatformConsole {
    pub fn new<I, U, L>(auth: PlatformAuth<I, U, L>, tokens: Arc<Tokens>) -> Self
    where
        I: PlatformIdentity + 'static,
        U: PlatformUserStore + 'static,
        L: PlatformAuditLog + 'static,
    {
        Self {
            accounts: Arc::new(auth),
            tokens,
        }
    }

    /// Access token platform yang sah (tanpa `tid`) dan sesinya aktif.
    pub(crate) async fn principal(&self, parts: &Parts) -> Result<PlatformPrincipal, ApiError> {
        let claims = bearer_token(&parts.headers)
            .ok_or(TokenFault::Invalid)
            .and_then(|token| self.tokens.read_access(token))
            .map_err(|_| unauthorized(UnauthorizedCode::TokenExpired))?;
        if claims.tenant.is_some() || claims.impersonation.is_some() {
            return Err(unauthorized(UnauthorizedCode::TenantMismatch));
        }
        let session = PlatformSessionId::from_uuid(claims.session.as_uuid());
        let user = self.accounts.authenticate(session).await?;
        if user.id.as_uuid() != claims.user.as_uuid() {
            return Err(unauthorized(UnauthorizedCode::SessionRevoked));
        }
        Ok(PlatformPrincipal {
            user: user.id,
            session,
            username: user.username,
            role: user.role,
        })
    }

    /// Penolakan peran platform, dicatat di `platform_audit_logs` (Q-100).
    pub(crate) async fn denied(
        &self,
        who: &PlatformPrincipal,
        route: &str,
        required: PlatformRole,
        ip: Option<IpAddr>,
    ) {
        self.accounts.denied(who.user, route, required, ip).await;
    }

    fn issue(
        &self,
        user: &PlatformUser,
        session: PlatformSessionId,
        refresh: &Issued,
    ) -> Result<Response, ApiError> {
        let access = self
            .tokens
            .platform_access(user.id, session)
            .map_err(AppError::internal)?;
        let body = TokenResponse {
            access_token: access.token,
            token_type: "Bearer",
            expires_in: access.expires_in,
            user: platform_user_response(user),
            role_switch_required: false,
        };
        let cookie = cookie::set(&refresh.token, self.tokens.refresh_ttl())
            .ok_or_else(|| ApiError::from(AppError::internal("cookie refresh tidak valid")))?;
        Ok(([(SET_COOKIE, cookie)], Json(body)).into_response())
    }

    /// `POST /auth/login` di host konsol.
    pub(crate) async fn login(
        &self,
        body: LoginRequest,
        ip: Option<IpAddr>,
    ) -> Result<Response, ApiError> {
        let cmd = PlatformLoginCmd {
            username: body.username,
            password: body.password,
            ip,
        };
        let (user, session, refresh) = self.accounts.login(&self.tokens, cmd).await?;
        self.issue(&user, session, &refresh)
    }

    /// `POST /auth/refresh` di host konsol: hanya refresh token platform (tanpa `tid`).
    pub(crate) async fn refresh(&self, headers: &HeaderMap) -> Result<Response, ApiError> {
        let presented =
            cookie::read(headers).ok_or_else(|| unauthorized(UnauthorizedCode::TokenExpired))?;
        let claims = self
            .tokens
            .read_refresh(&presented)
            .map_err(|_| unauthorized(UnauthorizedCode::TokenExpired))?;
        if claims.tenant.is_some() {
            return Err(unauthorized(UnauthorizedCode::TenantMismatch));
        }
        let user = PlatformUserId::from_uuid(claims.user.as_uuid());
        let session = PlatformSessionId::from_uuid(claims.session.as_uuid());
        let next = self
            .tokens
            .platform_refresh(user, session)
            .map_err(AppError::internal)?;
        let presented_hash = self
            .tokens
            .refresh_hash(&presented)
            .map_err(AppError::internal)?;
        let next_hash = self
            .tokens
            .refresh_hash(&next.token)
            .map_err(AppError::internal)?;
        let user = self
            .accounts
            .refresh(session, presented_hash, next_hash, &self.tokens)
            .await?;
        self.issue(&user, session, &next)
    }

    /// `POST /auth/logout` di host konsol: mencabut `platform_sessions` (Q-105).
    pub(crate) async fn logout(&self, who: &PlatformPrincipal) -> Result<Response, ApiError> {
        self.accounts.logout(who.session).await?;
        Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie::clear())]).into_response())
    }

    /// `GET /auth/me` di host konsol: peran platform, tanpa peran dan izin tenant (Q-105).
    pub(crate) fn me(who: &PlatformPrincipal) -> MeResponse {
        MeResponse {
            user: UserResponse {
                id: who.user.to_string(),
                username: who.username.clone(),
                role: who.role.as_str(),
            },
            roles: Vec::new(),
            role_switch_required: false,
            permissions: Vec::new(),
            impersonation: None,
        }
    }

    /// Pengguna platform pelaku impersonasi, untuk `/auth/me` di host tenant (Q-105).
    pub(crate) async fn user(&self, id: PlatformUserId) -> Result<PlatformUser, ApiError> {
        Ok(self.accounts.user(id).await?)
    }
}

/// [`PlatformTenants`] dan [`Impersonate`] tanpa parameter tipe.
trait TenantAdmin: Send + Sync {
    fn plans(&self) -> Pending<'_, Vec<Plan>>;

    fn list<'a>(
        &'a self,
        status: Option<&'a str>,
        cursor: Option<&'a str>,
        limit: Option<u32>,
    ) -> Pending<'a, Page<Tenant>>;

    fn provision(&self, actor: PlatformActor, cmd: ProvisionCmd) -> Pending<'_, Provisioned>;

    fn update(
        &self,
        actor: PlatformActor,
        id: TenantId,
        cmd: UpdateTenantCmd,
    ) -> Pending<'_, Tenant>;

    fn impersonate<'a>(
        &'a self,
        actor: PlatformActor,
        id: TenantId,
        reason: &'a str,
    ) -> Pending<'a, Impersonation>;
}

struct Admin<T, M> {
    tenants: T,
    impersonate: M,
}

impl<R, X, K, W, C, L, R2, U, A> TenantAdmin
    for Admin<PlatformTenants<R, X, K, W, C, L>, Impersonate<R2, U, A>>
where
    R: TenantRegistry,
    X: TenantProvisioner,
    K: TenantKeys,
    W: Passwords,
    C: TenantHostCache,
    L: PlatformAuditLog,
    R2: TenantRegistry,
    U: PlatformUserStore,
    A: AuditLog,
{
    fn plans(&self) -> Pending<'_, Vec<Plan>> {
        Box::pin(self.tenants.plans())
    }

    fn list<'a>(
        &'a self,
        status: Option<&'a str>,
        cursor: Option<&'a str>,
        limit: Option<u32>,
    ) -> Pending<'a, Page<Tenant>> {
        Box::pin(self.tenants.list(status, cursor, limit))
    }

    fn provision(&self, actor: PlatformActor, cmd: ProvisionCmd) -> Pending<'_, Provisioned> {
        Box::pin(self.tenants.provision(actor, cmd))
    }

    fn update(
        &self,
        actor: PlatformActor,
        id: TenantId,
        cmd: UpdateTenantCmd,
    ) -> Pending<'_, Tenant> {
        Box::pin(self.tenants.update(actor, id, cmd))
    }

    fn impersonate<'a>(
        &'a self,
        actor: PlatformActor,
        id: TenantId,
        reason: &'a str,
    ) -> Pending<'a, Impersonation> {
        Box::pin(self.impersonate.execute(actor, id, reason))
    }
}

/// Dependensi rute `/api/v1/platform/*`.
#[derive(Clone)]
pub struct PlatformState {
    admin: Arc<dyn TenantAdmin>,
    tokens: Arc<Tokens>,
}

impl PlatformState {
    pub fn new<R, X, K, W, C, L, R2, U, A>(
        tenants: PlatformTenants<R, X, K, W, C, L>,
        impersonate: Impersonate<R2, U, A>,
        tokens: Arc<Tokens>,
    ) -> Self
    where
        R: TenantRegistry + 'static,
        X: TenantProvisioner + 'static,
        K: TenantKeys + 'static,
        W: Passwords + 'static,
        C: TenantHostCache + 'static,
        L: PlatformAuditLog + 'static,
        R2: TenantRegistry + 'static,
        U: PlatformUserStore + 'static,
        A: AuditLog + 'static,
    {
        Self {
            admin: Arc::new(Admin {
                tenants,
                impersonate,
            }),
            tokens,
        }
    }
}

/// Rute `/api/v1/platform/*` (PRD 9, Q-100, Q-106).
pub fn routes(state: PlatformState) -> RouteTable {
    RouteTable::new()
        .register(
            get("/api/v1/platform/plans")
                .platform(PlatformRole::SuperAdmin)
                .handler(list_plans),
        )
        .register(
            get("/api/v1/platform/tenants")
                .platform(PlatformRole::SuperAdmin)
                .handler(list_tenants),
        )
        .register(
            post("/api/v1/platform/tenants")
                .platform(PlatformRole::SuperAdmin)
                .handler(create_tenant),
        )
        .register(
            patch("/api/v1/platform/tenants/{id}")
                .platform(PlatformRole::SuperAdmin)
                .handler(update_tenant),
        )
        .register(
            post("/api/v1/platform/tenants/{id}/impersonate")
                .platform(PlatformRole::Support)
                .handler(impersonate),
        )
        .with_state(state)
}

fn actor(
    who: &PlatformPrincipal,
    client: &application::ports::identity::ClientInfo,
) -> PlatformActor {
    PlatformActor {
        user: who.user,
        ip: client.ip,
    }
}

fn tenant_id(raw: &str) -> Result<TenantId, ApiError> {
    Uuid::parse_str(raw)
        .map(TenantId::from_uuid)
        .map_err(|_| AppError::not_found("tenant").into())
}

/// Paket (PRD 4.5, Q-106). `null` pada batas berarti "sesuai kontrak".
#[derive(Debug, Serialize, ToSchema)]
pub struct PlanResponse {
    pub id: String,
    pub code: String,
    pub name: String,
    pub concurrent_participant_pct: Option<i16>,
    pub storage_bytes: Option<i64>,
    pub ai_platform_quota_monthly: Option<i32>,
    pub custom_domain_allowed: bool,
    pub dedicated_db_allowed: bool,
}

impl From<Plan> for PlanResponse {
    fn from(plan: Plan) -> Self {
        Self {
            id: plan.id.to_string(),
            code: plan.code,
            name: plan.name,
            concurrent_participant_pct: plan.concurrent_participant_pct,
            storage_bytes: plan.storage_bytes,
            ai_platform_quota_monthly: plan.ai_platform_quota_monthly,
            custom_domain_allowed: plan.custom_domain_allowed,
            dedicated_db_allowed: plan.dedicated_db_allowed,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlansResponse {
    pub items: Vec<PlanResponse>,
}

/// Satu tenant (PRD 4).
#[derive(Debug, Serialize, ToSchema)]
pub struct TenantResponse {
    pub id: String,
    pub slug: String,
    pub npsn: String,
    pub name: String,
    /// `trial`, `active`, `suspended`, atau `terminated`.
    pub status: &'static str,
    /// `Asia/Jakarta`, `Asia/Makassar`, atau `Asia/Jayapura`.
    pub timezone: &'static str,
    /// `sd`, `smp`, `sma`, atau `smk`.
    pub education_level: &'static str,
    pub plan_id: String,
    pub organization_id: Option<String>,
    /// Subdomain bawaan (PRD 4.3).
    pub default_host: Option<String>,
    /// RFC 3339.
    pub created_at: String,
}

impl From<Tenant> for TenantResponse {
    fn from(tenant: Tenant) -> Self {
        Self {
            id: tenant.id.to_string(),
            slug: tenant.slug.as_str().to_owned(),
            npsn: tenant.npsn.as_str().to_owned(),
            name: tenant.name,
            status: tenant.status.as_str(),
            timezone: tenant.timezone.as_str(),
            education_level: tenant.education_level.as_str(),
            plan_id: tenant.plan_id.to_string(),
            organization_id: tenant.organization_id.map(|id| id.to_string()),
            default_host: tenant.default_host,
            created_at: timestamp(tenant.created_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TenantsResponse {
    pub items: Vec<TenantResponse>,
    /// `None` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
}

/// Query `GET /platform/tenants`.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct TenantsQuery {
    /// Saring menurut status.
    pub status: Option<String>,
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1–200, bawaan 50.
    pub limit: Option<String>,
}

/// Body `POST /platform/tenants` (Q-102). Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct CreateTenantRequest {
    pub slug: String,
    pub npsn: String,
    pub name: String,
    pub timezone: String,
    pub education_level: String,
    pub plan_id: String,
    pub admin_username: String,
}

/// Admin pertama tenant baru. `password` hanya dikembalikan sekali di sini (Q-102).
#[derive(Debug, Serialize, ToSchema)]
pub struct FirstAdminResponse {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreateTenantResponse {
    pub tenant: TenantResponse,
    pub admin: FirstAdminResponse,
}

/// Body `PATCH /platform/tenants/{id}` (Q-104). Field yang tidak dikirim tidak diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdateTenantRequest {
    pub name: Option<String>,
    pub timezone: Option<String>,
    pub education_level: Option<String>,
    pub plan_id: Option<String>,
    pub status: Option<String>,
}

/// Body `POST /platform/tenants/{id}/impersonate` (PLT-04, Q-101).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct ImpersonateRequest {
    /// Wajib.
    pub reason: String,
}

/// Access token tenant untuk sesi impersonasi (Q-101); tanpa refresh token.
#[derive(Debug, Serialize, ToSchema)]
pub struct ImpersonateResponse {
    pub access_token: String,
    /// Selalu `Bearer`.
    pub token_type: &'static str,
    /// Detik sampai sesi berakhir.
    pub expires_in: u64,
    /// RFC 3339; tepat 60 menit setelah mulai.
    pub ends_at: String,
    pub tenant: TenantResponse,
}

/// Paket yang tersedia (Q-106).
#[utoipa::path(
    get,
    path = "/api/v1/platform/plans",
    tag = "platform",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Paket, urut kode.", body = PlansResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` selain Super Admin Platform.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_plans(
    State(state): State<PlatformState>,
) -> Result<Json<PlansResponse>, ApiError> {
    let plans = state.admin.plans().await?;
    Ok(Json(PlansResponse {
        items: plans.into_iter().map(PlanResponse::from).collect(),
    }))
}

/// Daftar tenant, terbaru dulu (PRD 9).
#[utoipa::path(
    get,
    path = "/api/v1/platform/tenants",
    tag = "platform",
    security(("bearer" = [])),
    params(TenantsQuery),
    responses(
        (status = 200, description = "Satu halaman tenant.", body = TenantsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden`, `validation_failed` (`status`, `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_tenants(
    State(state): State<PlatformState>,
    QueryParams(query): QueryParams<TenantsQuery>,
) -> Result<Json<TenantsResponse>, ApiError> {
    let limit = parse_limit(query.limit.as_deref())?;
    let page = state
        .admin
        .list(query.status.as_deref(), query.cursor.as_deref(), limit)
        .await?;
    Ok(Json(TenantsResponse {
        items: page.items.into_iter().map(TenantResponse::from).collect(),
        next_cursor: page.next_cursor,
    }))
}

/// Membuat tenant baru beserta admin pertamanya (PLT-01, Q-102).
#[utoipa::path(
    post,
    path = "/api/v1/platform/tenants",
    tag = "platform",
    security(("bearer" = [])),
    request_body = CreateTenantRequest,
    responses(
        (status = 201, description = "Tenant dibuat; password admin hanya ditampilkan sekali.", body = CreateTenantResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden`, `validation_failed` (`required`, `invalid`, `taken` untuk `slug` atau `npsn`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_tenant(
    State(state): State<PlatformState>,
    who: PlatformPrincipal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateTenantRequest>,
) -> Result<Response, ApiError> {
    let created = state
        .admin
        .provision(
            actor(&who, &client),
            ProvisionCmd {
                slug: body.slug,
                npsn: body.npsn,
                name: body.name,
                timezone: body.timezone,
                education_level: body.education_level,
                plan_id: body.plan_id,
                admin_username: body.admin_username,
            },
        )
        .await?;
    let body = CreateTenantResponse {
        tenant: created.tenant.into(),
        admin: FirstAdminResponse {
            username: created.admin_username,
            password: created.admin_password,
        },
    };
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

/// Mengubah tenant (Q-104). Setiap perubahan diaudit dan membersihkan cache host tenant.
#[utoipa::path(
    patch,
    path = "/api/v1/platform/tenants/{id}",
    tag = "platform",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID tenant.")),
    request_body = UpdateTenantRequest,
    responses(
        (status = 200, description = "Tenant setelah diubah.", body = TenantResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden`, `not_found`, `validation_failed`, `invalid_transition`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_tenant(
    State(state): State<PlatformState>,
    who: PlatformPrincipal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateTenantRequest>,
) -> Result<Json<TenantResponse>, ApiError> {
    let tenant = state
        .admin
        .update(
            actor(&who, &client),
            tenant_id(&id)?,
            UpdateTenantCmd {
                name: body.name,
                timezone: body.timezone,
                education_level: body.education_level,
                plan_id: body.plan_id,
                status: body.status,
            },
        )
        .await?;
    Ok(Json(tenant.into()))
}

/// Memulai impersonasi berizin (PLT-04, Q-101): alasan wajib, berakhir tepat 60 menit kemudian.
#[utoipa::path(
    post,
    path = "/api/v1/platform/tenants/{id}/impersonate",
    tag = "platform",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID tenant.")),
    request_body = ImpersonateRequest,
    responses(
        (status = 200, description = "Access token tenant untuk sesi impersonasi.", body = ImpersonateResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden`, `not_found`, `validation_failed` (`reason`: `required`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn impersonate(
    State(state): State<PlatformState>,
    who: PlatformPrincipal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<ImpersonateRequest>,
) -> Result<Json<ImpersonateResponse>, ApiError> {
    let started = state
        .admin
        .impersonate(actor(&who, &client), tenant_id(&id)?, &body.reason)
        .await?;
    let ends_at = u64::try_from(started.ends_at.unix_timestamp()).unwrap_or_default();
    let access = state
        .tokens
        .impersonation(started.tenant.id, who.user, started.id, ends_at)
        .map_err(AppError::internal)?;
    Ok(Json(ImpersonateResponse {
        access_token: access.token,
        token_type: "Bearer",
        expires_in: access.expires_in,
        ends_at: timestamp(started.ends_at),
        tenant: started.tenant.into(),
    }))
}

/// Akhir impersonasi untuk banner (PLT-04, Q-105).
#[derive(Debug, Serialize, ToSchema)]
pub struct ImpersonationResponse {
    /// RFC 3339.
    pub ends_at: String,
}

impl ImpersonationResponse {
    pub(crate) fn at(ends_at: OffsetDateTime) -> Self {
        Self {
            ends_at: timestamp(ends_at),
        }
    }
}
