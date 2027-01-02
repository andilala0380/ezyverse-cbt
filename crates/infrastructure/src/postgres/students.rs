//! `students` dan akun `users` peran `siswa` (PRD MST-01, AUTH-10; Q-114) lewat [`TenantTx`], serta
//! password Kartu Login: hash argon2id dan ciphertext dengan DEK tenant (BE §8.6).
//!
//! Keunikan username (tanpa membedakan huruf besar/kecil, `users_username_ci_key`) dan NISN
//! (`students_nisn_key`) diperiksa lebih dulu agar semua bentrokan dilaporkan sekaligus; indeks unik
//! tetap menjadi pagar bila dua penulisan berjalan bersamaan.

use application::ports::audit::AuditEntry;
use application::ports::storage::NewMediaAsset;
use application::ports::student_credentials::{CardHolder, CardIssuer, CardVault, SealedCard};
use application::ports::students::{
    CardCredentials, CreateStudentOutcome, DeleteStudentOutcome, NewStudent, SealedCredentials,
    SetPhotoOutcome, Student, StudentConflict, StudentPatch, StudentPhotos, StudentPortError,
    StudentQuery, StudentStore, UpdateStudentOutcome, UsernameOwner,
};
use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::constraints::ssd_violation;
use domain::identity::{UserId, UserRole, UserStatus};
use domain::master::{ClassId, RoomId, SessionSlotId};
use domain::media::MediaAssetId;
use domain::photo_import::PhotoTargets;
use domain::student::{CardPassword, Nisn, StudentId, StudentName, StudentUsername};
use domain::student_import::ImportLookups;
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;
use std::collections::{BTreeSet, HashMap};
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::authz::bump_epoch;
use super::media::insert_media_asset;
use super::rbac::ssd_rules;
use super::{PgTenantUnitOfWork, TenantTx};
use crate::crypto::{Dek, KeyRing, WrappedDek, card_password_aad};
use crate::password::PasswordHasher;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> StudentPortError {
    StudentPortError::new(err)
}

