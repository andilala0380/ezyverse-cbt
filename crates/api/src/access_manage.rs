//! API Kontrol Akses (BE §9.2–9.5, §9.7; PRD 3.2–3.4, 3.8, 9; Q-093 s.d. Q-098) di
//! `/api/v1/admin/access/*`: katalog izin, peran dan izin langsungnya, penugasan bercakupan
//! `tenant`, batasan, dan mode kebijakan. Rute dideklarasikan `.perm(access:manage)` (BE §9.9);
//! use case tetap memutuskan lewat `Authorizer`.

use std::sync::Arc;

use application::access::{AssignInput, ManageAccess};
use application::ports::access::{
    AccessCatalog, AssignmentFilter, AssignmentRow, Constraints, PolicyState, RoleDetail,
};
use application::ports::authz::{Authorizer, PolicyModeStore};
use application::ports::rbac::RbacStore;
use application::ports::realtime::EventPublisher;
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::PermissionDef;
use domain::authz::catalog::perm::ACCESS_MANAGE;
use domain::authz::constraints::{AssignmentScope, ScopeRefs};
use domain::authz::policy::PolicyMode;
use domain::authz::{RoleAssignmentId, RoleId, ScopeType};
use domain::identity::UserId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use shared::error::{AppError, FieldError};
use shared::pagination::Page;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{RoleResponse, invalid, parse_limit, role, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::auth::routes::UserResponse;
use crate::auth::session::{ScopeResponse, scope};
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, delete, get, patch, post, put};

/// Dependensi rute Kontrol Akses.
pub struct ManageState<C, S, M, P, A> {
    manage: Arc<ManageAccess<C, S, M, P, A>>,
    authenticator: Authenticator,
}

