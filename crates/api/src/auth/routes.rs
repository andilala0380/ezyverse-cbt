//! `POST /api/v1/auth/{login,refresh,logout}`, rute sesi di [`super::session`], dan extractor
//! [`Principal`] (BE §8.1, §8.3, §9.4; PRD 9, AUTH-01, 02, 09). Rute didaftarkan langsung sampai
//! registri `.public()` / `.perm()` (F0-15).

use std::sync::Arc;
use std::time::Duration;

use application::identity::{
    Login, LoginCmd, NewSessionSecrets, PresentedRefresh, RevocationNotice, RotatedRefresh,
    Sessions,
};
use application::ports::authz::{Authorizer, SessionRoleStore};
use application::ports::identity::{
    Account, IdentityProvider, LoginLogs, LoginRateLimiter, RevocationCache, SessionRegistry,
    SessionStore,
};
use application::ports::realtime::EventPublisher;
use axum::extract::{FromRequestParts, State};
use axum::http::header::SET_COOKIE;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use shared::error::{AppError, UnauthorizedCode};
use utoipa::ToSchema;
use uuid::Uuid;

use super::client::Client;
use super::cookie;
use super::jwt::{Issued, TokenFault, Tokens, bearer_token, now};
use super::session::{self, SessionAccess};
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::tenancy::RequestContext;

/// Extractor state handler autentikasi.
pub(crate) type AuthExtract<I, L, S, R, G, P, Z, A> = State<AuthState<I, L, S, R, G, P, Z, A>>;

/// Dependensi rute autentikasi.
pub struct AuthState<I, L, S, R, G, P, Z, A> {
    login: Login<I, L, S, G, R, P>,
    sessions: Sessions<S, R, G>,
    tokens: Arc<Tokens>,
    /// Peran sesi dan `/auth/me` (F0-16).
    pub(crate) access: Arc<SessionAccess<Z, A>>,
}

impl<I: Clone, L: Clone, S: Clone, R: Clone, G: Clone, P: Clone, Z, A> Clone
    for AuthState<I, L, S, R, G, P, Z, A>
{
    fn clone(&self) -> Self {
        Self {
            login: self.login.clone(),
            sessions: self.sessions.clone(),
            tokens: Arc::clone(&self.tokens),
            access: Arc::clone(&self.access),
        }
    }
}

impl<I, L, S, R, G, P, Z, A> AuthState<I, L, S, R, G, P, Z, A>
where
    I: IdentityProvider,
    L: LoginRateLimiter,
    S: SessionStore + LoginLogs + Clone,
    R: RevocationCache + Clone,
    G: SessionRegistry + Clone,
    P: EventPublisher,
    Z: SessionRoleStore + Clone,
    A: Authorizer,
{
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        identity: I,
        limiter: L,
        sessions: S,
        revocations: R,
        registry: G,
        publisher: P,
        tokens: Arc<Tokens>,
        session_roles: Z,
        authorizer: A,
    ) -> Self {
        let notice = RevocationNotice::new(revocations.clone(), publisher, tokens.access_ttl());
        Self {
            login: Login::new(
                identity,
                limiter,
                sessions.clone(),
                registry.clone(),
                notice,
            ),
            sessions: Sessions::new(sessions, revocations, registry),
            tokens,
            access: Arc::new(SessionAccess::new(session_roles, authorizer)),
        }
    }
}

/// Rute `/api/v1/auth/*`.
pub fn routes<I, L, S, R, G, P, Z, A>(auth: AuthState<I, L, S, R, G, P, Z, A>) -> Router
where
    I: IdentityProvider + Clone + 'static,
    L: LoginRateLimiter + Clone + 'static,
    S: SessionStore + LoginLogs + Clone + 'static,
    R: RevocationCache + Clone + 'static,
    G: SessionRegistry + Clone + 'static,
    P: EventPublisher + Clone + 'static,
    Z: SessionRoleStore + Clone + 'static,
    A: Authorizer + 'static,
{
    Router::new()
        // Publik (F0-15: `.public()`).
        .route("/api/v1/auth/login", post(login::<I, L, S, R, G, P, Z, A>))
        .route(
            "/api/v1/auth/refresh",
            post(refresh::<I, L, S, R, G, P, Z, A>),
        )
        // Hanya butuh `Principal`, tanpa izin (F0-15).
        .route(
            "/api/v1/auth/logout",
            post(logout::<I, L, S, R, G, P, Z, A>),
        )
        .route(
            "/api/v1/auth/session/roles",
            get(session::get_roles::<I, L, S, R, G, P, Z, A>)
                .put(session::put_roles::<I, L, S, R, G, P, Z, A>),
        )
        .route(
            "/api/v1/auth/me",
            get(session::me::<I, L, S, R, G, P, Z, A>),
        )
        .with_state(auth)
}