struct StudentRow {
    id: Uuid,
    user_id: Uuid,
    username: String,
    nisn: Option<String>,
    name: String,
    religion: Option<String>,
    class_id: Uuid,
    class_code: String,
    grade_level: i16,
    session_slot_id: Option<Uuid>,
    session_slot_name: Option<String>,
    room_id: Option<Uuid>,
    room_name: Option<String>,
    status: String,
    photo_asset_id: Option<Uuid>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TryFrom<StudentRow> for Student {
    type Error = StudentPortError;

    fn try_from(row: StudentRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: StudentId::from_uuid(row.id),
            user_id: UserId::from_uuid(row.user_id),
            username: row.username,
            nisn: row.nisn,
            name: row.name,
            religion: row.religion,
            class_id: ClassId::from_uuid(row.class_id),
            class_code: row.class_code,
            grade_level: u8::try_from(row.grade_level).map_err(port)?,
            session_slot_id: row.session_slot_id.map(SessionSlotId::from_uuid),
            session_slot_name: row.session_slot_name,
            room_id: row.room_id.map(RoomId::from_uuid),
            room_name: row.room_name,
            status: UserStatus::parse(&row.status).map_err(port)?,
            photo_asset_id: row.photo_asset_id.map(MediaAssetId::from_uuid),
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// `%teks%` untuk `ILIKE`, dengan `\`, `%`, dan `_` di-escape.
pub(crate) fn contains_pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() + 2);
    pattern.push('%');
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

/// Bentrokan yang terlihat dari pelanggaran indeks unik atau kunci asing saat penulisan berpacu.
fn race_conflict(err: &sqlx::Error) -> Option<StudentConflict> {
    let db = err.as_database_error()?;
    match db.constraint()? {
        "users_username_key" | "users_username_ci_key" if db.is_unique_violation() => {
            Some(StudentConflict::UsernameTaken)
        }
        "students_nisn_key" if db.is_unique_violation() => Some(StudentConflict::NisnTaken),
        "students_class_fkey" if db.is_foreign_key_violation() => {
            Some(StudentConflict::UnknownClass)
        }
        "students_session_slot_fkey" if db.is_foreign_key_violation() => {
            Some(StudentConflict::UnknownSessionSlot)
        }
        "students_room_fkey" if db.is_foreign_key_violation() => Some(StudentConflict::UnknownRoom),
        _ => None,
    }
}

/// Nilai yang diperiksa terhadap data lain; `None` = tidak diperiksa.
#[derive(Default)]
struct Checks<'a> {
    /// Akun yang boleh memegang username itu (siswa yang sedang diubah).
    own_user: Option<Uuid>,
    /// Siswa yang boleh memegang NISN itu.
    own_student: Option<Uuid>,
    username: Option<&'a str>,
    nisn: Option<&'a str>,
    class_id: Option<Uuid>,
    session_slot_id: Option<Uuid>,
    room_id: Option<Uuid>,
}

async fn conflicts(
    tx: &mut TenantTx<'_>,
    checks: &Checks<'_>,
) -> Result<Vec<StudentConflict>, sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT
             ($2::text IS NOT NULL AND EXISTS (
                SELECT 1 FROM users
                 WHERE tenant_id = $1 AND lower(username) = lower($2)
                   AND id IS DISTINCT FROM $3)) AS "username_taken!",
             ($4::text IS NOT NULL AND EXISTS (
                SELECT 1 FROM students
                 WHERE tenant_id = $1 AND nisn = $4 AND deleted_at IS NULL
                   AND id IS DISTINCT FROM $5)) AS "nisn_taken!",
             ($6::uuid IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM classes WHERE tenant_id = $1 AND id = $6 AND deleted_at IS NULL))
               AS "unknown_class!",
             ($7::uuid IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM exam_session_slots
                 WHERE tenant_id = $1 AND id = $7 AND deleted_at IS NULL))
               AS "unknown_session_slot!",
             ($8::uuid IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM rooms WHERE tenant_id = $1 AND id = $8 AND deleted_at IS NULL))
               AS "unknown_room!""#,
        tx.tenant_id().as_uuid(),
        checks.username,
        checks.own_user,
        checks.nisn,
        checks.own_student,
        checks.class_id,
        checks.session_slot_id,
        checks.room_id,
    )
    .fetch_one(tx.conn())
    .await?;
    Ok([
        (row.username_taken, StudentConflict::UsernameTaken),
        (row.nisn_taken, StudentConflict::NisnTaken),
        (row.unknown_class, StudentConflict::UnknownClass),
        (
            row.unknown_session_slot,
            StudentConflict::UnknownSessionSlot,
        ),
        (row.unknown_room, StudentConflict::UnknownRoom),
    ]
    .into_iter()
    .filter_map(|(hit, conflict)| hit.then_some(conflict))
    .collect())
}

async fn fetch_student(tx: &mut TenantTx<'_>, id: Uuid) -> Result<Student, StudentPortError> {
    let row = sqlx::query_as!(
        StudentRow,
        r#"SELECT s.id, s.user_id, u.username, s.nisn, s.name, s.religion, s.class_id,
                  c.class_code, c.grade_level, s.session_slot_id,
                  (SELECT w.name FROM exam_session_slots w
                    WHERE w.tenant_id = s.tenant_id AND w.id = s.session_slot_id) AS session_slot_name,
                  s.room_id,
                  (SELECT r.name FROM rooms r
                    WHERE r.tenant_id = s.tenant_id AND r.id = s.room_id) AS room_name,
                  u.status,
                  s.photo_asset_id, s.created_at, s.updated_at
             FROM students s
             JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
             JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id
            WHERE s.tenant_id = $1 AND s.id = $2"#,
        tx.tenant_id().as_uuid(),
        id
    )
    .fetch_one(tx.conn())
    .await
    .map_err(port)?;
    row.try_into()
}

/// Apakah peran lain akun `user` bersama peran sistem `siswa` melanggar SSD aktif (Q-060). Peran
/// `siswa` sendiri tidak dihitung sebagai peran yang dipegang agar diperiksa seperti penugasan baru.
async fn staff_conflict(tx: &mut TenantTx<'_>, user: Uuid) -> Result<bool, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let Some(siswa) = sqlx::query_scalar!(
        "SELECT id FROM roles WHERE tenant_id = $1 AND key = 'siswa' AND is_system",
        tenant
    )
    .fetch_optional(tx.conn())
    .await?
    else {
        return Ok(false);
    };
    let held: BTreeSet<RoleId> = sqlx::query_scalar!(
        "SELECT DISTINCT role_id FROM user_role_assignments
          WHERE tenant_id = $1 AND user_id = $2 AND role_id <> $3
            AND (valid_until IS NULL OR valid_until > now())",
        tenant,
        user,
        siswa
    )
    .fetch_all(tx.conn())
    .await?
    .into_iter()
    .map(RoleId::from_uuid)
    .collect();
    if held.is_empty() {
        return Ok(false);
    }
    let rules = ssd_rules(tx, siswa).await?;
    Ok(ssd_violation(&held, RoleId::from_uuid(siswa), &rules).is_some())
}

