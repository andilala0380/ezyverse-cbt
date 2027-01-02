//! F1-03.1: guru dan staf `/api/v1/admin/system-users` (PRD MST-08, SET-05, 9; Q-109, Q-142). Rute
//! dideklarasikan `.perm(users:view)` untuk baca dan `.perm(users:manage)` untuk ubah (BE §9.9);
//! use case tetap memutuskan lewat `Authorizer`, termasuk `access:manage` untuk akun berperan
//! terkunci. Hanya password buatan server yang pernah ada di respons, sekali saat dibuat.

use std::fmt;
use std::sync::Arc;

use application::accounts::Listed;
use application::ports::accounts::LoginLocks;
use application::ports::authz::Authorizer;
use application::ports::identity::RevocationCache;
use application::ports::platform::Passwords;
use application::ports::realtime::EventPublisher;
use application::ports::staff::{Staff, StaffStore};
use application::staff::{
    CreateStaffInput, ListStaffInput, ManageStaff, SavedStaff, UpdateStaffInput,
};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{USERS_MANAGE, USERS_VIEW};
use domain::identity::UserId;
use serde::{Deserialize, Serialize};
use shared::pagination::Page;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{parse_limit, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, delete, get, patch, post};

/// Dependensi rute guru dan staf.
pub struct StaffState<S, H, R, P, L, A> {
    manage: Arc<ManageStaff<S, H, R, P, L, A>>,
    authenticator: Authenticator,
}