/// Body `POST /auth/login` (PRD 9, Q-036). Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    /// ID acak per browser (FE §8).
    pub device_id: Option<String>,
    /// Misalnya "Chrome · Android".
    pub device_label: Option<String>,
    /// Dipakai di F2-11 (PRD AUTH-05, Q-041).
    pub request_reset: bool,
    /// Dipakai di F2-11 (PRD AUTH-06, Q-041).
    pub auto_retry: bool,
}

/// Respons login dan refresh (Q-036). Refresh token hanya di cookie.
#[derive(Debug, Serialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    /// Selalu `Bearer`.
    pub token_type: &'static str,
    /// Umur access token dalam detik.
    pub expires_in: u64,
    pub user: UserResponse,
    /// Ada peran yang tidak aktif karena DSD dan belum dipilih; klien menampilkan pengalih
    /// *Bertindak sebagai* (BE §9.4, FE §9).
    pub role_switch_required: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UserResponse {
    pub id: String,
    pub username: String,
    /// Kode peran `users.role` (Q-037).
    pub role: &'static str,
}

/// Pengguna terautentikasi dari access token yang sah dan sesinya belum dicabut (BE §8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Principal {
    pub tenant: TenantId,
    pub user: UserId,
    pub session: SessionId,
    /// Detik Unix kedaluwarsa access token.
    pub expires_at: u64,
}

fn unauthorized(code: UnauthorizedCode) -> ApiError {
    AppError::Unauthorized { code }.into()
}

fn internal(err: impl std::error::Error + Send + Sync + 'static) -> ApiError {
    AppError::internal(err).into()
}

/// Rute autentikasi hanya ada di host tenant; host platform (F0-18) dan pendaftaran dijawab 404.
fn tenant_of(ctx: RequestContext) -> Result<TenantId, ApiError> {
    match ctx {
        RequestContext::Tenant(ctx) => Ok(ctx.tenant_id),
        RequestContext::Platform | RequestContext::Signup => {
            Err(AppError::not_found("host").into())
        }
    }
}

/// Access token + cookie refresh untuk akun yang baru login atau refresh.
fn issue(
    tokens: &Tokens,
    tenant: TenantId,
    session: SessionId,
    account: &Account,
    refresh: &Issued,
    role_switch_required: bool,
) -> Result<Response, ApiError> {
    let access = tokens
        .access(tenant, account.id, session)
        .map_err(internal)?;
    let body = TokenResponse {
        access_token: access.token,
        token_type: "Bearer",
        expires_in: access.expires_in,
        user: UserResponse {
            id: account.id.to_string(),
            username: account.username.clone(),
            role: account.role.as_str(),
        },
        role_switch_required,
    };
    let cookie = cookie::set(&refresh.token, tokens.refresh_ttl())
        .ok_or_else(|| ApiError::from(AppError::internal("cookie refresh tidak valid")))?;
    Ok(([(SET_COOKIE, cookie)], Json(body)).into_response())
}

/// Login (PRD 9, BE §8.1). Refresh token dikirim di cookie `HttpOnly` (BE §8.3).
#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Access token; refresh token di header `Set-Cookie`.", body = TokenResponse),
        (status = "default", description = "Galat (BE §7.1).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn login<I, L, S, R, G, P, Z, A>(
    State(auth): AuthExtract<I, L, S, R, G, P, Z, A>,
    Extension(ctx): Extension<RequestContext>,
    Client(client): Client,
    JsonBody(body): JsonBody<LoginRequest>,
) -> Result<Response, ApiError>
where
    I: IdentityProvider,
    L: LoginRateLimiter,
    S: SessionStore + LoginLogs,
    R: RevocationCache,
    G: SessionRegistry,
    P: EventPublisher,
    Z: SessionRoleStore,
{
    let tenant = tenant_of(ctx)?;
    let session = SessionId::from_uuid(Uuid::now_v7());
    let tokens = &auth.tokens;
    let (account, refresh) = auth
        .login
        .execute(
            tenant,
            LoginCmd {
                username: body.username,
                password: body.password,
                device_id: body.device_id,
                device_label: body.device_label,
                client,
            },
            |account| {
                let refresh = tokens
                    .refresh(tenant, account.id, session)
                    .map_err(AppError::internal)?;
                let secrets = NewSessionSecrets {
                    id: session,
                    refresh_hash: tokens
                        .refresh_hash(&refresh.token)
                        .map_err(AppError::internal)?,
                    ttl: tokens.refresh_ttl(),
                };
                Ok((secrets, refresh))
            },
        )
        .await?;
    let roles = auth
        .access
        .roles
        .execute(tenant, account.id, session)
        .await?;
    issue(
        tokens,
        tenant,
        session,
        &account,
        &refresh,
        roles.role_switch_required,
    )
}