#[derive(Clone)]
pub struct PgStudents {
    uow: PgTenantUnitOfWork,
}

impl PgStudents {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }

    /// Menulis siswa baru; `Err(Ok(konflik))` bila penulisan berpacu ditolak indeks atau kunci asing.
    async fn insert(
        tx: &mut TenantTx<'_>,
        new: &NewStudent,
    ) -> Result<(), Result<StudentConflict, sqlx::Error>> {
        let classify = |err: sqlx::Error| match race_conflict(&err) {
            Some(conflict) => Ok(conflict),
            None => Err(err),
        };
        let tenant = tx.tenant_id().as_uuid();
        sqlx::query!(
            "INSERT INTO users (tenant_id, id, username, password_hash, role)
             VALUES ($1, $2, $3, $4, $5)",
            tenant,
            new.user_id.as_uuid(),
            new.username.as_str(),
            new.password_hash,
            UserRole::Siswa.as_str(),
        )
        .execute(tx.conn())
        .await
        .map_err(classify)?;
        let assignment = Uuid::now_v7();
        let role = sqlx::query_scalar!(
            "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type,
                                                granted_by)
             SELECT $1, $2, $3, r.id, 'tenant', $4
               FROM roles r
              WHERE r.tenant_id = $1 AND r.key = $5 AND r.is_system
             RETURNING role_id",
            tenant,
            assignment,
            new.user_id.as_uuid(),
            new.created_by.as_uuid(),
            UserRole::Siswa.as_str(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(Err)?;
        let mut audit = AuditEntry::new(
            Actor::User(new.created_by),
            AuditAction::AccessManage,
            Some(new.ip),
        );
        audit.resource_type = Some("user_role_assignment".to_owned());
        audit.resource_id = Some(assignment.to_string());
        audit.details.extend([
            (
                "user_id".to_owned(),
                json!(new.user_id.as_uuid().to_string()),
            ),
            ("role_id".to_owned(), json!(role.to_string())),
            ("scope_type".to_owned(), json!("tenant")),
        ]);
        insert_audit_entry(tx, &audit).await.map_err(Err)?;
        bump_epoch(tx).await.map_err(Err)?;
        sqlx::query!(
            "INSERT INTO students (tenant_id, id, user_id, nisn, name, religion, class_id,
                                   session_slot_id, room_id, card_password_enc)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            tenant,
            new.id.as_uuid(),
            new.user_id.as_uuid(),
            new.nisn.as_ref().map(Nisn::as_str),
            new.name.as_str(),
            new.religion.as_deref(),
            new.class_id.as_uuid(),
            new.session_slot_id.map(|id| id.as_uuid()),
            new.room_id.map(|id| id.as_uuid()),
            new.card_password_enc,
        )
        .execute(tx.conn())
        .await
        .map_err(classify)?;
        Ok(())
    }
}

impl StudentStore for PgStudents {
    async fn religions(&self, tenant: TenantId) -> Result<Vec<String>, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let religions = sqlx::query_scalar!(
            "SELECT religions FROM tenant_settings WHERE tenant_id = $1",
            tenant.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?
        .unwrap_or_default();
        tx.commit().await.map_err(port)?;
        Ok(religions)
    }

