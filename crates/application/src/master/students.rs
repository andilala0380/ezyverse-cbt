//! Siswa (PRD MST-01, AUTH-10, 3.4, 9; Q-114). Lihat dengan `master:view`, ubah dengan
//! `master:manage`. Password Kartu Login diketik admin atau dibuat server, lalu hanya disimpan
//! sebagai hash (login) dan ciphertext (cetak ulang, BE §8.6); tidak pernah dikembalikan.

use std::fmt;

use domain::authz::catalog::perm;
use domain::identity::UserId;
use domain::master::{ClassId, RoomId, SessionSlotId};
use domain::student::{CardPassword, Nisn, StudentId, StudentName, StudentUsername};
use serde::{Deserialize, Serialize};
use shared::error::AppError;
use shared::pagination::{Page, decode_cursor};
use uuid::Uuid;

use super::Fields;
use crate::accounts::{self, Listed};
use crate::ports::accounts::LoginLocks;
use crate::ports::authz::{Action, Authorizer, Principal, Resource};
use crate::ports::students::{
    CardCredentials, CreateStudentOutcome, DeleteStudentOutcome, NewStudent, Student,
    StudentConflict, StudentKey, StudentPatch, StudentPortError, StudentQuery, StudentSessions,
    StudentStore, UpdateStudentOutcome,
};

impl From<StudentPortError> for AppError {
    fn from(err: StudentPortError) -> Self {
        AppError::internal(err)
    }
}

/// `limit` bila tidak dikirim (Q-114).
pub const DEFAULT_LIMIT: u32 = 25;
/// `limit` terbesar (Q-114).
pub const MAX_LIMIT: u32 = 100;
/// Panjang kata kunci pencarian terbesar.
pub const MAX_SEARCH_CHARS: usize = 100;

/// Body `POST /admin/students`; field wajib yang tidak dikirim berupa string kosong, field opsional
/// kosong atau `None` = tidak diisi. `password` kosong = dibuat server.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct CreateStudentInput {
    pub username: String,
    pub nisn: Option<String>,
    pub name: String,
    pub religion: Option<String>,
    pub class_id: String,
    pub session_slot_id: Option<String>,
    pub room_id: Option<String>,
    pub password: Option<String>,
}

impl fmt::Debug for CreateStudentInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateStudentInput")
            .field("username", &self.username)
            .field("class_id", &self.class_id)
            .finish_non_exhaustive()
    }
}

/// Body `PATCH /admin/students/{id}`; `None` = tidak diubah, `Some(None)` atau string kosong
/// mengosongkan field opsional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateStudentInput {
    pub username: Option<String>,
    pub nisn: Option<Option<String>>,
    pub name: Option<String>,
    pub religion: Option<Option<String>>,
    pub class_id: Option<String>,
    pub session_slot_id: Option<Option<String>>,
    pub room_id: Option<Option<String>>,
    pub is_active: Option<bool>,
}