/// Rotasi refresh token dari cookie (BE §8.3).
#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    tag = "auth",
    responses(
        (status = 200, description = "Access token baru; refresh token baru di header `Set-Cookie`.", body = TokenResponse),
        (status = "default", description = "Galat (BE §7.1).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn refresh<I, L, S, R, G, P, Z, A>(
    State(auth): AuthExtract<I, L, S, R, G, P, Z, A>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ApiError>
where
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
    Z: SessionRoleStore,
{
    let tenant = tenant_of(ctx)?;
    let presented =
        cookie::read(&headers).ok_or_else(|| unauthorized(UnauthorizedCode::TokenExpired))?;
    let claims = auth
        .tokens
        .read_refresh(&presented)
        .map_err(|_| unauthorized(UnauthorizedCode::TokenExpired))?;
    if claims.tenant != Some(tenant) {
        return Err(unauthorized(UnauthorizedCode::TenantMismatch));
    }
    let next = auth
        .tokens
        .refresh(tenant, claims.user, claims.session)
        .map_err(internal)?;
    let account = auth
        .sessions
        .refresh(
            tenant,
            PresentedRefresh {
                session: claims.session,
                hash: auth.tokens.refresh_hash(&presented).map_err(internal)?,
            },
            RotatedRefresh {
                hash: auth.tokens.refresh_hash(&next.token).map_err(internal)?,
                ttl: auth.tokens.refresh_ttl(),
            },
            auth.tokens.access_ttl(),
        )
        .await?;
    let roles = auth
        .access
        .roles
        .execute(tenant, claims.user, claims.session)
        .await?;
    issue(
        &auth.tokens,
        tenant,
        claims.session,
        &account,
        &next,
        roles.role_switch_required,
    )
}

/// Logout: mencabut sesi dan menghapus cookie refresh (BE §8.3).
#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    tag = "auth",
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Sesi dicabut."),
        (status = "default", description = "Galat (BE §7.1).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn logout<I, L, S, R, G, P, Z, A>(
    State(auth): AuthExtract<I, L, S, R, G, P, Z, A>,
    principal: Principal,
) -> Result<Response, ApiError>
where
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
{
    let remaining = Duration::from_secs(principal.expires_at.saturating_sub(now()));
    auth.sessions
        .logout(
            principal.tenant,
            principal.user,
            principal.session,
            remaining,
        )
        .await?;
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie::clear())]).into_response())
}

impl<I, L, S, R, G, P, Z, A> FromRequestParts<AuthState<I, L, S, R, G, P, Z, A>> for Principal
where
    I: Send + Sync,
    L: Send + Sync,
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
    P: Send + Sync,
    Z: Send + Sync,
    A: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        auth: &AuthState<I, L, S, R, G, P, Z, A>,
    ) -> Result<Self, Self::Rejection> {
        let ctx = parts
            .extensions
            .get::<RequestContext>()
            .copied()
            .ok_or_else(|| AppError::internal("resolve_tenant tidak terpasang"))?;
        let tenant = tenant_of(ctx)?;
        // Tanpa token, token tidak sah, atau kedaluwarsa: klien menjalankan refresh (FE §7.1).
        let claims = bearer_token(&parts.headers)
            .ok_or(TokenFault::Invalid)
            .and_then(|token| auth.tokens.read_access(token))
            .map_err(|_| unauthorized(UnauthorizedCode::TokenExpired))?;
        if claims.tenant != Some(tenant) {
            return Err(unauthorized(UnauthorizedCode::TenantMismatch));
        }
        auth.sessions.ensure_active(tenant, claims.session).await?;
        Ok(Self {
            tenant,
            user: claims.user,
            session: claims.session,
            expires_at: claims.expires_at,
        })
    }
}
