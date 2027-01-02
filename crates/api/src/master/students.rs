//! F1-02.1: `/api/v1/admin/students` (PRD MST-01, AUTH-10, 9; Q-114). Rute dideklarasikan
//! `.perm(master:view)` untuk baca dan `.perm(master:manage)` untuk ubah (BE §9.9); use case tetap
//! memutuskan lewat `Authorizer`. Password Kartu Login tidak pernah ada di respons.

use std::fmt;
use std::sync::Arc;

use application::accounts::Listed;
use application::master::students::{
    CreateStudentInput, ListStudentsInput, ManageStudents, UpdateStudentInput,
};
use application::media_url::MediaUrls;
use application::ports::accounts::LoginLocks;
use application::ports::authz::Authorizer;
use application::ports::students::{CardCredentials, Student, StudentSessions, StudentStore};
use axum::Json;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use domain::authz::catalog::perm::{MASTER_MANAGE, MASTER_VIEW};
use domain::student::StudentId;
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use shared::pagination::Page;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::nullable;
use crate::access::{parse_limit, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, delete, get, patch, post};

/// Dependensi rute siswa.
pub struct StudentState<S, C, X, L, A> {
    manage: Arc<ManageStudents<S, C, X, L, A>>,
    authenticator: Authenticator,
    urls: MediaUrls,
}

impl<S, C, X, L, A> Clone for StudentState<S, C, X, L, A> {
    fn clone(&self) -> Self {
        Self {
            manage: Arc::clone(&self.manage),
            authenticator: self.authenticator.clone(),
            urls: self.urls.clone(),
        }
    }
}

impl<S, C, X, L, A> StudentState<S, C, X, L, A>
where
    S: StudentStore,
    C: CardCredentials,
    X: StudentSessions,
    L: LoginLocks,
    A: Authorizer,
{
    pub fn new(
        manage: ManageStudents<S, C, X, L, A>,
        authenticator: Authenticator,
        urls: MediaUrls,
    ) -> Self {
        Self {
            manage: Arc::new(manage),
            authenticator,
            urls,
        }
    }

    /// Penerbit URL foto untuk respons ke staf di `tenant` (BE §14; Q-123).
    fn photos(&self, tenant: TenantId) -> PhotoUrls<'_> {
        PhotoUrls {
            urls: &self.urls,
            tenant,
            now: OffsetDateTime::now_utc(),
        }
    }
}

/// URL foto siswa bertanda tangan, berlaku 60 menit untuk staf.
struct PhotoUrls<'a> {
    urls: &'a MediaUrls,
    tenant: TenantId,
    now: OffsetDateTime,
}