/// Saringan `GET /admin/students`, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListStudentsInput {
    pub q: Option<String>,
    pub class_id: Option<String>,
    pub session_slot_id: Option<String>,
    pub room_id: Option<String>,
    pub login_locked: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Kunci cursor daftar siswa ([`StudentKey`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StudentCursor {
    grade_level: u8,
    class_code: String,
    name: String,
    id: u128,
}

impl StudentCursor {
    fn of(student: &Student) -> Self {
        let key = student.key();
        Self {
            grade_level: key.grade_level,
            class_code: key.class_code,
            name: key.name,
            id: key.id.as_uuid().as_u128(),
        }
    }

    fn key(self) -> StudentKey {
        StudentKey {
            grade_level: self.grade_level,
            class_code: self.class_code,
            name: self.name,
            id: StudentId::from_uuid(Uuid::from_u128(self.id)),
        }
    }
}

/// Teks opsional: `None` atau kosong setelah dipangkas = tidak diisi.
pub(crate) fn given(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

impl Fields {
    pub(crate) fn required<T, E>(
        &mut self,
        field: &str,
        text: &str,
        parse: impl FnOnce(&str) -> Result<T, E>,
    ) -> Option<T> {
        if text.trim().is_empty() {
            self.push(field, "required");
            return None;
        }
        let value = parse(text).ok();
        if value.is_none() {
            self.push(field, "invalid");
        }
        value
    }

    /// `Some(None)` bila tidak diisi; `None` bila tidak sah.
    pub(crate) fn optional<T, E>(
        &mut self,
        field: &str,
        text: Option<&str>,
        parse: impl FnOnce(&str) -> Result<T, E>,
    ) -> Option<Option<T>> {
        match given(text).map(parse).transpose() {
            Ok(value) => Some(value),
            Err(_) => {
                self.push(field, "invalid");
                None
            }
        }
    }

    fn religion(&mut self, text: Option<&str>, allowed: &[String]) -> Option<Option<String>> {
        self.optional("religion", text, |religion| {
            allowed
                .iter()
                .find(|known| known.as_str() == religion)
                .cloned()
                .ok_or(())
        })
    }

    fn reject(&mut self, conflicts: &[StudentConflict]) {
        for conflict in conflicts {
            let (field, code) = conflict.field();
            self.push(field, code);
        }
    }
}

fn uuid(text: &str) -> Result<Uuid, uuid::Error> {
    Uuid::parse_str(text.trim())
}

/// Kelola siswa tenant.
#[derive(Clone)]
pub struct ManageStudents<S, C, X, L, A> {
    store: S,
    credentials: C,
    sessions: X,
    locks: L,
    authorizer: A,
}

impl<S, C, X, L, A> ManageStudents<S, C, X, L, A>
where
    S: StudentStore,
    C: CardCredentials,
    X: StudentSessions,
    L: LoginLocks,
    A: Authorizer,
{
    pub fn new(store: S, credentials: C, sessions: X, locks: L, authorizer: A) -> Self {
        Self {
            store,
            credentials,
            sessions,
            locks,
            authorizer,
        }
    }

    async fn permit(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    /// Satu halaman siswa yang belum dihapus, urut kelas lalu nama (Q-114).
    pub async fn list(
        &self,
        who: &Principal,
        input: ListStudentsInput,
    ) -> Result<Page<Listed<Student>>, AppError> {
        self.permit(who, perm::MASTER_VIEW).await?;
        let mut fields = Fields::default();
        let search = given(input.q.as_deref()).map(str::to_owned);
        if search
            .as_ref()
            .is_some_and(|q| q.chars().count() > MAX_SEARCH_CHARS)
        {
            fields.push("q", "invalid");
        }
        let class_id = fields.optional("class_id", input.class_id.as_deref(), uuid);
        let session_slot_id =
            fields.optional("session_slot_id", input.session_slot_id.as_deref(), uuid);
        let room_id = fields.optional("room_id", input.room_id.as_deref(), uuid);
        let locked_only = accounts::locked_only(&mut fields, input.login_locked.as_deref());
        let after = match input.cursor.as_deref() {
            None => Some(None),
            Some(cursor) => match decode_cursor::<StudentCursor>(cursor) {
                Some(cursor) => Some(Some(cursor.key())),
                None => {
                    fields.push("cursor", "invalid");
                    None
                }
            },
        };
        let limit = match input.limit {
            None => Some(DEFAULT_LIMIT),
            Some(limit) if (1..=MAX_LIMIT).contains(&limit) => Some(limit),
            Some(_) => {
                fields.push("limit", "invalid");
                None
            }
        };
        fields.finish()?;
        let (Some(class_id), Some(session_slot_id), Some(room_id), Some(after), Some(limit)) =
            (class_id, session_slot_id, room_id, after, limit)
        else {
            return Err(AppError::internal("saringan siswa tidak lengkap"));
        };
        let query = StudentQuery {
            search,
            class_id: class_id.map(ClassId::from_uuid),
            session_slot_id: session_slot_id.map(SessionSlotId::from_uuid),
            room_id: room_id.map(RoomId::from_uuid),
            usernames: accounts::locked_usernames(&self.locks, who.tenant, locked_only).await?,
            after,
            fetch: limit.saturating_add(1),
        };
        let rows = self.store.list(who.tenant, &query).await?;
        let page = Page::from_rows(rows, limit, StudentCursor::of);
        accounts::with_locks(&self.locks, who.tenant, page, |student| &student.username).await
    }

    /// Siswa baru beserta akun loginnya. Password Kartu Login tidak dikembalikan (Q-114).
    pub async fn create(
        &self,
        who: &Principal,
        input: CreateStudentInput,
    ) -> Result<Student, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let religions = self.store.religions(who.tenant).await?;
        let mut fields = Fields::default();
        let username = fields.required("username", &input.username, StudentUsername::parse);
        let nisn = fields.optional("nisn", input.nisn.as_deref(), Nisn::parse);
        let name = fields.required("name", &input.name, StudentName::parse);
        let religion = fields.religion(input.religion.as_deref(), &religions);
        let class_id = fields.required("class_id", &input.class_id, uuid);
        let session_slot_id =
            fields.optional("session_slot_id", input.session_slot_id.as_deref(), uuid);
        let room_id = fields.optional("room_id", input.room_id.as_deref(), uuid);
        // Password tidak dipangkas: hanya string kosong yang berarti "buatkan".
        let password = match input.password.as_deref().filter(|p| !p.is_empty()) {
            None => Some(self.credentials.generate()),
            Some(text) => {
                let password = CardPassword::parse(text).ok();
                if password.is_none() {
                    fields.push("password", "invalid");
                }
                password
            }
        };
        fields.finish()?;
        let (
            Some(username),
            Some(nisn),
            Some(name),
            Some(religion),
            Some(class_id),
            Some(session_slot_id),
            Some(room_id),
            Some(password),
        ) = (
            username,
            nisn,
            name,
            religion,
            class_id,
            session_slot_id,
            room_id,
            password,
        )
        else {
            return Err(AppError::internal("masukan siswa tidak lengkap"));
        };
        let id = StudentId::from_uuid(Uuid::now_v7());
        let password_hash = self.credentials.hash(&password).await?;
        let card_password_enc = self.credentials.seal(who.tenant, id, &password).await?;
        drop(password);
        let student = NewStudent {
            id,
            user_id: UserId::from_uuid(Uuid::now_v7()),
            username,
            nisn,
            name,
            religion,
            class_id: ClassId::from_uuid(class_id),
            session_slot_id: session_slot_id.map(SessionSlotId::from_uuid),
            room_id: room_id.map(RoomId::from_uuid),
            password_hash,
            card_password_enc,
            created_by: who.user,
            ip: who.client_ip,
        };
        match self.store.create(who.tenant, &student).await? {
            CreateStudentOutcome::Created(student) => Ok(*student),
            CreateStudentOutcome::Rejected(conflicts) => {
                let mut fields = Fields::default();
                fields.reject(&conflicts);
                fields.finish()?;
                Err(AppError::internal("penolakan siswa tanpa field"))
            }
        }
    }

    /// Mengubah data siswa; `is_active: false` menonaktifkan akun dan mencabut sesinya.
    pub async fn update(
        &self,
        who: &Principal,
        id: StudentId,
        input: UpdateStudentInput,
    ) -> Result<Student, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let religions = match &input.religion {
            Some(Some(_)) => self.store.religions(who.tenant).await?,
            _ => Vec::new(),
        };
        let mut fields = Fields::default();
        let username = input
            .username
            .as_deref()
            .map(|text| fields.required("username", text, StudentUsername::parse));
        let nisn = input
            .nisn
            .as_ref()
            .map(|text| fields.optional("nisn", text.as_deref(), Nisn::parse));
        let name = input
            .name
            .as_deref()
            .map(|text| fields.required("name", text, StudentName::parse));
        let religion = input
            .religion
            .as_ref()
            .map(|text| fields.religion(text.as_deref(), &religions));
        let class_id = input
            .class_id
            .as_deref()
            .map(|text| fields.required("class_id", text, uuid));
        let session_slot_id = input
            .session_slot_id
            .as_ref()
            .map(|text| fields.optional("session_slot_id", text.as_deref(), uuid));
        let room_id = input
            .room_id
            .as_ref()
            .map(|text| fields.optional("room_id", text.as_deref(), uuid));
        fields.finish()?;
        let patch = StudentPatch {
            username: username.flatten(),
            nisn: nisn.flatten(),
            name: name.flatten(),
            religion: religion.flatten(),
            class_id: class_id.flatten().map(ClassId::from_uuid),
            session_slot_id: session_slot_id
                .flatten()
                .map(|id| id.map(SessionSlotId::from_uuid)),
            room_id: room_id.flatten().map(|id| id.map(RoomId::from_uuid)),
            active: input.is_active,
            credentials: None,
        };
        match self.store.update(who.tenant, id, &patch).await? {
            UpdateStudentOutcome::Updated {
                student,
                deactivated,
            } => {
                if deactivated {
                    self.sessions.end(who.tenant, student.user_id, None).await?;
                }
                Ok(*student)
            }
            UpdateStudentOutcome::NotFound => Err(AppError::not_found("student")),
            UpdateStudentOutcome::Rejected(conflicts) => {
                let mut fields = Fields::default();
                fields.reject(&conflicts);
                fields.finish()?;
                Err(AppError::internal("penolakan siswa tanpa field"))
            }
        }
    }

    /// Soft delete; akun dinonaktifkan dan sesinya dicabut (Q-114).
    pub async fn delete(&self, who: &Principal, id: StudentId) -> Result<(), AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        match self.store.delete(who.tenant, id).await? {
            DeleteStudentOutcome::Deleted(user) => self.sessions.end(who.tenant, user, None).await,
            DeleteStudentOutcome::NotFound => Err(AppError::not_found("student")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::identity::{SessionId, UserStatus};
    use domain::tenant::TenantId;
    use serde_json::json;
    use shared::error::{DenyReason, ErrorCode};
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::audit::AuditEntry;
    use crate::ports::authz::EffectivePermissions;
    use crate::ports::identity::PortError;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const STUDENT: StudentId = StudentId::from_uuid(Uuid::from_u128(11));
    const STUDENT_USER: UserId = UserId::from_uuid(Uuid::from_u128(12));
    const CLASS: &str = "0193a000-0000-7000-8000-000000000c01";

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: ADMIN,
            session: SessionId::from_uuid(Uuid::from_u128(3)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn student(name: &str) -> Student {
        Student {
            id: STUDENT,
            user_id: STUDENT_USER,
            username: "ani".to_owned(),
            nisn: None,
            name: name.to_owned(),
            religion: None,
            class_id: ClassId::from_uuid(Uuid::from_u128(21)),
            class_code: "X-IPA-1".to_owned(),
            grade_level: 10,
            session_slot_id: None,
            session_slot_name: None,
            room_id: None,
            room_name: None,
            status: UserStatus::Active,
            photo_asset_id: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[derive(Default)]
    struct Fake {
        allow: Vec<&'static str>,
        authorized: Mutex<Vec<&'static str>>,
        created: Mutex<Vec<NewStudent>>,
        sealed: Mutex<Vec<(StudentId, String)>>,
        hashed: Mutex<Vec<String>>,
        patches: Mutex<Vec<StudentPatch>>,
        queries: Mutex<Vec<StudentQuery>>,
        ended: Mutex<Vec<UserId>>,
        rows: Vec<Student>,
        /// Username yang terkunci.
        locked: Vec<&'static str>,
        conflicts: Vec<StudentConflict>,
        missing: bool,
        deactivated: bool,
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            _: &Resource,
        ) -> Result<(), AppError> {
            self.authorized.lock().unwrap().push(action.key);
            if self.allow.contains(&action.key) {
                Ok(())
            } else {
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({ "permission": action.key }),
                })
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            Err(AppError::internal("tidak dipakai"))
        }
    }

    impl CardCredentials for &Fake {
        fn generate(&self) -> CardPassword {
            CardPassword::generate(|_| 0)
        }

        async fn hash(&self, password: &CardPassword) -> Result<String, StudentPortError> {
            self.hashed
                .lock()
                .unwrap()
                .push(password.expose().to_owned());
            Ok("$argon2id$uji".to_owned())
        }

        async fn seal(
            &self,
            _: TenantId,
            student: StudentId,
            password: &CardPassword,
        ) -> Result<Vec<u8>, StudentPortError> {
            self.sealed
                .lock()
                .unwrap()
                .push((student, password.expose().to_owned()));
            Ok(vec![1; 40])
        }
    }

    impl StudentSessions for &Fake {
        async fn end(
            &self,
            _: TenantId,
            user: UserId,
            _: Option<&AuditEntry>,
        ) -> Result<(), AppError> {
            self.ended.lock().unwrap().push(user);
            Ok(())
        }
    }

    impl LoginLocks for &Fake {
        async fn locked(
            &self,
            _: TenantId,
            usernames: &[String],
        ) -> Result<HashSet<String>, PortError> {
            Ok(usernames
                .iter()
                .filter(|username| self.locked.contains(&username.as_str()))
                .cloned()
                .collect())
        }

        async fn all_locked(&self, _: TenantId) -> Result<HashSet<String>, PortError> {
            Ok(self.locked.iter().map(|name| (*name).to_owned()).collect())
        }
    }

    impl StudentStore for &Fake {
        async fn religions(&self, _: TenantId) -> Result<Vec<String>, StudentPortError> {
            Ok(vec!["Islam".to_owned(), "Kristen".to_owned()])
        }

        async fn list(
            &self,
            _: TenantId,
            query: &StudentQuery,
        ) -> Result<Vec<Student>, StudentPortError> {
            self.queries.lock().unwrap().push(query.clone());
            Ok(self.rows.clone())
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewStudent,
        ) -> Result<CreateStudentOutcome, StudentPortError> {
            self.created.lock().unwrap().push(new.clone());
            Ok(if self.conflicts.is_empty() {
                CreateStudentOutcome::Created(Box::new(student(new.name.as_str())))
            } else {
                CreateStudentOutcome::Rejected(self.conflicts.clone())
            })
        }

        async fn update(
            &self,
            _: TenantId,
            _: StudentId,
            patch: &StudentPatch,
        ) -> Result<UpdateStudentOutcome, StudentPortError> {
            self.patches.lock().unwrap().push(patch.clone());
            Ok(if self.missing {
                UpdateStudentOutcome::NotFound
            } else if !self.conflicts.is_empty() {
                UpdateStudentOutcome::Rejected(self.conflicts.clone())
            } else {
                UpdateStudentOutcome::Updated {
                    student: Box::new(student("Ani")),
                    deactivated: self.deactivated,
                }
            })
        }

        async fn delete(
            &self,
            _: TenantId,
            _: StudentId,
        ) -> Result<DeleteStudentOutcome, StudentPortError> {
            Ok(if self.missing {
                DeleteStudentOutcome::NotFound
            } else {
                DeleteStudentOutcome::Deleted(STUDENT_USER)
            })
        }

        async fn username_owner(
            &self,
            _: TenantId,
            _: &StudentUsername,
        ) -> Result<crate::ports::students::UsernameOwner, StudentPortError> {
            Err(StudentPortError::new("tidak dipakai"))
        }

        async fn import_lookups(
            &self,
            _: TenantId,
        ) -> Result<domain::student_import::ImportLookups, StudentPortError> {
            Err(StudentPortError::new("tidak dipakai"))
        }
    }

    fn manager() -> Fake {
        Fake {
            allow: vec!["master:view", "master:manage"],
            ..Fake::default()
        }
    }

    fn students(fake: &Fake) -> ManageStudents<&Fake, &Fake, &Fake, &Fake, &Fake> {
        ManageStudents::new(fake, fake, fake, fake, fake)
    }

    fn fields(err: &AppError) -> Vec<(String, String)> {
        assert_eq!(err.code(), ErrorCode::ValidationFailed, "{err:?}");
        match err {
            AppError::Validation { fields, .. } => fields
                .iter()
                .map(|f| (f.field.clone(), f.code.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
            .collect()
    }

    fn input() -> CreateStudentInput {
        CreateStudentInput {
            username: " ani.lestari ".to_owned(),
            nisn: Some("0012345678".to_owned()),
            name: " Ani Lestari ".to_owned(),
            religion: Some("Islam".to_owned()),
            class_id: CLASS.to_owned(),
            session_slot_id: None,
            room_id: Some(String::new()),
            password: Some("rahasia-kartu".to_owned()),
        }
    }

    #[tokio::test]
    async fn izin_dicek_sebelum_masukan() {
        let fake = Fake {
            allow: vec!["master:view"],
            ..Fake::default()
        };
        let students = students(&fake);
        students
            .list(&principal(), ListStudentsInput::default())
            .await
            .expect("lihat");
        for err in [
            students
                .create(&principal(), CreateStudentInput::default())
                .await
                .expect_err("tanpa master:manage"),
            students
                .update(&principal(), STUDENT, UpdateStudentInput::default())
                .await
                .expect_err("tanpa master:manage"),
            students
                .delete(&principal(), STUDENT)
                .await
                .expect_err("tanpa master:manage"),
        ] {
            assert_eq!(err.code(), ErrorCode::Forbidden);
        }
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            [
                "master:view",
                "master:manage",
                "master:manage",
                "master:manage"
            ]
        );
        assert!(fake.created.lock().unwrap().is_empty());
        assert!(fake.ended.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn buat_memvalidasi_semua_field_sebelum_hash() {
        let fake = manager();
        let students = students(&fake);
        let err = students
            .create(&principal(), CreateStudentInput::default())
            .await
            .expect_err("kosong");
        assert_eq!(
            fields(&err),
            pairs(&[
                ("username", "required"),
                ("name", "required"),
                ("class_id", "required"),
            ])
        );
        let err = students
            .create(
                &principal(),
                CreateStudentInput {
                    username: "a b".to_owned(),
                    nisn: Some("123".to_owned()),
                    name: "n".repeat(101),
                    religion: Some("islam".to_owned()),
                    class_id: "bukan-uuid".to_owned(),
                    session_slot_id: Some("x".to_owned()),
                    room_id: Some("y".to_owned()),
                    password: Some("12345".to_owned()),
                },
            )
            .await
            .expect_err("tidak sah");
        assert_eq!(
            fields(&err),
            pairs(&[
                ("username", "invalid"),
                ("nisn", "invalid"),
                ("name", "invalid"),
                ("religion", "invalid"),
                ("class_id", "invalid"),
                ("session_slot_id", "invalid"),
                ("room_id", "invalid"),
                ("password", "invalid"),
            ])
        );
        assert!(fake.hashed.lock().unwrap().is_empty());
        assert!(fake.sealed.lock().unwrap().is_empty());
        assert!(fake.created.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn password_diketik_di_hash_dan_dienkripsi_untuk_id_siswa() {
        let fake = manager();
        let created = students(&fake)
            .create(&principal(), input())
            .await
            .expect("dibuat");
        assert_eq!(created.name, "Ani Lestari");
        let stored = fake.created.lock().unwrap().clone();
        assert_eq!(stored.len(), 1);
        let new = &stored[0];
        assert_eq!(new.username.as_str(), "ani.lestari");
        assert_eq!(new.nisn.as_ref().map(Nisn::as_str), Some("0012345678"));
        assert_eq!(new.religion.as_deref(), Some("Islam"));
        assert_eq!(new.room_id, None, "string kosong = tidak diisi");
        assert_eq!(new.created_by, ADMIN);
        assert_eq!(new.id.as_uuid().get_version_num(), 7);
        assert_eq!(new.user_id.as_uuid().get_version_num(), 7);
        assert_eq!(new.password_hash, "$argon2id$uji");
        assert_eq!(
            *fake.sealed.lock().unwrap(),
            [(new.id, "rahasia-kartu".to_owned())]
        );
        assert_eq!(*fake.hashed.lock().unwrap(), ["rahasia-kartu"]);
        let debug = format!("{new:?}");
        assert!(!debug.contains("argon2"), "{debug}");
    }

    #[tokio::test]
    async fn password_kosong_dibuat_server() {
        let fake = manager();
        for password in [None, Some(String::new())] {
            students(&fake)
                .create(
                    &principal(),
                    CreateStudentInput {
                        password,
                        ..input()
                    },
                )
                .await
                .expect("dibuat");
        }
        let generated = CardPassword::generate(|_| 0).expose().to_owned();
        assert_eq!(
            *fake.hashed.lock().unwrap(),
            [generated.clone(), generated.clone()]
        );
        let debug = format!("{:?}", input());
        assert!(!debug.contains("rahasia"), "{debug}");
    }

    #[tokio::test]
    async fn konflik_penyimpanan_menjadi_galat_field() {
        let fake = Fake {
            conflicts: vec![
                StudentConflict::UsernameTaken,
                StudentConflict::NisnTaken,
                StudentConflict::UnknownClass,
                StudentConflict::UnknownRoom,
            ],
            ..manager()
        };
        let err = students(&fake)
            .create(&principal(), input())
            .await
            .expect_err("ditolak");
        assert_eq!(
            fields(&err),
            pairs(&[
                ("username", "taken"),
                ("nisn", "taken"),
                ("class_id", "invalid"),
                ("room_id", "invalid"),
            ])
        );
        let err = students(&fake)
            .update(
                &principal(),
                STUDENT,
                UpdateStudentInput {
                    username: Some("budi".to_owned()),
                    ..UpdateStudentInput::default()
                },
            )
            .await
            .expect_err("ditolak");
        assert_eq!(fields(&err)[0], ("username".to_owned(), "taken".to_owned()));
    }

    #[tokio::test]
    async fn ubah_hanya_field_yang_dikirim_dan_mengosongkan() {
        let fake = manager();
        students(&fake)
            .update(
                &principal(),
                STUDENT,
                UpdateStudentInput {
                    nisn: Some(None),
                    religion: Some(Some(String::new())),
                    session_slot_id: Some(None),
                    name: Some(" Ani L ".to_owned()),
                    ..UpdateStudentInput::default()
                },
            )
            .await
            .expect("diubah");
        assert_eq!(
            *fake.patches.lock().unwrap(),
            [StudentPatch {
                nisn: Some(None),
                religion: Some(None),
                session_slot_id: Some(None),
                name: StudentName::parse("Ani L").ok(),
                ..StudentPatch::default()
            }]
        );
        assert!(fake.ended.lock().unwrap().is_empty());

        let err = students(&fake)
            .update(
                &principal(),
                STUDENT,
                UpdateStudentInput {
                    username: Some(" ".to_owned()),
                    class_id: Some(String::new()),
                    religion: Some(Some("Budha".to_owned())),
                    ..UpdateStudentInput::default()
                },
            )
            .await
            .expect_err("tidak sah");
        assert_eq!(
            fields(&err),
            pairs(&[
                ("username", "required"),
                ("religion", "invalid"),
                ("class_id", "required"),
            ])
        );
    }

    #[tokio::test]
    async fn nonaktif_dan_hapus_mencabut_sesi() {
        let fake = Fake {
            deactivated: true,
            ..manager()
        };
        students(&fake)
            .update(
                &principal(),
                STUDENT,
                UpdateStudentInput {
                    is_active: Some(false),
                    ..UpdateStudentInput::default()
                },
            )
            .await
            .expect("dinonaktifkan");
        assert_eq!(fake.patches.lock().unwrap()[0].active, Some(false));
        students(&fake)
            .delete(&principal(), STUDENT)
            .await
            .expect("dihapus");
        assert_eq!(*fake.ended.lock().unwrap(), [STUDENT_USER, STUDENT_USER]);

        let missing = Fake {
            missing: true,
            ..manager()
        };
        for err in [
            students(&missing)
                .update(&principal(), STUDENT, UpdateStudentInput::default())
                .await
                .expect_err("tidak ada"),
            students(&missing)
                .delete(&principal(), STUDENT)
                .await
                .expect_err("tidak ada"),
        ] {
            assert!(
                matches!(err, AppError::NotFound { entity: "student" }),
                "{err:?}"
            );
        }
        assert!(missing.ended.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn daftar_memvalidasi_saringan_dan_membuat_cursor() {
        let fake = Fake {
            rows: vec![student("Ani"), student("Budi")],
            ..manager()
        };
        let err = students(&fake)
            .list(
                &principal(),
                ListStudentsInput {
                    q: Some("x".repeat(101)),
                    class_id: Some("x".to_owned()),
                    login_locked: Some("1".to_owned()),
                    cursor: Some("zz".to_owned()),
                    limit: Some(101),
                    ..ListStudentsInput::default()
                },
            )
            .await
            .expect_err("tidak sah");
        assert_eq!(
            fields(&err),
            pairs(&[
                ("q", "invalid"),
                ("class_id", "invalid"),
                ("login_locked", "invalid"),
                ("cursor", "invalid"),
                ("limit", "invalid"),
            ])
        );

        let page = students(&fake)
            .list(
                &principal(),
                ListStudentsInput {
                    q: Some("  ani ".to_owned()),
                    limit: Some(1),
                    ..ListStudentsInput::default()
                },
            )
            .await
            .expect("halaman");
        assert_eq!(page.items.len(), 1);
        let cursor = page.next_cursor.expect("ada halaman berikutnya");
        students(&fake)
            .list(
                &principal(),
                ListStudentsInput {
                    cursor: Some(cursor),
                    ..ListStudentsInput::default()
                },
            )
            .await
            .expect("halaman 2");
        let queries = fake.queries.lock().unwrap().clone();
        assert_eq!(queries[0].search.as_deref(), Some("ani"));
        assert_eq!(queries[0].fetch, 2);
        assert_eq!(queries[1].fetch, DEFAULT_LIMIT + 1);
        assert_eq!(queries[1].after, Some(student("Ani").key()));
        assert_eq!(queries[0].usernames, None);
    }

    #[tokio::test]
    async fn daftar_menandai_dan_menyaring_siswa_terkunci() {
        let fake = Fake {
            rows: vec![student("Ani")],
            locked: vec!["ani"],
            ..manager()
        };
        let page = students(&fake)
            .list(
                &principal(),
                ListStudentsInput {
                    login_locked: Some("true".to_owned()),
                    ..ListStudentsInput::default()
                },
            )
            .await
            .expect("halaman");
        assert!(page.items[0].login_locked);
        let queries = fake.queries.lock().unwrap().clone();
        assert_eq!(queries[0].usernames, Some(vec!["ani".to_owned()]));
    }
}