impl<S, H, R, P, L, A> Clone for StaffState<S, H, R, P, L, A> {
    fn clone(&self) -> Self {
        Self {
            manage: Arc::clone(&self.manage),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, H, R, P, L, A> StaffState<S, H, R, P, L, A> {
    pub fn new(manage: ManageStaff<S, H, R, P, L, A>, authenticator: Authenticator) -> Self {
        Self {
            manage: Arc::new(manage),
            authenticator,
        }
    }
}

impl<S, H, R, P, L, A> FromRef<StaffState<S, H, R, P, L, A>> for Authenticator {
    fn from_ref(state: &StaffState<S, H, R, P, L, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/system-users`.
pub fn routes<S, H, R, P, L, A>(state: StaffState<S, H, R, P, L, A>) -> RouteTable
where
    S: StaffStore + 'static,
    H: Passwords + 'static,
    R: RevocationCache + 'static,
    P: EventPublisher + 'static,
    L: LoginLocks + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/system-users")
                .perm(USERS_VIEW)
                .handler(list_staff::<S, H, R, P, L, A>),
        )
        .register(
            post("/api/v1/admin/system-users")
                .perm(USERS_MANAGE)
                .handler(create_staff::<S, H, R, P, L, A>),
        )
        .register(
            patch("/api/v1/admin/system-users/{id}")
                .perm(USERS_MANAGE)
                .handler(update_staff::<S, H, R, P, L, A>),
        )
        .register(
            delete("/api/v1/admin/system-users/{id}")
                .perm(USERS_MANAGE)
                .handler(delete_staff::<S, H, R, P, L, A>),
        )
        .with_state(state)
}

/// ID akun dari path; teks yang bukan UUID menjadi UUID nol sehingga dijawab `not_found`.
fn user_id(text: &str) -> UserId {
    UserId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Satu akun guru atau staf, tanpa password.
#[derive(Debug, Serialize, ToSchema)]
pub struct StaffResponse {
    /// ID akun login, sama dengan `user_id` di Kontrol Akses.
    pub id: String,
    pub username: String,
    /// `null` bila akun belum punya nama (misalnya admin pertama).
    pub name: Option<String>,
    /// Peran saat akun dibuat. Penugasan sesudahnya ada di Kontrol Akses.
    pub role: &'static str,
    /// Status akun: `active`, `inactive`, atau `blocked_violation`.
    pub status: &'static str,
    /// Admin utama sekolah: tidak dapat dinonaktifkan atau dihapus.
    pub is_primary: bool,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl From<Staff> for StaffResponse {
    fn from(staff: Staff) -> Self {
        Self {
            id: staff.id.to_string(),
            username: staff.username,
            name: staff.name,
            role: staff.role.as_str(),
            status: staff.status.as_str(),
            is_primary: staff.primary,
            created_at: timestamp(staff.created_at),
            updated_at: timestamp(staff.updated_at),
        }
    }
}

/// Akun setelah dibuat atau diubah.
#[derive(Serialize, ToSchema)]
pub struct SavedStaffResponse {
    #[serde(flatten)]
    pub staff: StaffResponse,
    /// Password buatan server, hanya tampil di respons ini; `null` bila password diketik atau tidak
    /// diganti.
    pub generated_password: Option<String>,
}

impl fmt::Debug for SavedStaffResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SavedStaffResponse")
            .field("staff", &self.staff)
            .finish_non_exhaustive()
    }
}

impl From<SavedStaff> for SavedStaffResponse {
    fn from(saved: SavedStaff) -> Self {
        Self {
            staff: saved.staff.into(),
            generated_password: saved.generated_password,
        }
    }
}

/// Satu akun di daftar.
#[derive(Debug, Serialize, ToSchema)]
pub struct ListedStaffResponse {
    #[serde(flatten)]
    pub staff: StaffResponse,
    /// Login akun sedang ditolak karena 5 kali salah password; dibuka lewat
    /// `POST /admin/users/unlock` atau berakhir sendiri 15 menit kemudian.
    pub login_locked: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StaffListResponse {
    /// Belum dihapus, urut nama lalu username; akun tanpa nama di akhir.
    pub items: Vec<ListedStaffResponse>,
    /// Kirim sebagai `cursor` untuk halaman berikutnya; `null` bila sudah habis.
    pub next_cursor: Option<String>,
}

impl From<Page<Listed<Staff>>> for StaffListResponse {
    fn from(page: Page<Listed<Staff>>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(|listed| ListedStaffResponse {
                    staff: listed.account.into(),
                    login_locked: listed.login_locked,
                })
                .collect(),
            next_cursor: page.next_cursor,
        }
    }
}

/// Saringan dan paginasi `GET /admin/system-users` (Q-142).
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct StaffListQuery {
    /// Mencari di nama atau username (tanpa membedakan huruf besar/kecil), maks. 100 karakter.
    pub q: Option<String>,
    /// Peran saat akun dibuat.
    pub role: Option<String>,
    /// `true` = hanya akun `active`, `false` = selain itu.
    pub is_active: Option<String>,
    /// Hanya `true`: akun yang loginnya sedang terkunci karena salah password berulang.
    pub login_locked: Option<String>,
    /// `next_cursor` halaman sebelumnya.
    pub cursor: Option<String>,
    /// 1 s.d. 100, bawaan 25.
    pub limit: Option<String>,
}

/// Body `POST`. Field yang tidak dikirim dianggap kosong.
#[derive(Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct CreateStaffRequest {
    /// Wajib, 3–50 karakter `A–Z a–z 0–9 . _ -` setelah dipangkas; unik per tenant di antara semua
    /// akun tanpa membedakan huruf besar/kecil. Tidak dapat diubah.
    #[schema(example = "budi.santoso")]
    pub username: String,
    /// Wajib, 1–100 karakter setelah dipangkas.
    #[schema(example = "Budi Santoso")]
    pub name: String,
    /// Wajib: `admin_sekolah` (butuh `access:manage`), `operator`, `koordinator_kurikulum`, `guru`,
    /// `proktor`, atau `pengawas`.
    #[schema(example = "guru")]
    pub role: String,
    /// 8–64 karakter; kosong atau tidak dikirim = dibuat server.
    pub password: Option<String>,
}

impl fmt::Debug for CreateStaffRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateStaffRequest")
            .field("username", &self.username)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

/// Body `PATCH`. Field yang tidak dikirim tidak diubah.
#[derive(Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdateStaffRequest {
    pub name: Option<String>,
    /// `false` menonaktifkan akun dan mencabut sesinya; `true` mengaktifkan akun yang `inactive`.
    pub is_active: Option<bool>,
    /// Password baru 8–64 karakter; string kosong = dibuat server. Mencabut semua sesi akun.
    pub password: Option<String>,
}

impl fmt::Debug for UpdateStaffRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateStaffRequest")
            .field("name", &self.name)
            .field("is_active", &self.is_active)
            .finish_non_exhaustive()
    }
}

/// Akun guru dan staf tenant, satu halaman. Akun siswa tidak termasuk.
#[utoipa::path(
    get,
    path = "/api/v1/admin/system-users",
    tag = "staff",
    security(("bearer" = [])),
    params(StaffListQuery),
    responses(
        (status = 200, description = "Satu halaman akun staf.", body = StaffListResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `users:view`, `validation_failed` (`invalid` untuk `q`, `role`, `is_active`, `login_locked`, `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_staff<S, H, R, P, L, A>(
    State(state): State<StaffState<S, H, R, P, L, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<StaffListQuery>,
) -> Result<Json<StaffListResponse>, ApiError>
where
    S: StaffStore,
    H: Passwords,
    R: RevocationCache,
    P: EventPublisher,
    L: LoginLocks,
    A: Authorizer,
{
    let input = ListStaffInput {
        limit: parse_limit(query.limit.as_deref())?,
        q: query.q,
        role: query.role,
        is_active: query.is_active,
        login_locked: query.login_locked,
        cursor: query.cursor,
    };
    let page = state
        .manage
        .list(&principal.actor(client.ip), input)
        .await?;
    Ok(Json(page.into()))
}

/// Membuat akun staf beserta penugasan peran awalnya bercakupan seluruh sekolah (Q-142).
#[utoipa::path(
    post,
    path = "/api/v1/admin/system-users",
    tag = "staff",
    security(("bearer" = [])),
    request_body = CreateStaffRequest,
    responses(
        (status = 201, description = "Akun dibuat.", body = SavedStaffResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `users:manage`, atau tanpa `access:manage` untuk peran `admin_sekolah`; `validation_failed` (`required`, `invalid`, `taken` untuk `username`; `required`, `invalid` untuk `name` dan `role`; `invalid` untuk `password`); `constraint_violation` (`cardinality_max_active`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_staff<S, H, R, P, L, A>(
    State(state): State<StaffState<S, H, R, P, L, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateStaffRequest>,
) -> Result<(StatusCode, Json<SavedStaffResponse>), ApiError>
where
    S: StaffStore,
    H: Passwords,
    R: RevocationCache,
    P: EventPublisher,
    L: LoginLocks,
    A: Authorizer,
{
    let input = CreateStaffInput {
        username: body.username,
        name: body.name,
        role: body.role,
        password: body.password,
    };
    let saved = state
        .manage
        .create(&principal.actor(client.ip), input)
        .await?;
    Ok((StatusCode::CREATED, Json(saved.into())))
}

/// Mengubah nama, status, atau password akun staf. Peran diubah lewat Kontrol Akses.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/system-users/{id}",
    tag = "staff",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID akun.")),
    request_body = UpdateStaffRequest,
    responses(
        (status = 200, description = "Akun setelah diubah.", body = SavedStaffResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `users:manage`, atau tanpa `access:manage` untuk akun berperan terkunci; `not_found` (`user`); `validation_failed` (kode sama dengan `POST`); `constraint_violation` (`self_account`, `primary_admin`, `cardinality_min_active`, `cardinality_max_active`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_staff<S, H, R, P, L, A>(
    State(state): State<StaffState<S, H, R, P, L, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateStaffRequest>,
) -> Result<Json<SavedStaffResponse>, ApiError>
where
    S: StaffStore,
    H: Passwords,
    R: RevocationCache,
    P: EventPublisher,
    L: LoginLocks,
    A: Authorizer,
{
    let input = UpdateStaffInput {
        name: body.name,
        is_active: body.is_active,
        password: body.password,
    };
    let saved = state
        .manage
        .update(&principal.actor(client.ip), user_id(&id), input)
        .await?;
    Ok(Json(saved.into()))
}

/// Menghapus akun staf (soft delete); akunnya dinonaktifkan dan sesinya dicabut (Q-142).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/system-users/{id}",
    tag = "staff",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID akun.")),
    responses(
        (status = 204, description = "Akun dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `users:manage`, atau tanpa `access:manage` untuk akun berperan terkunci; `not_found` (`user`); `constraint_violation` (`self_account`, `primary_admin`, `cardinality_min_active`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_staff<S, H, R, P, L, A>(
    State(state): State<StaffState<S, H, R, P, L, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: StaffStore,
    H: Passwords,
    R: RevocationCache,
    P: EventPublisher,
    L: LoginLocks,
    A: Authorizer,
{
    state
        .manage
        .delete(&principal.actor(client.ip), user_id(&id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