impl<C, S, M, P, A> Clone for ManageState<C, S, M, P, A> {
    fn clone(&self) -> Self {
        Self {
            manage: Arc::clone(&self.manage),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<C, S, M, P, A> ManageState<C, S, M, P, A>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    pub fn new(manage: ManageAccess<C, S, M, P, A>, authenticator: Authenticator) -> Self {
        Self {
            manage: Arc::new(manage),
            authenticator,
        }
    }
}

impl<C, S, M, P, A> FromRef<ManageState<C, S, M, P, A>> for Authenticator {
    fn from_ref(state: &ManageState<C, S, M, P, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/access/*` Kontrol Akses.
pub fn routes<C, S, M, P, A>(state: ManageState<C, S, M, P, A>) -> RouteTable
where
    C: AccessCatalog + 'static,
    S: RbacStore + Clone + 'static,
    M: PolicyModeStore + Clone + 'static,
    P: EventPublisher + Clone + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/access/permissions")
                .perm(ACCESS_MANAGE)
                .handler(permissions::<C, S, M, P, A>),
        )
        .register(
            get("/api/v1/admin/access/roles")
                .perm(ACCESS_MANAGE)
                .handler(roles::<C, S, M, P, A>),
        )
        .register(
            put("/api/v1/admin/access/roles/{id}/permissions")
                .perm(ACCESS_MANAGE)
                .handler(set_role_permissions::<C, S, M, P, A>),
        )
        .register(
            get("/api/v1/admin/access/assignments")
                .perm(ACCESS_MANAGE)
                .handler(assignments::<C, S, M, P, A>),
        )
        .register(
            post("/api/v1/admin/access/assignments")
                .perm(ACCESS_MANAGE)
                .handler(assign::<C, S, M, P, A>),
        )
        .register(
            delete("/api/v1/admin/access/assignments/{id}")
                .perm(ACCESS_MANAGE)
                .handler(revoke::<C, S, M, P, A>),
        )
        .register(
            get("/api/v1/admin/access/constraints")
                .perm(ACCESS_MANAGE)
                .handler(constraints::<C, S, M, P, A>),
        )
        .register(
            get("/api/v1/admin/access/policies")
                .perm(ACCESS_MANAGE)
                .handler(policies::<C, S, M, P, A>),
        )
        .register(
            patch("/api/v1/admin/access/policies/{id}")
                .perm(ACCESS_MANAGE)
                .handler(set_policy_mode::<C, S, M, P, A>),
        )
        .with_state(state)
}

/// UUID dari path; yang bukan UUID tidak pernah ada, dan izin tetap dicek lebih dulu.
fn path_id(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_default()
}

fn uuid_field(text: &str, field: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(text).map_err(|_| invalid(field))
}

fn at_field(text: Option<&str>, field: &str) -> Result<Option<OffsetDateTime>, ApiError> {
    text.map(|text| OffsetDateTime::parse(text, &Rfc3339).map_err(|_| invalid(field)))
        .transpose()
}

/// Satu izin katalog (Q-095).
#[derive(Debug, Serialize, ToSchema)]
pub struct PermissionItem {
    pub key: &'static str,
    /// `normal`, `sensitive`, atau `locked`.
    pub sensitivity: &'static str,
    /// Jenis cakupan yang dapat dipakai izin ini.
    pub scopes: Vec<&'static str>,
}

/// Respons `GET /admin/access/permissions` (Q-095).
#[derive(Debug, Serialize, ToSchema)]
pub struct PermissionsResponse {
    pub items: Vec<PermissionItem>,
}

fn permission_item(def: PermissionDef) -> PermissionItem {
    PermissionItem {
        key: def.key,
        sensitivity: def.sensitivity.as_str(),
        scopes: def.scopes.iter().map(|scope| scope.as_str()).collect(),
    }
}

/// Satu peran tenant (Q-095).
#[derive(Debug, Serialize, ToSchema)]
pub struct RoleDetailResponse {
    pub id: String,
    pub key: String,
    pub name: String,
    pub is_system: bool,
    pub is_locked: bool,
    /// Peran yang diwarisi langsung.
    pub parents: Vec<RoleResponse>,
    /// Izin langsung.
    pub permissions: Vec<String>,
    /// Izin dari junior yang tidak dimiliki langsung.
    pub inherited_permissions: Vec<String>,
}

impl From<RoleDetail> for RoleDetailResponse {
    fn from(detail: RoleDetail) -> Self {
        Self {
            id: detail.id.to_string(),
            key: detail.key,
            name: detail.name,
            is_system: detail.is_system,
            is_locked: detail.is_locked,
            parents: detail.parents.into_iter().map(role).collect(),
            permissions: detail.permissions,
            inherited_permissions: detail.inherited_permissions,
        }
    }
}

/// Respons `GET /admin/access/roles` (Q-095).
#[derive(Debug, Serialize, ToSchema)]
pub struct RolesResponse {
    pub items: Vec<RoleDetailResponse>,
}

/// Body `PUT /admin/access/roles/{id}/permissions` (Q-094).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct SetPermissionsRequest {
    /// Daftar lengkap izin langsung peran.
    pub permission_keys: Option<Vec<String>>,
}

/// Query `GET /admin/access/assignments` (Q-096).
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct AssignmentQuery {
    pub user_id: Option<String>,
    pub role_id: Option<String>,
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 200, bawaan 50.
    pub limit: Option<String>,
}

impl AssignmentQuery {
    fn filter(&self) -> Result<AssignmentFilter, ApiError> {
        Ok(AssignmentFilter {
            user: self
                .user_id
                .as_deref()
                .map(|id| uuid_field(id, "user_id").map(UserId::from_uuid))
                .transpose()?,
            role: self
                .role_id
                .as_deref()
                .map(|id| uuid_field(id, "role_id").map(RoleId::from_uuid))
                .transpose()?,
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrantorResponse {
    pub id: String,
    pub username: String,
}

/// Satu penugasan (Q-096).
#[derive(Debug, Serialize, ToSchema)]
pub struct ManagedAssignmentResponse {
    pub id: String,
    pub user: UserResponse,
    pub role: RoleResponse,
    pub scope: ScopeResponse,
    /// RFC 3339.
    pub valid_from: String,
    pub valid_until: Option<String>,
    /// `null` = sistem.
    pub granted_by: Option<GrantorResponse>,
    pub created_at: String,
}

impl From<AssignmentRow> for ManagedAssignmentResponse {
    fn from(row: AssignmentRow) -> Self {
        Self {
            id: row.id.to_string(),
            user: UserResponse {
                id: row.user.id.to_string(),
                username: row.user.username,
                role: row.user.role.as_str(),
            },
            role: role(row.role),
            scope: scope(&row.scope),
            valid_from: timestamp(row.valid_from),
            valid_until: row.valid_until.map(timestamp),
            granted_by: row.granted_by.map(|grantor| GrantorResponse {
                id: grantor.id.to_string(),
                username: grantor.username,
            }),
            created_at: timestamp(row.created_at),
        }
    }
}

/// Respons `GET /admin/access/assignments` (Q-096).
#[derive(Debug, Serialize, ToSchema)]
pub struct AssignmentsResponse {
    pub items: Vec<ManagedAssignmentResponse>,
    pub next_cursor: Option<String>,
}

impl From<Page<AssignmentRow>> for AssignmentsResponse {
    fn from(page: Page<AssignmentRow>) -> Self {
        Self {
            items: page.items.into_iter().map(Into::into).collect(),
            next_cursor: page.next_cursor,
        }
    }
}

/// Cakupan penugasan baru (PRD 3.3; Q-140), sebentuk dengan `ScopeResponse`: `exam` butuh
/// `exam_id`, `exam_session` juga `session_slot_id`, `exam_room` juga `room_id`, `class` butuh
/// `class_id`, `subject` butuh `subject_id`; `tenant` tanpa rujukan.
#[derive(Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct ScopeRequest {
    /// `tenant`, `exam`, `exam_session`, `exam_room`, `class`, atau `subject`.
    #[serde(rename = "type")]
    pub scope_type: String,
    pub exam_id: Option<String>,
    pub session_slot_id: Option<String>,
    pub room_id: Option<String>,
    pub class_id: Option<String>,
    pub subject_id: Option<String>,
}

impl ScopeRequest {
    /// Rujukan yang wajib kosong → `required`; bukan UUID atau tidak dipakai jenisnya →
    /// `invalid`; semua galat rujukan dikirim sekaligus dengan nama `scope.<kolom>` (Q-140).
    fn scope(&self) -> Result<AssignmentScope, ApiError> {
        let scope_type = ScopeType::parse(&self.scope_type).map_err(|_| invalid("scope"))?;
        let wanted: &[&str] = match scope_type {
            ScopeType::Tenant => &[],
            ScopeType::Exam => &["exam_id"],
            ScopeType::ExamSession => &["exam_id", "session_slot_id"],
            ScopeType::ExamRoom => &["exam_id", "room_id"],
            ScopeType::Class => &["class_id"],
            ScopeType::Subject => &["subject_id"],
        };
        let mut refs = ScopeRefs::default();
        let mut fields = Vec::new();
        let columns = [
            ("exam_id", self.exam_id.as_deref(), &mut refs.exam_id),
            (
                "session_slot_id",
                self.session_slot_id.as_deref(),
                &mut refs.session_slot_id,
            ),
            ("room_id", self.room_id.as_deref(), &mut refs.room_id),
            ("class_id", self.class_id.as_deref(), &mut refs.class_id),
            (
                "subject_id",
                self.subject_id.as_deref(),
                &mut refs.subject_id,
            ),
        ];
        for (name, text, slot) in columns {
            let code = match (text, wanted.contains(&name)) {
                (None, false) => continue,
                (None, true) => "required",
                (Some(_), false) => "invalid",
                (Some(text), true) => match Uuid::parse_str(text) {
                    Ok(id) => {
                        *slot = Some(id);
                        continue;
                    }
                    Err(_) => "invalid",
                },
            };
            fields.push(FieldError {
                field: format!("scope.{name}"),
                code: code.to_owned(),
            });
        }
        if !fields.is_empty() {
            return Err(AppError::validation(fields).into());
        }
        AssignmentScope::from_parts(scope_type, refs).ok_or_else(|| invalid("scope"))
    }
}

/// Body `POST /admin/access/assignments` (Q-096).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct AssignRequest {
    pub user_id: String,
    pub role_id: String,
    pub scope: Option<ScopeRequest>,
    /// RFC 3339; bawaan sekarang.
    pub valid_from: Option<String>,
    /// RFC 3339; `null` = tanpa batas.
    pub valid_until: Option<String>,
}

impl AssignRequest {
    fn input(&self) -> Result<AssignInput, ApiError> {
        let scope = self
            .scope
            .as_ref()
            .ok_or_else(|| invalid("scope"))?
            .scope()?;
        Ok(AssignInput {
            user: UserId::from_uuid(uuid_field(&self.user_id, "user_id")?),
            role: RoleId::from_uuid(uuid_field(&self.role_id, "role_id")?),
            scope,
            valid_from: at_field(self.valid_from.as_deref(), "valid_from")?,
            valid_until: at_field(self.valid_until.as_deref(), "valid_until")?,
        })
    }
}

/// Satu batasan SoD (Q-097).
#[derive(Debug, Serialize, ToSchema)]
pub struct SodResponse {
    pub id: String,
    /// `ssd` atau `dsd`.
    pub kind: &'static str,
    pub roles: Vec<RoleResponse>,
    pub max_count: u32,
    pub enabled: bool,
    pub is_system: bool,
    /// Nama batasan Q-061.
    pub constraint: &'static str,
}

/// Kardinalitas satu peran (Q-097).
#[derive(Debug, Serialize, ToSchema)]
pub struct CardinalityResponse {
    pub role: RoleResponse,
    pub min_active: u32,
    /// `null` = tanpa batas atas.
    pub max_active: Option<u32>,
    /// Pemegang aktif menurut Q-062.
    pub active_count: u64,
}

/// Respons `GET /admin/access/constraints` (Q-097).
#[derive(Debug, Serialize, ToSchema)]
pub struct ConstraintsResponse {
    pub sod: Vec<SodResponse>,
    pub cardinality: Vec<CardinalityResponse>,
}

impl From<Constraints> for ConstraintsResponse {
    fn from(constraints: Constraints) -> Self {
        Self {
            sod: constraints
                .sod
                .into_iter()
                .map(|sod| SodResponse {
                    id: sod.id.to_string(),
                    kind: sod.kind.as_str(),
                    roles: sod.roles.into_iter().map(role).collect(),
                    max_count: sod.max_count,
                    enabled: sod.enabled,
                    is_system: sod.is_system,
                    constraint: sod.constraint.as_str(),
                })
                .collect(),
            cardinality: constraints
                .cardinality
                .into_iter()
                .map(|rule| CardinalityResponse {
                    role: role(rule.role),
                    min_active: rule.min_active,
                    max_active: rule.max_active,
                    active_count: rule.active_count,
                })
                .collect(),
        }
    }
}

/// Mode satu kebijakan (Q-098).
#[derive(Debug, Serialize, ToSchema)]
pub struct PolicyItem {
    pub id: String,
    /// `off`, `shadow`, atau `enforce`.
    pub mode: &'static str,
    pub default_mode: &'static str,
    /// BASE dan ABAC-01 s.d. 04: mode tidak dapat diubah.
    pub locked: bool,
    #[schema(value_type = Object)]
    pub params: Map<String, Value>,
}

impl From<PolicyState> for PolicyItem {
    fn from(state: PolicyState) -> Self {
        Self {
            id: state.id,
            mode: state.mode.as_str(),
            default_mode: state.default_mode.as_str(),
            locked: state.locked,
            params: state.params,
        }
    }
}

/// Respons `GET /admin/access/policies` (Q-098).
#[derive(Debug, Serialize, ToSchema)]
pub struct PoliciesResponse {
    pub items: Vec<PolicyItem>,
}

/// Body `PATCH /admin/access/policies/{id}` (Q-098). `params` belum dapat diubah.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct SetPolicyModeRequest {
    /// `off`, `shadow`, atau `enforce`.
    pub mode: Option<String>,
    #[schema(value_type = Option<Object>)]
    pub params: Option<Value>,
}

/// Katalog izin, urut kunci (Q-095).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/permissions",
    tag = "access",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Katalog izin.", body = PermissionsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn permissions<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<PermissionsResponse>, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let defs = state
        .manage
        .permissions(&principal.actor(client.ip))
        .await?;
    Ok(Json(PermissionsResponse {
        items: defs.into_iter().map(permission_item).collect(),
    }))
}

/// Peran tenant, urut prioritas (Q-095).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/roles",
    tag = "access",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Peran tenant.", body = RolesResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn roles<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<RolesResponse>, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let roles = state.manage.roles(&principal.actor(client.ip)).await?;
    Ok(Json(RolesResponse {
        items: roles.into_iter().map(Into::into).collect(),
    }))
}

/// Mengganti izin langsung peran (Q-094). Izin terkunci tidak dapat dicabut atau ditambahkan.
#[utoipa::path(
    put,
    path = "/api/v1/admin/access/roles/{id}/permissions",
    tag = "access",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID peran.")),
    request_body = SetPermissionsRequest,
    responses(
        (status = 200, description = "Peran setelah diubah.", body = RoleDetailResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage` atau bila izin terkunci berubah (`details.permission`), `not_found` (`role`), `validation_failed` (`permission_keys`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn set_role_permissions<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<SetPermissionsRequest>,
) -> Result<Json<RoleDetailResponse>, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let actor = principal.actor(client.ip);
    let keys = body
        .permission_keys
        .ok_or_else(|| invalid("permission_keys"))?;
    let role = RoleId::from_uuid(path_id(&id));
    let detail = state
        .manage
        .set_role_permissions(&actor, role, &keys)
        .await?;
    Ok(Json(detail.into()))
}

/// Penugasan yang belum kedaluwarsa (Q-096).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/assignments",
    tag = "access",
    security(("bearer" = [])),
    params(AssignmentQuery),
    responses(
        (status = 200, description = "Penugasan.", body = AssignmentsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage`, `validation_failed` (`user_id`, `role_id`, `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn assignments<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<AssignmentQuery>,
) -> Result<Json<AssignmentsResponse>, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let filter = query.filter()?;
    let limit = parse_limit(query.limit.as_deref())?;
    let page = state
        .manage
        .assignments(
            &principal.actor(client.ip),
            filter,
            query.cursor.as_deref(),
            limit,
        )
        .await?;
    Ok(Json(page.into()))
}

/// Menugaskan peran dengan cakupan PRD 3.3 (Q-096, Q-140).
#[utoipa::path(
    post,
    path = "/api/v1/admin/access/assignments",
    tag = "access",
    security(("bearer" = [])),
    request_body = AssignRequest,
    responses(
        (status = 201, description = "Penugasan dibuat.", body = ManagedAssignmentResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage`, `not_found` (`user`, `role`, `exam`, `class`, `subject`), `constraint_violation` (Q-061; `prerequisite_scope` bila sesi atau ruang tidak dipakai ujian, `prerequisite_active_staff`), `validation_failed` (`user_id`, `role_id`, `scope`, `scope.<kolom rujukan>`, `valid_from`, `valid_until`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn assign<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<AssignRequest>,
) -> Result<(StatusCode, Json<ManagedAssignmentResponse>), ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let actor = principal.actor(client.ip);
    let input = body.input()?;
    let row = state.manage.assign(&actor, input).await?;
    Ok((StatusCode::CREATED, Json(row.into())))
}

/// Mencabut penugasan.
#[utoipa::path(
    delete,
    path = "/api/v1/admin/access/assignments/{id}",
    tag = "access",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID penugasan.")),
    responses(
        (status = 204, description = "Penugasan dicabut."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage`, `not_found` (`user_role_assignment`), `constraint_violation` (`cardinality_min_active`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn revoke<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let actor = principal.actor(client.ip);
    let id = RoleAssignmentId::from_uuid(path_id(&id));
    state.manage.revoke(&actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Batasan SoD dan kardinalitas tenant (Q-097).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/constraints",
    tag = "access",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Batasan tenant.", body = ConstraintsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn constraints<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<ConstraintsResponse>, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let constraints = state
        .manage
        .constraints(&principal.actor(client.ip))
        .await?;
    Ok(Json(constraints.into()))
}

/// Mode semua kebijakan, urut ID, termasuk BASE (Q-098).
#[utoipa::path(
    get,
    path = "/api/v1/admin/access/policies",
    tag = "access",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Kebijakan.", body = PoliciesResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn policies<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
) -> Result<Json<PoliciesResponse>, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let policies = state.manage.policies(&principal.actor(client.ip)).await?;
    Ok(Json(PoliciesResponse {
        items: policies.into_iter().map(Into::into).collect(),
    }))
}

/// Mengubah mode satu kebijakan (Q-098). Kebijakan terkunci ditolak.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/access/policies/{id}",
    tag = "access",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID kebijakan (`@id`).")),
    request_body = SetPolicyModeRequest,
    responses(
        (status = 200, description = "Kebijakan setelah diubah.", body = PolicyItem),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `access:manage` atau untuk kebijakan terkunci (`details.policy_id`), `not_found` (`policy`), `validation_failed` (`mode`, `params`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn set_policy_mode<C, S, M, P, A>(
    State(state): State<ManageState<C, S, M, P, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<SetPolicyModeRequest>,
) -> Result<Json<PolicyItem>, ApiError>
where
    C: AccessCatalog,
    S: RbacStore + Clone,
    M: PolicyModeStore + Clone,
    P: EventPublisher + Clone,
    A: Authorizer,
{
    let actor = principal.actor(client.ip);
    if body.params.is_some() {
        return Err(invalid("params"));
    }
    let mode = body
        .mode
        .as_deref()
        .and_then(|mode| PolicyMode::parse(mode).ok())
        .ok_or_else(|| invalid("mode"))?;
    let policy = state.manage.set_policy_mode(&actor, &id, mode).await?;
    Ok(Json(policy.into()))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn parse(body: Value) -> Result<AssignmentScope, Value> {
        let request: ScopeRequest = serde_json::from_value(body).unwrap();
        request
            .scope()
            .map_err(|error| error.0.public_details()["fields"].clone())
    }

    const A: &str = "00000000-0000-0000-0000-00000000000a";
    const B: &str = "00000000-0000-0000-0000-00000000000b";

    fn id(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap()
    }

    #[test]
    fn keenam_jenis_cakupan_dengan_rujukannya() {
        let (a, b) = (id(A), id(B));
        let cases = [
            (json!({ "type": "tenant" }), AssignmentScope::Tenant),
            (
                json!({ "type": "exam", "exam_id": A }),
                AssignmentScope::Exam { exam_id: a },
            ),
            (
                json!({ "type": "exam_session", "exam_id": A, "session_slot_id": B }),
                AssignmentScope::ExamSession {
                    exam_id: a,
                    session_slot_id: b,
                },
            ),
            (
                json!({ "type": "exam_room", "exam_id": A, "room_id": B }),
                AssignmentScope::ExamRoom {
                    exam_id: a,
                    room_id: b,
                },
            ),
            (
                json!({ "type": "class", "class_id": A }),
                AssignmentScope::Class { class_id: a },
            ),
            (
                json!({ "type": "subject", "subject_id": A, "exam_id": null }),
                AssignmentScope::Subject { subject_id: a },
            ),
        ];
        for (body, expected) in cases {
            assert_eq!(parse(body.clone()), Ok(expected), "{body}");
        }
    }

    #[test]
    fn rujukan_kosong_salah_atau_berlebih_ditolak_sekaligus() {
        assert_eq!(
            parse(json!({ "type": "ruang" })),
            Err(json!([{ "field": "scope", "code": "invalid" }]))
        );
        assert_eq!(
            parse(json!({ "type": "exam_room", "room_id": "bukan-uuid", "class_id": A })),
            Err(json!([
                { "field": "scope.exam_id", "code": "required" },
                { "field": "scope.room_id", "code": "invalid" },
                { "field": "scope.class_id", "code": "invalid" },
            ]))
        );
        assert_eq!(
            parse(json!({ "type": "tenant", "subject_id": A })),
            Err(json!([{ "field": "scope.subject_id", "code": "invalid" }]))
        );
    }
}
