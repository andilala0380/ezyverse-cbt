//! `GET`/`PUT /api/v1/auth/session/roles` dan `GET /api/v1/auth/me` (BE §9.4; PRD 3.3, 9; FE §9;
//! Q-071, Q-076, Q-077). Hanya butuh login; deklarasi rute menyusul registri F0-15.

use application::ports::authz::{Authorizer, SessionRole, SessionRoleStore, SessionRoles};
use application::ports::identity::{RevocationCache, SessionRegistry, SessionStore};
use application::ports::realtime::EventPublisher;
use application::session_roles::{CurrentUser, GetSessionRoles, Me, SetSessionRoles};
use axum::Json;
use axum::extract::State;
use domain::authz::RoleId;
use domain::authz::constraints::AssignmentScope;
use domain::platform::PlatformUserId;
use serde::{Deserialize, Serialize};
use shared::error::{AppError, FieldError};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::client::Client;
use super::routes::{AnySession, AuthExtract, Principal, UserResponse};
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::platform::{ImpersonationResponse, PlatformConsole};

/// Use case peran sesi dan profil, dipegang [`AuthState`](super::routes::AuthState).
pub struct SessionAccess<Z, A, P> {
    pub(crate) roles: GetSessionRoles<Z>,
    set_roles: SetSessionRoles<Z, P>,
    me: CurrentUser<Z, A>,
}

impl<Z: SessionRoleStore + Clone, A: Authorizer, P: EventPublisher> SessionAccess<Z, A, P> {
    pub fn new(store: Z, authorizer: A, publisher: P) -> Self {
        Self {
            roles: GetSessionRoles::new(store.clone()),
            set_roles: SetSessionRoles::new(store.clone(), publisher),
            me: CurrentUser::new(store, authorizer),
        }
    }
}

/// Satu peran yang ditugaskan dan sedang berlaku (Q-071).
#[derive(Debug, Serialize, ToSchema)]
pub struct SessionRoleResponse {
    pub id: String,
    pub key: String,
    pub name: String,
    pub active: bool,
}

/// Respons `GET`/`PUT /auth/session/roles` (Q-071), urut prioritas peran (Q-072).
#[derive(Debug, Serialize, ToSchema)]
pub struct SessionRolesResponse {
    pub roles: Vec<SessionRoleResponse>,
    /// Ada peran yang tidak aktif karena DSD dan belum dipilih pengguna.
    pub role_switch_required: bool,
}

/// Body `PUT /auth/session/roles` (Q-071): peran yang diaktifkan; peran lain dinonaktifkan.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct SetSessionRolesRequest {
    pub role_ids: Vec<String>,
}

/// Satu cakupan izin (Q-077). Kolom referensi hanya ada untuk cakupan yang memakainya.
#[derive(Debug, Serialize, ToSchema)]
pub struct ScopeResponse {
    /// `tenant`, `exam`, `exam_session`, `exam_room`, `class`, atau `subject`.
    #[serde(rename = "type")]
    pub scope_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exam_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_slot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject_id: Option<String>,
}

/// Izin efektif peran aktif (Q-077).
#[derive(Debug, Serialize, ToSchema)]
pub struct PermissionResponse {
    pub key: String,
    pub scopes: Vec<ScopeResponse>,
}

/// Respons `GET /auth/me` (FE §9, Q-077).
#[derive(Debug, Serialize, ToSchema)]
pub struct MeResponse {
    pub user: UserResponse,
    pub roles: Vec<SessionRoleResponse>,
    pub role_switch_required: bool,
    pub permissions: Vec<PermissionResponse>,
    /// Hanya saat impersonasi: akhir sesi untuk banner (PLT-04, Q-105).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub impersonation: Option<ImpersonationResponse>,
}

fn role(role: SessionRole) -> SessionRoleResponse {
    SessionRoleResponse {
        id: role.id.to_string(),
        key: role.key,
        name: role.name,
        active: role.active,
    }
}

impl From<SessionRoles> for SessionRolesResponse {
    fn from(roles: SessionRoles) -> Self {
        Self {
            roles: roles.roles.into_iter().map(role).collect(),
            role_switch_required: roles.role_switch_required,
        }
    }
}

fn id(value: Option<Uuid>) -> Option<String> {
    value.map(|value| value.to_string())
}

pub(crate) fn scope(scope: &AssignmentScope) -> ScopeResponse {
    ScopeResponse {
        scope_type: scope.scope_type().as_str(),
        exam_id: id(scope.exam_id()),
        session_slot_id: id(scope.session_slot_id()),
        room_id: id(scope.room_id()),
        class_id: id(scope.class_id()),
        subject_id: id(scope.subject_id()),
    }
}