impl<S, C, X, L, A> FromRef<StudentState<S, C, X, L, A>> for Authenticator {
    fn from_ref(state: &StudentState<S, C, X, L, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/students`.
pub fn routes<S, C, X, L, A>(state: StudentState<S, C, X, L, A>) -> RouteTable
where
    S: StudentStore + 'static,
    C: CardCredentials + 'static,
    X: StudentSessions + 'static,
    L: LoginLocks + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/students")
                .perm(MASTER_VIEW)
                .handler(list_students::<S, C, X, L, A>),
        )
        .register(
            post("/api/v1/admin/students")
                .perm(MASTER_MANAGE)
                .handler(create_student::<S, C, X, L, A>),
        )
        .register(
            patch("/api/v1/admin/students/{id}")
                .perm(MASTER_MANAGE)
                .handler(update_student::<S, C, X, L, A>),
        )
        .register(
            delete("/api/v1/admin/students/{id}")
                .perm(MASTER_MANAGE)
                .handler(delete_student::<S, C, X, L, A>),
        )
        .with_state(state)
}

/// ID siswa dari path; teks yang bukan UUID menjadi UUID nol sehingga dijawab `not_found`.
fn student_id(text: &str) -> StudentId {
    StudentId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

/// Satu siswa. Password Kartu Login tidak pernah dikembalikan (Q-114).
#[derive(Debug, Serialize, ToSchema)]
pub struct StudentResponse {
    pub id: String,
    /// ID akun login siswa.
    pub user_id: String,
    pub username: String,
    /// 10 digit, atau `null`.
    pub nisn: Option<String>,
    pub name: String,
    pub religion: Option<String>,
    pub class_id: String,
    /// Kode kelas; tetap terisi bila kelas sudah dihapus dari master.
    pub class_code: String,
    pub session_slot_id: Option<String>,
    /// Nama sesi; tetap terisi bila sesi sudah dihapus dari master.
    pub session_slot_name: Option<String>,
    pub room_id: Option<String>,
    /// Nama ruang; tetap terisi bila ruang sudah dihapus dari master.
    pub room_name: Option<String>,
    /// Status akun: `active`, `inactive`, atau `blocked_violation`.
    pub status: &'static str,
    /// URL foto bertanda tangan, berlaku 60 menit (BE §14); `null` bila siswa belum punya foto.
    pub photo_url: Option<String>,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(format = DateTime)]
    pub updated_at: String,
}

impl StudentResponse {
    fn new(student: Student, photos: &PhotoUrls<'_>) -> Self {
        Self {
            id: student.id.to_string(),
            user_id: student.user_id.to_string(),
            username: student.username,
            nisn: student.nisn,
            name: student.name,
            religion: student.religion,
            class_id: student.class_id.to_string(),
            class_code: student.class_code,
            session_slot_id: student.session_slot_id.map(|id| id.to_string()),
            session_slot_name: student.session_slot_name,
            room_id: student.room_id.map(|id| id.to_string()),
            room_name: student.room_name,
            status: student.status.as_str(),
            photo_url: student
                .photo_asset_id
                .map(|photo| photos.urls.for_staff(photos.tenant, photo, photos.now).url),
            created_at: timestamp(student.created_at),
            updated_at: timestamp(student.updated_at),
        }
    }
}

/// Satu siswa di daftar.
#[derive(Debug, Serialize, ToSchema)]
pub struct ListedStudentResponse {
    #[serde(flatten)]
    pub student: StudentResponse,
    /// Login siswa sedang ditolak karena 5 kali salah password; dibuka lewat
    /// `POST /admin/users/unlock` atau berakhir sendiri 15 menit kemudian.
    pub login_locked: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StudentsResponse {
    /// Belum dihapus, urut tingkat dan kode kelas lalu nama.
    pub items: Vec<ListedStudentResponse>,
    /// Kirim sebagai `cursor` untuk halaman berikutnya; `null` bila sudah habis.
    pub next_cursor: Option<String>,
}

impl StudentsResponse {
    fn new(page: Page<Listed<Student>>, photos: &PhotoUrls<'_>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(|listed| ListedStudentResponse {
                    student: StudentResponse::new(listed.account, photos),
                    login_locked: listed.login_locked,
                })
                .collect(),
            next_cursor: page.next_cursor,
        }
    }
}

/// Saringan dan paginasi `GET /admin/students` (Q-114).
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(default)]
#[into_params(parameter_in = Query)]
pub struct StudentListQuery {
    /// Mencari di nama, username, atau NISN (tanpa membedakan huruf besar/kecil), maks. 100 karakter.
    pub q: Option<String>,
    pub class_id: Option<String>,
    pub session_slot_id: Option<String>,
    pub room_id: Option<String>,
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
pub struct CreateStudentRequest {
    /// Wajib, 3–50 karakter `A–Z a–z 0–9 . _ -` setelah dipangkas; unik per tenant di antara semua
    /// akun tanpa membedakan huruf besar/kecil.
    #[schema(example = "ani.lestari")]
    pub username: String,
    /// Opsional, tepat 10 digit, unik per tenant di antara siswa yang belum dihapus.
    #[schema(example = "0012345678")]
    pub nisn: Option<String>,
    /// Wajib, 1–100 karakter setelah dipangkas.
    #[schema(example = "Ani Lestari")]
    pub name: String,
    /// Opsional; harus sama persis dengan salah satu agama di pengaturan tenant.
    #[schema(example = "Islam")]
    pub religion: Option<String>,
    /// Wajib; kelas yang belum dihapus.
    pub class_id: String,
    /// Opsional; sesi ujian yang belum dihapus.
    pub session_slot_id: Option<String>,
    /// Opsional; ruang ujian yang belum dihapus.
    pub room_id: Option<String>,
    /// Password Kartu Login, 6–64 karakter; kosong atau tidak dikirim = dibuat server (8 karakter).
    pub password: Option<String>,
}

impl fmt::Debug for CreateStudentRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateStudentRequest")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

/// Body `PATCH`. Field yang tidak dikirim tidak diubah; `null` mengosongkan field opsional.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UpdateStudentRequest {
    pub username: Option<String>,
    #[serde(deserialize_with = "nullable")]
    #[schema(value_type = Option<String>)]
    pub nisn: Option<Option<String>>,
    pub name: Option<String>,
    #[serde(deserialize_with = "nullable")]
    #[schema(value_type = Option<String>)]
    pub religion: Option<Option<String>>,
    pub class_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    #[schema(value_type = Option<String>)]
    pub session_slot_id: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    #[schema(value_type = Option<String>)]
    pub room_id: Option<Option<String>>,
    /// `false` menonaktifkan akun dan mencabut sesinya; `true` mengaktifkan akun yang `inactive`.
    pub is_active: Option<bool>,
}

/// Siswa tenant, satu halaman.
#[utoipa::path(
    get,
    path = "/api/v1/admin/students",
    tag = "master",
    security(("bearer" = [])),
    params(StudentListQuery),
    responses(
        (status = 200, description = "Satu halaman siswa.", body = StudentsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:view`, `validation_failed` (`invalid` untuk `q`, `class_id`, `session_slot_id`, `room_id`, `login_locked`, `cursor`, `limit`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_students<S, C, X, L, A>(
    State(state): State<StudentState<S, C, X, L, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<StudentListQuery>,
) -> Result<Json<StudentsResponse>, ApiError>
where
    S: StudentStore,
    C: CardCredentials,
    X: StudentSessions,
    L: LoginLocks,
    A: Authorizer,
{
    let input = ListStudentsInput {
        limit: parse_limit(query.limit.as_deref())?,
        q: query.q,
        class_id: query.class_id,
        session_slot_id: query.session_slot_id,
        room_id: query.room_id,
        login_locked: query.login_locked,
        cursor: query.cursor,
    };
    let who = principal.actor(client.ip);
    let page = state.manage.list(&who, input).await?;
    Ok(Json(StudentsResponse::new(page, &state.photos(who.tenant))))
}

/// Membuat siswa beserta akun login peran `siswa` (Q-114).
#[utoipa::path(
    post,
    path = "/api/v1/admin/students",
    tag = "master",
    security(("bearer" = [])),
    request_body = CreateStudentRequest,
    responses(
        (status = 201, description = "Siswa dibuat.", body = StudentResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `validation_failed` (`required`, `invalid`, `taken` untuk `username`; `invalid`, `taken` untuk `nisn`; `required`, `invalid` untuk `name` dan `class_id`; `invalid` untuk `religion`, `session_slot_id`, `room_id`, `password`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn create_student<S, C, X, L, A>(
    State(state): State<StudentState<S, C, X, L, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<CreateStudentRequest>,
) -> Result<(StatusCode, Json<StudentResponse>), ApiError>
where
    S: StudentStore,
    C: CardCredentials,
    X: StudentSessions,
    L: LoginLocks,
    A: Authorizer,
{
    let input = CreateStudentInput {
        username: body.username,
        nisn: body.nisn,
        name: body.name,
        religion: body.religion,
        class_id: body.class_id,
        session_slot_id: body.session_slot_id,
        room_id: body.room_id,
        password: body.password,
    };
    let who = principal.actor(client.ip);
    let student = state.manage.create(&who, input).await?;
    let photos = state.photos(who.tenant);
    Ok((
        StatusCode::CREATED,
        Json(StudentResponse::new(student, &photos)),
    ))
}

/// Mengubah data siswa atau status akunnya.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/students/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID siswa.")),
    request_body = UpdateStudentRequest,
    responses(
        (status = 200, description = "Siswa setelah diubah.", body = StudentResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`student`), `validation_failed` (kode sama dengan `POST`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn update_student<S, C, X, L, A>(
    State(state): State<StudentState<S, C, X, L, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateStudentRequest>,
) -> Result<Json<StudentResponse>, ApiError>
where
    S: StudentStore,
    C: CardCredentials,
    X: StudentSessions,
    L: LoginLocks,
    A: Authorizer,
{
    let input = UpdateStudentInput {
        username: body.username,
        nisn: body.nisn,
        name: body.name,
        religion: body.religion,
        class_id: body.class_id,
        session_slot_id: body.session_slot_id,
        room_id: body.room_id,
        is_active: body.is_active,
    };
    let who = principal.actor(client.ip);
    let student = state.manage.update(&who, student_id(&id), input).await?;
    Ok(Json(StudentResponse::new(
        student,
        &state.photos(who.tenant),
    )))
}

/// Menghapus siswa (soft delete); akunnya dinonaktifkan dan sesinya dicabut (Q-114).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/students/{id}",
    tag = "master",
    security(("bearer" = [])),
    params(("id" = String, Path, description = "ID siswa.")),
    responses(
        (status = 204, description = "Siswa dihapus."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `master:manage`, `not_found` (`student`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn delete_student<S, C, X, L, A>(
    State(state): State<StudentState<S, C, X, L, A>>,
    principal: Principal,
    Client(client): Client,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError>
where
    S: StudentStore,
    C: CardCredentials,
    X: StudentSessions,
    L: LoginLocks,
    A: Authorizer,
{
    state
        .manage
        .delete(&principal.actor(client.ip), student_id(&id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