    async fn list(
        &self,
        tenant: TenantId,
        query: &StudentQuery,
    ) -> Result<Vec<Student>, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let after = query.after.as_ref();
        let rows = sqlx::query_as!(
            StudentRow,
            r#"SELECT s.id, s.user_id, u.username, s.nisn, s.name, s.religion, s.class_id,
                      c.class_code, c.grade_level, s.session_slot_id,
                      (SELECT w.name FROM exam_session_slots w
                        WHERE w.tenant_id = s.tenant_id AND w.id = s.session_slot_id) AS session_slot_name,
                      s.room_id,
                      (SELECT r.name FROM rooms r
                        WHERE r.tenant_id = s.tenant_id AND r.id = s.room_id) AS room_name,
                      u.status,
                      s.photo_asset_id, s.created_at, s.updated_at
                 FROM students s
                 JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
                 JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id
                WHERE s.tenant_id = $1 AND s.deleted_at IS NULL
                  AND ($2::text IS NULL OR s.name ILIKE $2 OR u.username ILIKE $2
                       OR s.nisn LIKE $2)
                  AND ($3::uuid IS NULL OR s.class_id = $3)
                  AND ($4::uuid IS NULL OR s.session_slot_id = $4)
                  AND ($5::uuid IS NULL OR s.room_id = $5)
                  AND ($11::text[] IS NULL OR u.username = ANY($11))
                  AND ($6::smallint IS NULL
                       OR (c.grade_level, c.class_code COLLATE "C", s.name COLLATE natural_sort, s.id)
                          > ($6, $7::text COLLATE "C", $8::text COLLATE natural_sort, $9::uuid))
                ORDER BY c.grade_level, c.class_code COLLATE "C", s.name COLLATE natural_sort, s.id
                LIMIT $10"#,
            tenant.as_uuid(),
            query.search.as_deref().map(contains_pattern),
            query.class_id.map(|id| id.as_uuid()),
            query.session_slot_id.map(|id| id.as_uuid()),
            query.room_id.map(|id| id.as_uuid()),
            after.map(|key| i16::from(key.grade_level)),
            after.map(|key| key.class_code.as_str()),
            after.map(|key| key.name.as_str()),
            after.map(|key| key.id.as_uuid()),
            i64::from(query.fetch),
            query.usernames.as_deref(),
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter().map(Student::try_from).collect()
    }