impl From<Me> for MeResponse {
    fn from(me: Me) -> Self {
        Self {
            user: UserResponse {
                id: me.user.id.to_string(),
                username: me.user.username,
                role: me.user.role,
            },
            impersonation: me.impersonation_ends_at.map(ImpersonationResponse::at),
            roles: me.roles.roles.into_iter().map(role).collect(),
            role_switch_required: me.roles.role_switch_required,
            permissions: me
                .permissions
                .into_iter()
                .map(|permission| PermissionResponse {
                    key: permission.key,
                    scopes: permission.scopes.iter().map(scope).collect(),
                })
                .collect(),
        }
    }
}

/// Peran yang ditugaskan dan sedang berlaku, dengan status aktifnya di sesi ini (Q-071).
#[utoipa::path(
    get,
    path = "/api/v1/auth/session/roles",
    tag = "auth",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Peran sesi.", body = SessionRolesResponse),
        (status = "default", description = "Galat (BE §7.1).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn get_roles<I, L, S, R, G, P, Z, A>(
    State(auth): AuthExtract<I, L, S, R, G, P, Z, A>,
    principal: Principal,
) -> Result<Json<SessionRolesResponse>, ApiError>
where
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
    Z: SessionRoleStore,
{
    let roles = auth.access.roles.current(&principal.actor(None)).await?;
    Ok(Json(roles.into()))
}

/// Mengganti peran aktif sesi (BE §9.4): DSD dicek, epoch sesi dinaikkan, perubahan diaudit.
#[utoipa::path(
    put,
    path = "/api/v1/auth/session/roles",
    tag = "auth",
    security(("bearer" = [])),
    request_body = SetSessionRolesRequest,
    responses(
        (status = 200, description = "Peran sesi setelah diganti.", body = SessionRolesResponse),
        (status = "default", description = "Galat (BE §7.1): `validation_failed` (`role_ids`: `required` atau `invalid`), `constraint_violation` (`dsd`, atau `dsd_impersonation` saat impersonasi).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn put_roles<I, L, S, R, G, P, Z, A>(
    State(auth): AuthExtract<I, L, S, R, G, P, Z, A>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<SetSessionRolesRequest>,
) -> Result<Json<SessionRolesResponse>, ApiError>
where
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
    P: EventPublisher,
    Z: SessionRoleStore,
{
    let role_ids = body
        .role_ids
        .iter()
        .map(|id| Uuid::parse_str(id).map(RoleId::from_uuid))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| {
            AppError::validation(vec![FieldError {
                field: "role_ids".to_owned(),
                code: "invalid".to_owned(),
            }])
        })?;
    let roles = auth
        .access
        .set_roles
        .execute(&principal.actor(client.ip), &role_ids, client.ip)
        .await?;
    Ok(Json(roles.into()))
}

/// Profil, peran sesi, dan izin efektif peran aktif (FE §9, Q-077). Di host konsol: pengguna
/// platform tanpa peran dan izin tenant; saat impersonasi: pengguna platform dengan peran Support
/// (Q-105).
#[utoipa::path(
    get,
    path = "/api/v1/auth/me",
    tag = "auth",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Pengguna terautentikasi.", body = MeResponse),
        (status = "default", description = "Galat (BE §7.1).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn me<I, L, S, R, G, P, Z, A>(
    State(auth): AuthExtract<I, L, S, R, G, P, Z, A>,
    session: AnySession,
    Client(client): Client,
) -> Result<Json<MeResponse>, ApiError>
where
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
    Z: SessionRoleStore,
    A: Authorizer,
{
    let principal = match session {
        AnySession::Platform(who) => return Ok(Json(PlatformConsole::me(&who))),
        AnySession::Tenant(principal) => principal,
    };
    let actor = principal.actor(client.ip);
    let me = match principal.impersonation {
        None => auth.access.me.execute(&actor).await?,
        Some(_) => {
            let console = auth.platform()?;
            let user = console
                .user(PlatformUserId::from_uuid(principal.user.as_uuid()))
                .await?;
            let ends_at = i64::try_from(principal.expires_at)
                .ok()
                .and_then(|secs| OffsetDateTime::from_unix_timestamp(secs).ok())
                .ok_or_else(|| AppError::internal("akhir impersonasi tidak valid"))?;
            auth.access
                .me
                .impersonated(&actor, user.username, ends_at)
                .await?
        }
    };
    Ok(Json(me.into()))
}
