//! Guru dan staf (PRD MST-08, SET-05, 3.4; Q-109, Q-142). Lihat dengan `users:view`, ubah dengan
//! `users:manage`. `users:manage` boleh masuk peran kustom sedangkan `access:manage` terkunci,
//! sehingga membuat akun Admin Sekolah dan mengubah akun pemegang peran `is_locked` juga butuh
//! `access:manage`: tanpa itu izin terkunci dapat diperoleh lewat akun baru atau password baru.

use std::fmt;
use std::net::IpAddr;

use domain::audit::{Actor, AuditAction};
use domain::authz::RoleAssignmentId;
use domain::authz::catalog::perm;
use domain::identity::{SessionId, UserId, UserRole};
use domain::staff::{StaffName, StaffPassword, StaffUsername};
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared::error::AppError;
use shared::pagination::{Page, decode_cursor};
use uuid::Uuid;

use crate::accounts::{self, Listed};
use crate::identity::RevocationNotice;
use crate::master::Fields;
use crate::master::students::{DEFAULT_LIMIT, MAX_LIMIT, MAX_SEARCH_CHARS, given};
use crate::ports::accounts::LoginLocks;
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Action, Authorizer, Principal, Resource};
use crate::ports::identity::RevocationCache;
use crate::ports::platform::Passwords;
use crate::ports::realtime::EventPublisher;
use crate::ports::staff::{
    CreateStaffOutcome, NewStaff, Staff, StaffKey, StaffPatch, StaffPortError, StaffQuery,
    StaffRefusal, StaffStore,
};
use crate::rbac::{assigned, violation};

impl From<StaffPortError> for AppError {
    fn from(err: StaffPortError) -> Self {
        AppError::internal(err)
    }
}

/// Body `POST /admin/system-users`; field wajib yang tidak dikirim berupa string kosong.
/// `password` `None` atau kosong = dibuat server.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct CreateStaffInput {
    pub username: String,
    pub name: String,
    pub role: String,
    pub password: Option<String>,
}

impl fmt::Debug for CreateStaffInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateStaffInput")
            .field("username", &self.username)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

/// Body `PATCH /admin/system-users/{id}`; `None` = tidak diubah, `password` kosong = dibuat server.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct UpdateStaffInput {
    pub name: Option<String>,
    pub is_active: Option<bool>,
    pub password: Option<String>,
}

impl fmt::Debug for UpdateStaffInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateStaffInput")
            .field("name", &self.name)
            .field("is_active", &self.is_active)
            .field("password", &self.password.is_some())
            .finish()
    }
}

/// Saringan `GET /admin/system-users`, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListStaffInput {
    pub q: Option<String>,
    pub role: Option<String>,
    pub is_active: Option<String>,
    pub login_locked: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Akun setelah dibuat atau diubah.
#[derive(Clone, PartialEq, Eq)]
pub struct SavedStaff {
    pub staff: Staff,
    /// Password buatan server, tampil sekali; password yang diketik tidak dikembalikan (Q-142).
    pub generated_password: Option<String>,
}

impl fmt::Debug for SavedStaff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SavedStaff")
            .field("staff", &self.staff)
            .field("generated_password", &self.generated_password.is_some())
            .finish()
    }
}

/// Kunci cursor daftar staf ([`StaffKey`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StaffCursor {
    name: Option<String>,
    username: String,
}

/// Peran akun staf dari kode; `siswa` bukan staf.
fn staff_role(text: &str) -> Result<UserRole, ()> {
    UserRole::parse(text.trim())
        .ok()
        .filter(|role| *role != UserRole::Siswa)
        .ok_or(())
}

/// Password yang akan di-hash; `generated` = dibuat server.
struct ChosenPassword {
    text: String,
    generated: bool,
}

fn audit(actor: UserId, ip: IpAddr, action: AuditAction, id: UserId) -> AuditEntry {
    let mut entry = AuditEntry::new(Actor::User(actor), action, Some(ip));
    entry.resource_type = Some("user".to_owned());
    entry.resource_id = Some(id.to_string());
    entry
}

/// Entri `user:create` untuk `staff`.
pub(crate) fn create_audit(staff: &NewStaff) -> AuditEntry {
    let mut entry = audit(
        staff.created_by,
        staff.ip,
        AuditAction::UserCreate,
        staff.id,
    );
    entry
        .details
        .insert("role".to_owned(), json!(staff.role.as_str()));
    entry
}

