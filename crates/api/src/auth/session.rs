//! `GET`/`PUT /api/v1/auth/session/roles` dan `GET /api/v1/auth/me` (BE §9.4; PRD 3.3, 9; FE §9;
//! Q-071, Q-076, Q-077). Hanya butuh login; deklarasi rute menyusul registri F0-15.

use std::net::{IpAddr, Ipv4Addr};

use application::ports::authz::{
    self as authz, Authorizer, SessionRole, SessionRoleStore, SessionRoles,
};
use application::ports::identity::{RevocationCache, SessionRegistry, SessionStore};
use application::session_roles::{CurrentUser, GetSessionRoles, Me, SetSessionRoles};
use axum::Json;
use axum::extract::State;
use domain::authz::RoleId;
use domain::authz::constraints::AssignmentScope;
use serde::{Deserialize, Serialize};
use shared::error::{AppError, FieldError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::client::Client;
use super::routes::{AuthExtract, Principal, UserResponse};
use crate::error::ApiError;
use crate::json::JsonBody;

/// Use case peran sesi dan profil, dipegang [`AuthState`](super::routes::AuthState).
pub struct SessionAccess<Z, A> {
    pub(crate) roles: GetSessionRoles<Z>,
    set_roles: SetSessionRoles<Z>,
    me: CurrentUser<Z, A>,
}

impl<Z: SessionRoleStore + Clone, A: Authorizer> SessionAccess<Z, A> {
    pub fn new(store: Z, authorizer: A) -> Self {
        Self {
            roles: GetSessionRoles::new(store.clone()),
            set_roles: SetSessionRoles::new(store.clone()),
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

fn scope(scope: &AssignmentScope) -> ScopeResponse {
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
                id: me.account.id.to_string(),
                username: me.account.username,
                role: me.account.role.as_str(),
            },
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

/// Pelaku untuk port otorisasi. IP hanya dipakai konteks Cedar; tanpa IP (soket tidak diketahui)
/// dipakai alamat tak tertentu.
fn actor(principal: &Principal, ip: Option<IpAddr>) -> authz::Principal {
    authz::Principal {
        tenant: principal.tenant,
        user: principal.user,
        session: principal.session,
        impersonating: false,
        client_ip: ip.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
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
    let roles = auth
        .access
        .roles
        .execute(principal.tenant, principal.user, principal.session)
        .await?;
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
        (status = "default", description = "Galat (BE §7.1): `validation_failed` (`role_ids`: `required` atau `invalid`), `constraint_violation` (`dsd`).", body = crate::openapi::ErrorEnvelope),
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
        .execute(&actor(&principal, client.ip), &role_ids, client.ip)
        .await?;
    Ok(Json(roles.into()))
}

/// Profil, peran sesi, dan izin efektif peran aktif (FE §9, Q-077).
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
    principal: Principal,
    Client(client): Client,
) -> Result<Json<MeResponse>, ApiError>
where
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
    Z: SessionRoleStore,
    A: Authorizer,
{
    let me = auth
        .access
        .me
        .execute(&actor(&principal, client.ip))
        .await?;
    Ok(Json(me.into()))
}
