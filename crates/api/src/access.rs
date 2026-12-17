//! Tinjauan akses simetris dan simulasi (BE §9.10; PRD 3.7, 9; Q-080 s.d. Q-083):
//! `GET /admin/access/review/permissions/{key}`, `GET /admin/access/review/users/{id}`,
//! `POST /admin/access/simulate`, `GET /admin/access/divergences`. Rute dideklarasikan
//! `.perm(access:review)` (BE §9.9); use case tetap memutuskan lewat `Authorizer`.

use std::sync::Arc;

use application::ports::authz::Authorizer;
use application::ports::review::{
    AccessReview, AssignmentAccess, Divergence, DivergenceFilter, Holder, RoleRef, UserAccess,
};
use application::review::{
    PermissionReview, ReviewAccess, SimulateCmd, SimulatedResource, SimulationReason,
};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use domain::authz::catalog::perm::ACCESS_REVIEW;
use domain::identity::UserId;
use serde::{Deserialize, Serialize};
use shared::error::{AppError, FieldError};
use shared::pagination::Page;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::auth::routes::UserResponse;
use crate::auth::session::{ScopeResponse, scope};
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, get, post};

/// Dependensi rute tinjauan akses.
pub struct AccessState<V, A> {
    review: Arc<ReviewAccess<V, A>>,
    authenticator: Authenticator,
}