    async fn create(
        &self,
        tenant: TenantId,
        new: &NewStudent,
    ) -> Result<CreateStudentOutcome, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let checks = Checks {
            username: Some(new.username.as_str()),
            nisn: new.nisn.as_ref().map(Nisn::as_str),
            class_id: Some(new.class_id.as_uuid()),
            session_slot_id: new.session_slot_id.map(|id| id.as_uuid()),
            room_id: new.room_id.map(|id| id.as_uuid()),
            ..Checks::default()
        };
        let found = conflicts(&mut tx, &checks).await.map_err(port)?;
        if !found.is_empty() {
            return Ok(CreateStudentOutcome::Rejected(found));
        }
        match Self::insert(&mut tx, new).await {
            Ok(()) => {}
            Err(Ok(conflict)) => return Ok(CreateStudentOutcome::Rejected(vec![conflict])),
            Err(Err(err)) => return Err(port(err)),
        }
        let student = fetch_student(&mut tx, new.id.as_uuid()).await?;
        tx.commit().await.map_err(port)?;
        Ok(CreateStudentOutcome::Created(Box::new(student)))
    }

    async fn update(
        &self,
        tenant: TenantId,
        id: StudentId,
        patch: &StudentPatch,
    ) -> Result<UpdateStudentOutcome, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(current) = sqlx::query!(
            "SELECT s.user_id, u.status
               FROM students s
               JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
              WHERE s.tenant_id = $1 AND s.id = $2 AND s.deleted_at IS NULL
              FOR UPDATE OF s, u",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?
        else {
            return Ok(UpdateStudentOutcome::NotFound);
        };
        let checks = Checks {
            own_user: Some(current.user_id),
            own_student: Some(id.as_uuid()),
            username: patch.username.as_ref().map(StudentUsername::as_str),
            nisn: patch
                .nisn
                .as_ref()
                .and_then(|n| n.as_ref().map(Nisn::as_str)),
            class_id: patch.class_id.map(|id| id.as_uuid()),
            session_slot_id: patch.session_slot_id.flatten().map(|id| id.as_uuid()),
            room_id: patch.room_id.flatten().map(|id| id.as_uuid()),
        };
        let found = conflicts(&mut tx, &checks).await.map_err(port)?;
        if !found.is_empty() {
            return Ok(UpdateStudentOutcome::Rejected(found));
        }
        let status = sqlx::query_scalar!(
            "UPDATE users
                SET username = COALESCE($3, username),
                    status = CASE WHEN $4::bool IS NULL THEN status
                                  WHEN NOT $4 THEN 'inactive'
                                  WHEN status = 'inactive' THEN 'active'
                                  ELSE status END,
                    password_hash = COALESCE($5, password_hash),
                    updated_at = now()
              WHERE tenant_id = $1 AND id = $2
             RETURNING status",
            tenant.as_uuid(),
            current.user_id,
            patch.username.as_ref().map(StudentUsername::as_str),
            patch.active,
            patch.credentials.as_ref().map(|c| c.password_hash.as_str()),
        )
        .fetch_one(tx.conn())
        .await;
        let status = match status {
            Ok(status) => status,
            Err(err) => {
                return match race_conflict(&err) {
                    Some(conflict) => Ok(UpdateStudentOutcome::Rejected(vec![conflict])),
                    None => Err(port(err)),
                };
            }
        };
        let updated = sqlx::query!(
            "UPDATE students
                SET nisn = CASE WHEN $3 THEN $4 ELSE nisn END,
                    name = COALESCE($5, name),
                    religion = CASE WHEN $6 THEN $7 ELSE religion END,
                    class_id = COALESCE($8, class_id),
                    session_slot_id = CASE WHEN $9 THEN $10 ELSE session_slot_id END,
                    room_id = CASE WHEN $11 THEN $12 ELSE room_id END,
                    card_password_enc = COALESCE($13, card_password_enc),
                    updated_at = now()
              WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            id.as_uuid(),
            patch.nisn.is_some(),
            patch
                .nisn
                .as_ref()
                .and_then(|n| n.as_ref().map(Nisn::as_str)),
            patch.name.as_ref().map(StudentName::as_str),
            patch.religion.is_some(),
            patch.religion.as_ref().and_then(Option::as_deref),
            patch.class_id.map(|id| id.as_uuid()),
            patch.session_slot_id.is_some(),
            patch.session_slot_id.flatten().map(|id| id.as_uuid()),
            patch.room_id.is_some(),
            patch.room_id.flatten().map(|id| id.as_uuid()),
            patch
                .credentials
                .as_ref()
                .map(|c| c.card_password_enc.as_slice()),
        )
        .execute(tx.conn())
        .await;
        if let Err(err) = updated {
            return match race_conflict(&err) {
                Some(conflict) => Ok(UpdateStudentOutcome::Rejected(vec![conflict])),
                None => Err(port(err)),
            };
        }
        let student = fetch_student(&mut tx, id.as_uuid()).await?;
        tx.commit().await.map_err(port)?;
        let inactive = UserStatus::Inactive.as_str();
        Ok(UpdateStudentOutcome::Updated {
            student: Box::new(student),
            deactivated: current.status != inactive && status == inactive,
        })
    }

    async fn delete(
        &self,
        tenant: TenantId,
        id: StudentId,
    ) -> Result<DeleteStudentOutcome, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(user) = sqlx::query_scalar!(
            "UPDATE students SET deleted_at = now(), updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             RETURNING user_id",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?
        else {
            return Ok(DeleteStudentOutcome::NotFound);
        };
        sqlx::query!(
            "UPDATE users SET status = 'inactive', updated_at = now()
              WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            user
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(DeleteStudentOutcome::Deleted(UserId::from_uuid(user)))
    }

    async fn username_owner(
        &self,
        tenant: TenantId,
        username: &StudentUsername,
    ) -> Result<UsernameOwner, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // Dua query tanpa join: nullability kolom LEFT JOIN ditebak sqlx dari rencana query, yang
        // berbeda antar-basis data sehingga cache `.sqlx` tidak stabil.
        let owner = sqlx::query!(
            "SELECT id, role FROM users WHERE tenant_id = $1 AND lower(username) = lower($2)",
            tenant.as_uuid(),
            username.as_str()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let Some(owner) = owner else {
            tx.commit().await.map_err(port)?;
            return Ok(UsernameOwner::Nobody);
        };
        if owner.role != UserRole::Siswa.as_str() {
            tx.commit().await.map_err(port)?;
            return Ok(UsernameOwner::OtherRole);
        }
        let student = sqlx::query!(
            "SELECT id, deleted_at FROM students WHERE tenant_id = $1 AND user_id = $2",
            tenant.as_uuid(),
            owner.id
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let Some(student) = student.filter(|s| s.deleted_at.is_none()).map(|s| s.id) else {
            tx.commit().await.map_err(port)?;
            return Ok(UsernameOwner::DeletedStudent);
        };
        let staff_conflict = staff_conflict(&mut tx, owner.id).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(UsernameOwner::Student {
            id: StudentId::from_uuid(student),
            user_id: UserId::from_uuid(owner.id),
            staff_conflict,
        })
    }

    async fn import_lookups(&self, tenant: TenantId) -> Result<ImportLookups, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let t = tenant.as_uuid();
        let religions = sqlx::query_scalar!(
            "SELECT religions FROM tenant_settings WHERE tenant_id = $1",
            t
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?
        .unwrap_or_default();
        let classes = sqlx::query!(
            "SELECT id, class_code FROM classes WHERE tenant_id = $1 AND deleted_at IS NULL",
            t
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        let slots = sqlx::query!(
            "SELECT id, name FROM exam_session_slots WHERE tenant_id = $1 AND deleted_at IS NULL",
            t
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        let rooms = sqlx::query!(
            "SELECT id, name FROM rooms WHERE tenant_id = $1 AND deleted_at IS NULL",
            t
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(ImportLookups::new(
            religions,
            classes
                .into_iter()
                .map(|c| (c.class_code, ClassId::from_uuid(c.id))),
            slots
                .into_iter()
                .map(|s| (s.name, SessionSlotId::from_uuid(s.id))),
            rooms.into_iter().map(|r| (r.name, RoomId::from_uuid(r.id))),
        ))
    }
}

impl StudentPhotos for PgStudents {
    async fn photo_targets(&self, tenant: TenantId) -> Result<PhotoTargets, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            r#"SELECT s.id AS "id!", u.username AS "username!", s.nisn AS "nisn?"
               FROM students s
               JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
               WHERE s.tenant_id = $1 AND s.deleted_at IS NULL"#,
            tenant.as_uuid()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(PhotoTargets::new(rows.into_iter().map(|row| {
            (StudentId::from_uuid(row.id), row.username, row.nisn)
        })))
    }

    async fn set_photo(
        &self,
        tenant: TenantId,
        student: StudentId,
        photo: &NewMediaAsset,
    ) -> Result<SetPhotoOutcome, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let t = tenant.as_uuid();
        let Some(current) = sqlx::query_scalar!(
            r#"SELECT photo_asset_id AS "photo_asset_id?" FROM students
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE"#,
            t,
            student.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?
        else {
            return Ok(SetPhotoOutcome::NotFound);
        };
        insert_media_asset(&mut tx, tenant, photo)
            .await
            .map_err(port)?;
        sqlx::query!(
            "UPDATE students SET photo_asset_id = $3, updated_at = now()
             WHERE tenant_id = $1 AND id = $2",
            t,
            student.as_uuid(),
            photo.id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if let Some(old) = current {
            sqlx::query!(
                "UPDATE media_assets SET deleted_at = now()
                 WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
                t,
                old
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
        }
        tx.commit().await.map_err(port)?;
        Ok(SetPhotoOutcome::Set)
    }
}

/// Password Kartu Login: dibuat dari sumber acak sistem operasi, di-hash argon2id, dan dienkripsi
/// dengan DEK tenant yang dibuka KEK ([`KeyRing`]).
#[derive(Clone)]
pub struct PgCardCredentials {
    uow: PgTenantUnitOfWork,
    keys: KeyRing,
    hasher: PasswordHasher,
}

impl PgCardCredentials {
    pub fn new(pool: PgPool, keys: KeyRing, hasher: PasswordHasher) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
            keys,
            hasher,
        }
    }

    async fn dek(&self, tenant: TenantId) -> Result<Dek, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query!(
            "SELECT dek_wrapped, dek_kek_version FROM tenants WHERE id = $1",
            tenant.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        let wrapped = WrappedDek {
            bytes: row.dek_wrapped,
            kek_version: row.dek_kek_version,
        };
        self.keys
            .unwrap_dek(tenant.as_uuid(), &wrapped)
            .map_err(port)
    }
}

fn encrypt(
    dek: &Dek,
    tenant: TenantId,
    student: StudentId,
    password: &CardPassword,
) -> Result<Vec<u8>, StudentPortError> {
    dek.encrypt_field(
        &card_password_aad(tenant.as_uuid(), student.as_uuid()),
        password.expose().as_bytes(),
    )
    .map_err(port)
}

/// `None` bila ciphertext-nya rusak atau bukan milik siswa ini. Sebabnya sengaja tidak diteruskan:
/// galat UTF-8 membawa isi yang sudah terbuka.
fn decrypt(dek: &Dek, tenant: TenantId, student: StudentId, sealed: &[u8]) -> Option<CardPassword> {
    let aad = card_password_aad(tenant.as_uuid(), student.as_uuid());
    let plain = dek.decrypt_field(&aad, sealed).ok()?;
    String::from_utf8(plain).ok().map(CardPassword::stored)
}

/// Hash yang berjalan bersamaan per permintaan, agar login siswa lain tetap mendapat giliran.
const ISSUE_LANES: usize = 4;

impl CardIssuer for PgCardCredentials {
    async fn issue(
        &self,
        tenant: TenantId,
        students: &[StudentId],
    ) -> Result<Vec<(StudentId, SealedCredentials)>, StudentPortError> {
        let dek = self.dek(tenant).await?;
        let lane = async |start: usize| {
            let mut issued = Vec::new();
            for &student in students.iter().skip(start).step_by(ISSUE_LANES) {
                let password = self.generate();
                let sealed = SealedCredentials {
                    password_hash: self.hash(&password).await?,
                    card_password_enc: encrypt(&dek, tenant, student, &password)?,
                };
                issued.push((student, sealed));
            }
            Ok::<_, StudentPortError>(issued)
        };
        let (a, b, c, d) = tokio::try_join!(lane(0), lane(1), lane(2), lane(3))?;
        Ok([a, b, c, d].concat())
    }
}

impl CardVault for PgCardCredentials {
    async fn sealed(
        &self,
        tenant: TenantId,
        ids: &[StudentId],
    ) -> Result<HashMap<StudentId, SealedCard>, StudentPortError> {
        let ids: Vec<_> = ids.iter().map(StudentId::as_uuid).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            "SELECT id, user_id, class_id, card_password_enc FROM students
              WHERE tenant_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
            tenant.as_uuid(),
            &ids
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let card = SealedCard {
                    holder: CardHolder {
                        user: UserId::from_uuid(row.user_id),
                        class: ClassId::from_uuid(row.class_id),
                    },
                    password: row.card_password_enc,
                };
                (StudentId::from_uuid(row.id), card)
            })
            .collect())
    }

    async fn open(
        &self,
        tenant: TenantId,
        cards: &[(StudentId, SealedCard)],
    ) -> Result<HashMap<StudentId, CardPassword>, StudentPortError> {
        if cards.is_empty() {
            return Ok(HashMap::new());
        }
        let dek = self.dek(tenant).await?;
        let mut opened = HashMap::with_capacity(cards.len());
        for (student, card) in cards {
            match decrypt(&dek, tenant, *student, &card.password) {
                Some(password) => {
                    opened.insert(*student, password);
                }
                None => tracing::warn!(student_id = %student, "password Kartu Login rusak"),
            }
        }
        Ok(opened)
    }

    async fn record(
        &self,
        tenant: TenantId,
        entries: &[AuditEntry],
    ) -> Result<(), StudentPortError> {
        if entries.is_empty() {
            return Ok(());
        }
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        for entry in entries {
            insert_audit_entry(&mut tx, entry).await.map_err(port)?;
        }
        tx.commit().await.map_err(port)
    }
}

impl CardCredentials for PgCardCredentials {
    fn generate(&self) -> CardPassword {
        CardPassword::generate(|len| {
            // Penolakan nilai di atas kelipatan terbesar agar setiap huruf sama peluangnya.
            let limit = 256 - 256 % len;
            loop {
                let byte = usize::from(rand::random::<u8>());
                if byte < limit {
                    return byte % len;
                }
            }
        })
    }

    async fn hash(&self, password: &CardPassword) -> Result<String, StudentPortError> {
        self.hasher
            .hash(password.expose().to_owned())
            .await
            .map_err(port)
    }

    async fn seal(
        &self,
        tenant: TenantId,
        student: StudentId,
        password: &CardPassword,
    ) -> Result<Vec<u8>, StudentPortError> {
        encrypt(&self.dek(tenant).await?, tenant, student, password)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pola_pencarian_di_escape() {
        assert_eq!(contains_pattern("ani"), "%ani%");
        assert_eq!(contains_pattern(r"10%_a\b"), r"%10\%\_a\\b%");
    }
}