/// Entri `user:update`: field yang diubah `patch`, tanpa nama dan password.
pub(crate) fn update_audit(
    actor: UserId,
    ip: IpAddr,
    id: UserId,
    patch: &StaffPatch,
) -> AuditEntry {
    let mut entry = audit(actor, ip, AuditAction::UserUpdate, id);
    if let Some(active) = patch.active {
        entry.details.insert("is_active".to_owned(), json!(active));
    }
    if patch.name.is_some() {
        entry.details.insert("name_changed".to_owned(), json!(true));
    }
    if patch.password_hash.is_some() {
        entry
            .details
            .insert("password_changed".to_owned(), json!(true));
    }
    entry
}

/// Kelola akun guru dan staf tenant.
#[derive(Clone)]
pub struct ManageStaff<S, H, R, P, L, A> {
    store: S,
    passwords: H,
    notice: RevocationNotice<R, P>,
    locks: L,
    authorizer: A,
}

impl<S, H, R, P, L, A> ManageStaff<S, H, R, P, L, A>
where
    S: StaffStore,
    H: Passwords,
    R: RevocationCache,
    P: EventPublisher,
    L: LoginLocks,
    A: Authorizer,
{
    pub fn new(
        store: S,
        passwords: H,
        notice: RevocationNotice<R, P>,
        locks: L,
        authorizer: A,
    ) -> Self {
        Self {
            store,
            passwords,
            notice,
            locks,
            authorizer,
        }
    }

    async fn permit(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    /// Password tidak dipangkas: hanya string kosong yang berarti "buatkan".
    fn choose_password(&self, fields: &mut Fields, text: &str) -> Option<ChosenPassword> {
        if text.is_empty() {
            return Some(ChosenPassword {
                text: self.passwords.generate(),
                generated: true,
            });
        }
        match StaffPassword::parse(text) {
            Ok(password) => Some(ChosenPassword {
                text: password.into_inner(),
                generated: false,
            }),
            Err(_) => {
                fields.push("password", "invalid");
                None
            }
        }
    }

    /// Hash dan, bila buatan server, teksnya untuk ditampilkan sekali.
    async fn hash(&self, password: ChosenPassword) -> Result<(String, Option<String>), AppError> {
        let shown = password.generated.then(|| password.text.clone());
        let hash = self
            .passwords
            .hash(password.text)
            .await
            .map_err(AppError::internal)?;
        Ok((hash, shown))
    }

    async fn notify(&self, who: &Principal, id: UserId, revoked: &[SessionId]) {
        self.notice.send(who.tenant, id, revoked).await;
    }

    /// Satu halaman akun staf yang belum dihapus, urut nama lalu username (Q-142).
    pub async fn list(
        &self,
        who: &Principal,
        input: ListStaffInput,
    ) -> Result<Page<Listed<Staff>>, AppError> {
        self.permit(who, perm::USERS_VIEW).await?;
        let mut fields = Fields::default();
        let search = given(input.q.as_deref()).map(str::to_owned);
        if search
            .as_ref()
            .is_some_and(|q| q.chars().count() > MAX_SEARCH_CHARS)
        {
            fields.push("q", "invalid");
        }
        let role = fields.optional("role", input.role.as_deref(), staff_role);
        let active = fields.optional("is_active", input.is_active.as_deref(), str::parse::<bool>);
        let locked_only = accounts::locked_only(&mut fields, input.login_locked.as_deref());
        let after = fields.optional("cursor", input.cursor.as_deref(), |cursor| {
            decode_cursor::<StaffCursor>(cursor).ok_or(())
        });
        let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
        if !(1..=MAX_LIMIT).contains(&limit) {
            fields.push("limit", "invalid");
        }
        fields.finish()?;
        let query = StaffQuery {
            search,
            role: role.flatten(),
            active: active.flatten(),
            usernames: accounts::locked_usernames(&self.locks, who.tenant, locked_only).await?,
            after: after.flatten().map(|cursor| StaffKey {
                name: cursor.name,
                username: cursor.username,
            }),
            fetch: limit.saturating_add(1),
        };
        let rows = self.store.list(who.tenant, &query).await?;
        let page = Page::from_rows(rows, limit, |staff| StaffCursor {
            name: staff.name.clone(),
            username: staff.username.clone(),
        });
        accounts::with_locks(&self.locks, who.tenant, page, |staff| &staff.username).await
    }

    /// Akun staf baru dengan profil dan penugasan peran awalnya.
    pub async fn create(
        &self,
        who: &Principal,
        input: CreateStaffInput,
    ) -> Result<SavedStaff, AppError> {
        self.permit(who, perm::USERS_MANAGE).await?;
        let mut fields = Fields::default();
        let username = fields.required("username", &input.username, StaffUsername::parse);
        let name = fields.required("name", &input.name, StaffName::parse);
        let role = fields.required("role", &input.role, staff_role);
        let password =
            self.choose_password(&mut fields, input.password.as_deref().unwrap_or_default());
        fields.finish()?;
        let (Some(username), Some(name), Some(role), Some(password)) =
            (username, name, role, password)
        else {
            return Err(AppError::internal("masukan staf tidak lengkap"));
        };
        if role == UserRole::AdminSekolah {
            self.permit(who, perm::ACCESS_MANAGE).await?;
        }
        let (password_hash, generated_password) = self.hash(password).await?;
        let staff = NewStaff {
            id: UserId::from_uuid(Uuid::now_v7()),
            username,
            name,
            role,
            password_hash,
            assignment: RoleAssignmentId::from_uuid(Uuid::now_v7()),
            created_by: who.user,
            ip: who.client_ip,
        };
        let entry = create_audit(&staff);
        match self.store.create(who.tenant, &staff, &entry).await? {
            CreateStaffOutcome::Created(staff) => Ok(SavedStaff {
                staff: *staff,
                generated_password,
            }),
            CreateStaffOutcome::UsernameTaken => {
                let mut fields = Fields::default();
                fields.push("username", "taken");
                fields.finish()?;
                Err(AppError::internal("penolakan staf tanpa field"))
            }
            CreateStaffOutcome::NotAssigned(outcome) => {
                assigned(outcome)?;
                Err(AppError::internal("penugasan awal staf tidak ditolak"))
            }
        }
    }

    /// Mengubah nama, status, atau password. Nonaktif dan ganti password mencabut semua sesi akun.
    pub async fn update(
        &self,
        who: &Principal,
        id: UserId,
        input: UpdateStaffInput,
    ) -> Result<SavedStaff, AppError> {
        self.permit(who, perm::USERS_MANAGE).await?;
        let mut fields = Fields::default();
        let name = input
            .name
            .as_deref()
            .and_then(|text| fields.required("name", text, StaffName::parse));
        let password = input
            .password
            .as_deref()
            .and_then(|text| self.choose_password(&mut fields, text));
        fields.finish()?;
        let (password_hash, generated_password) = match password {
            None => (None, None),
            Some(password) => {
                let (hash, shown) = self.hash(password).await?;
                (Some(hash), shown)
            }
        };
        let patch = StaffPatch {
            name,
            active: input.is_active,
            password_hash,
        };
        let entry = update_audit(who.user, who.client_ip, id, &patch);
        let mut outcome = self
            .store
            .update(who.tenant, id, &patch, false, &entry)
            .await?;
        if outcome == Err(StaffRefusal::LockedRole) {
            self.permit(who, perm::ACCESS_MANAGE).await?;
            outcome = self
                .store
                .update(who.tenant, id, &patch, true, &entry)
                .await?;
        }
        let updated = outcome.map_err(refusal)?;
        self.notify(who, id, &updated.revoked).await;
        Ok(SavedStaff {
            staff: updated.staff,
            generated_password,
        })
    }

    /// Soft delete; akun dinonaktifkan, sesinya dicabut, dan username-nya tetap terpakai (Q-142).
    pub async fn delete(&self, who: &Principal, id: UserId) -> Result<(), AppError> {
        self.permit(who, perm::USERS_MANAGE).await?;
        let entry = audit(who.user, who.client_ip, AuditAction::UserDelete, id);
        let mut outcome = self.store.delete(who.tenant, id, false, &entry).await?;
        if outcome == Err(StaffRefusal::LockedRole) {
            self.permit(who, perm::ACCESS_MANAGE).await?;
            outcome = self.store.delete(who.tenant, id, true, &entry).await?;
        }
        let revoked = outcome.map_err(refusal)?;
        self.notify(who, id, &revoked).await;
        Ok(())
    }
}

/// Penolakan store menjadi galat; peran terkunci sudah diperiksa pemanggil.
fn refusal(refusal: StaffRefusal) -> AppError {
    match refusal {
        StaffRefusal::NotFound => AppError::not_found("user"),
        StaffRefusal::Constraint(code) => violation(code, None),
        StaffRefusal::LockedRole => AppError::internal("peran terkunci setelah izin diperiksa"),
    }
}

#[cfg(test)]
mod tests;