impl<V, A> Clone for AccessState<V, A> {
    fn clone(&self) -> Self {
        Self {
            review: Arc::clone(&self.review),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<V: AccessReview, A: Authorizer> AccessState<V, A> {
    pub fn new(review: V, authorizer: A, authenticator: Authenticator) -> Self {
        Self {
            review: Arc::new(ReviewAccess::new(review, authorizer)),
            authenticator,
        }
    }
}

impl<V, A> FromRef<AccessState<V, A>> for Authenticator {
    fn from_ref(state: &AccessState<V, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/access/*` tinjauan akses.
pub fn routes<V, A>(state: AccessState<V, A>) -> RouteTable
where
    V: AccessReview + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/access/review/permissions/{key}")
                .perm(ACCESS_REVIEW)
                .handler(permission::<V, A>),
        )
        .register(
            get("/api/v1/admin/access/review/users/{id}")
                .perm(ACCESS_REVIEW)
                .handler(user::<V, A>),
        )
        .register(
            post("/api/v1/admin/access/simulate")
                .perm(ACCESS_REVIEW)
                .handler(simulate::<V, A>),
        )
        .register(
            get("/api/v1/admin/access/divergences")
                .perm(ACCESS_REVIEW)
                .handler(divergences::<V, A>),
        )
        .with_state(state)
}

pub(crate) fn invalid(field: &str) -> ApiError {
    AppError::validation(vec![FieldError {
        field: field.to_owned(),
        code: "invalid".to_owned(),
    }])
    .into()
}

pub(crate) fn timestamp(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap_or_default()
}

pub(crate) fn parse_limit(limit: Option<&str>) -> Result<Option<u32>, ApiError> {
    limit
        .map(|text| text.parse::<u32>().map_err(|_| invalid("limit")))
        .transpose()
}

/// Paginasi cursor (PRD 9).
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoleResponse {
    pub id: String,
    pub key: String,
    pub name: String,
}

pub(crate) fn role(role: RoleRef) -> RoleResponse {
    RoleResponse {
        id: role.id.to_string(),
        key: role.key,
        name: role.name,
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PermissionSummary {
    pub key: &'static str,
    /// `normal`, `sensitive`, atau `locked`.
    pub sensitivity: &'static str,
}

/// Satu penugasan yang memberi izin (Q-080).
#[derive(Debug, Serialize, ToSchema)]
pub struct HolderResponse {
    pub user: UserResponse,
    pub assigned_role: RoleResponse,
    /// Peran asal izin yang terdekat.
    pub source_role: RoleResponse,
    /// Key peran dari `assigned_role` turun ke `source_role`.
    pub path: Vec<String>,
    pub scope: ScopeResponse,
    /// RFC 3339.
    pub valid_from: String,
    pub valid_until: Option<String>,
}

/// Kebijakan `forbid` yang dapat membatasi izin, dengan modenya di tenant.
#[derive(Debug, Serialize, ToSchema)]
pub struct PolicyResponse {
    pub id: String,
    /// `off`, `shadow`, atau `enforce`.
    pub mode: &'static str,
}

/// Respons `GET /admin/access/review/permissions/{key}` (Q-080).
#[derive(Debug, Serialize, ToSchema)]
pub struct PermissionReviewResponse {
    pub permission: PermissionSummary,
    pub items: Vec<HolderResponse>,
    pub next_cursor: Option<String>,
    pub policies: Vec<PolicyResponse>,
}

fn holder(holder: Holder) -> HolderResponse {
    HolderResponse {
        user: UserResponse {
            id: holder.user.id.to_string(),
            username: holder.user.username,
            role: holder.user.role.as_str(),
        },
        assigned_role: role(holder.assigned_role),
        source_role: role(holder.source_role),
        path: holder.path,
        scope: scope(&holder.scope),
        valid_from: timestamp(holder.valid_from),
        valid_until: holder.valid_until.map(timestamp),
    }
}

impl From<PermissionReview> for PermissionReviewResponse {
    fn from(review: PermissionReview) -> Self {
        Self {
            permission: PermissionSummary {
                key: review.permission.key,
                sensitivity: review.permission.sensitivity.as_str(),
            },
            items: review.holders.items.into_iter().map(holder).collect(),
            next_cursor: review.holders.next_cursor,
            policies: review
                .policies
                .into_iter()
                .map(|policy| PolicyResponse {
                    id: policy.id,
                    mode: policy.mode.as_str(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewedUser {
    pub id: String,
    pub username: String,
    /// Kode peran `users.role`.
    pub role: &'static str,
    /// `users.status`.
    pub status: &'static str,
}

/// Satu izin sebuah penugasan beserta asalnya.
#[derive(Debug, Serialize, ToSchema)]
pub struct PermissionSourceResponse {
    pub key: String,
    pub source_role: RoleResponse,
    pub path: Vec<String>,
}

/// Satu penugasan yang sedang berlaku (Q-081).
#[derive(Debug, Serialize, ToSchema)]
pub struct AssignmentResponse {
    pub id: String,
    pub role: RoleResponse,
    pub scope: ScopeResponse,
    pub valid_from: String,
    pub valid_until: Option<String>,
    pub permissions: Vec<PermissionSourceResponse>,
}

/// Respons `GET /admin/access/review/users/{id}` (Q-081).
#[derive(Debug, Serialize, ToSchema)]
pub struct UserAccessResponse {
    pub user: ReviewedUser,
    pub assignments: Vec<AssignmentResponse>,
}

fn assignment(assignment: AssignmentAccess) -> AssignmentResponse {
    AssignmentResponse {
        id: assignment.id.to_string(),
        role: role(assignment.role),
        scope: scope(&assignment.scope),
        valid_from: timestamp(assignment.valid_from),
        valid_until: assignment.valid_until.map(timestamp),
        permissions: assignment
            .permissions
            .into_iter()
            .map(|source| PermissionSourceResponse {
                key: source.key,
                source_role: role(source.source_role),
                path: source.path,
            })
            .collect(),
    }
}

impl From<UserAccess> for UserAccessResponse {
    fn from(access: UserAccess) -> Self {
        Self {
            user: ReviewedUser {
                id: access.user.id.to_string(),
                username: access.user.username,
                role: access.user.role.as_str(),
                status: access.status.as_str(),
            },
            assignments: access.assignments.into_iter().map(assignment).collect(),
        }
    }
}

/// Sumber daya Z simulasi (Q-082): `{"type": "tenant"}` atau `{"type": "user", "id": …}`.
#[derive(Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct SimulatedResourceRequest {
    #[serde(rename = "type")]
    pub resource_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// Body `POST /admin/access/simulate` (Q-082).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct SimulateRequest {
    pub user_id: String,
    pub permission: String,
    pub resource: SimulatedResourceRequest,
}

/// Respons `POST /admin/access/simulate` (Q-082).
#[derive(Debug, Serialize, ToSchema)]
pub struct SimulationResponse {
    /// `allow` atau `deny`.
    pub decision: &'static str,
    pub rbac_granted: bool,
    /// `@id` kebijakan penentu.
    pub policy_ids: Vec<String>,
    /// `allowed`, `no_grant`, atau `policy_forbid`.
    pub reason: &'static str,
}

fn decision(allowed: bool) -> &'static str {
    if allowed { "allow" } else { "deny" }
}

impl SimulateRequest {
    fn command(&self) -> Result<SimulateCmd, ApiError> {
        let user = Uuid::parse_str(&self.user_id)
            .map(UserId::from_uuid)
            .map_err(|_| invalid("user_id"))?;
        let resource = match (self.resource.resource_type.as_str(), &self.resource.id) {
            ("tenant", None) => SimulatedResource::Tenant,
            ("user", Some(id)) => Uuid::parse_str(id)
                .map(|id| SimulatedResource::User(UserId::from_uuid(id)))
                .map_err(|_| invalid("resource"))?,
            _ => return Err(invalid("resource")),
        };
        Ok(SimulateCmd {
            user,
            permission: self.permission.clone(),
            resource,
        })
    }
}

/// Query `GET /admin/access/divergences` (Q-083).
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct DivergenceQuery {
    /// RFC 3339, inklusif.
    pub from: Option<String>,
    /// RFC 3339, eksklusif.
    pub to: Option<String>,
    pub policy_id: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<String>,
}

impl DivergenceQuery {
    fn filter(&self) -> Result<DivergenceFilter, ApiError> {
        let at = |text: &Option<String>, field| {
            text.as_deref()
                .map(|text| OffsetDateTime::parse(text, &Rfc3339).map_err(|_| invalid(field)))
                .transpose()
        };
        Ok(DivergenceFilter {
            from: at(&self.from, "from")?,
            to: at(&self.to, "to")?,
            policy_id: self.policy_id.clone(),
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DivergenceUser {
    pub id: String,
    pub username: String,
}

/// Satu divergensi enforce ↔ shadow (Q-083).
#[derive(Debug, Serialize, ToSchema)]
pub struct DivergenceResponse {
    pub id: String,
    pub created_at: String,
    pub user: DivergenceUser,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub enforce_decision: &'static str,
    pub shadow_decision: &'static str,
    pub policy_ids: Vec<String>,
}

/// Respons `GET /admin/access/divergences` (Q-083).
#[derive(Debug, Serialize, ToSchema)]
pub struct DivergencesResponse {
    pub items: Vec<DivergenceResponse>,
    pub next_cursor: Option<String>,
}

impl From<Page<Divergence>> for DivergencesResponse {
    fn from(page: Page<Divergence>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(|row| DivergenceResponse {
                    id: row.id.to_string(),
                    created_at: timestamp(row.created_at),
                    user: DivergenceUser {
                        id: row.user_id.to_string(),
                        username: row.username,
                    },
                    action: row.action,
                    resource_type: row.resource_type,
                    resource_id: row.resource_id,
                    enforce_decision: decision(row.enforce_allowed),
                    shadow_decision: decision(row.shadow_allowed),
                    policy_ids: row.policy_ids,
                })
                .collect(),
            next_cursor: page.next_cursor,
        }
    }
}

/// Siapa bisa X: penugasan yang memberi izin `key`, dan kebijakan yang dapat membatasinya (Q-080).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/review/permissions/{key}",
    tag = "access",
    security(("bearer" = [])),
    params(("key" = String, Path, description = "Kunci izin katalog."), PageQuery),
    responses(
        (status = 200, description = "Pemegang izin.", body = PermissionReviewResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:review`, `not_found` (`permission`), `validation_failed` (`cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn permission<V: AccessReview, A: Authorizer>(
    State(state): State<AccessState<V, A>>,
    principal: Principal,
    Client(client): Client,
    Path(key): Path<String>,
    QueryParams(page): QueryParams<PageQuery>,
) -> Result<Json<PermissionReviewResponse>, ApiError> {
    let limit = parse_limit(page.limit.as_deref())?;
    let review = state
        .review
        .permission(
            &principal.actor(client.ip),
            &key,
            page.cursor.as_deref(),
            limit,
        )
        .await?;
    Ok(Json(review.into()))
}

/// Y bisa apa: penugasan pengguna `id` yang sedang berlaku beserta izin dan asalnya (Q-081).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/review/users/{id}",
    tag = "access",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID pengguna.")),
    responses(
        (status = 200, description = "Akses pengguna.", body = UserAccessResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:review`, `not_found` (`user`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn user<V: AccessReview, A: Authorizer>(
    State(state): State<AccessState<V, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<Json<UserAccessResponse>, ApiError> {
    let actor = principal.actor(client.ip);
    // ID yang bukan UUID tidak pernah ada; izin tetap dicek lebih dulu.
    let user = match Uuid::parse_str(&id) {
        Ok(id) => UserId::from_uuid(id),
        Err(_) => UserId::from_uuid(Uuid::nil()),
    };
    let access = state.review.user(&actor, user).await?;
    Ok(Json(access.into()))
}

/// Bisakah Y melakukan X pada Z sekarang (Q-082). Tidak menulis log keputusan.
#[utoipa::path(
    post,
    path = "/api/v1/admin/access/simulate",
    tag = "access",
    security(("bearer" = [])),
    request_body = SimulateRequest,
    responses(
        (status = 200, description = "Hasil simulasi.", body = SimulationResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:review`, `not_found` (`user`), `validation_failed` (`user_id`, `permission`, `resource`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn simulate<V: AccessReview, A: Authorizer>(
    State(state): State<AccessState<V, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<SimulateRequest>,
) -> Result<Json<SimulationResponse>, ApiError> {
    let actor = principal.actor(client.ip);
    let cmd = body.command()?;
    let (simulation, reason) = state.review.simulate(&actor, &cmd).await?;
    Ok(Json(SimulationResponse {
        decision: decision(simulation.allowed),
        rbac_granted: simulation.rbac_granted,
        policy_ids: simulation.policy_ids,
        reason: SimulationReason::as_str(reason),
    }))
}

/// Divergensi keputusan enforce ↔ shadow, terbaru dulu (Q-083).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/divergences",
    tag = "access",
    security(("bearer" = [])),
    params(DivergenceQuery),
    responses(
        (status = 200, description = "Divergensi.", body = DivergencesResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:review`, `validation_failed` (`from`, `to`, `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn divergences<V: AccessReview, A: Authorizer>(
    State(state): State<AccessState<V, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<DivergenceQuery>,
) -> Result<Json<DivergencesResponse>, ApiError> {
    let filter = query.filter()?;
    let limit = parse_limit(query.limit.as_deref())?;
    let page = state
        .review
        .divergences(
            &principal.actor(client.ip),
            &filter,
            query.cursor.as_deref(),
            limit,
        )
        .await?;
    Ok(Json(page.into()))
}
