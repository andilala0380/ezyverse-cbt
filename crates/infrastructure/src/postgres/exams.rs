//! `exams`, `exam_questions`, `exam_session_windows`, dan `exam_classes` (PRD EXM-01..03, 05..08;
//! Q-128, Q-129 opsi a) lewat [`TenantTx`].
//!
//! - **Token:** 6 digit dari CSPRNG (`rand::random_range` memakai `ThreadRng`, ChaCha yang
//!   di-seed dari OS) saat ujian dibuat atau saat diminta dibuat ulang.
//! - **Daftar soal:** saat ujian dibuat atau paketnya diganti, baris paket dikunci `FOR SHARE` lalu
//!   `exam_questions` diisi seluruh soal paket yang belum dihapus. Membuat dan menghapus soal
//!   mengunci paket `FOR UPDATE` dan menyinkronkan `exam_questions` (lihat `questions.rs`), dan
//!   menghapus paket menolak paket yang masih dipakai ujian.
//! - **Jadwal dan kelas:** sesi dan kelas yang dirujuk dikunci `FOR SHARE` dan harus belum dihapus;
//!   menghapus sesi atau kelas mengunci barisnya `FOR UPDATE` dan menolak yang masih dirujuk ujian
//!   (lihat `master/`). Keduanya diganti seluruhnya setiap kali ujian disimpan. Jadwal dibaca urut
//!   alami nama sesi (`natural_sort`), kelas urut alami kode kelas.
//! - **SSD konflik kepentingan:** bila paket berganti, batasan RBAC tenant dikunci (kunci yang sama
//!   dengan `AssignRole`) lalu penugasan Pengawas ujian ini milik pemilik paket baru dicek.

use std::collections::HashMap;

use application::ports::audit::AuditEntry;
use application::ports::exams::{
    Exam, ExamBody, ExamPortError, ExamQuery, ExamSaved, ExamScope, ExamStore, NewExam,
};
use domain::exam::{ExamId, ExamToken, SessionWindow};
use domain::identity::{UserId, UserRole};
use domain::master::{ClassId, ExamTypeId, SessionSlotId, SubjectId};
use domain::question_bank::QuestionPackageId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::rbac::{conflict_rule, lock_tenant_rbac};
use super::{PgTenantUnitOfWork, TenantTx};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ExamPortError {
    ExamPortError::new(err)
}

/// Token baru dari CSPRNG.
fn new_token() -> ExamToken {
    ExamToken::from_number(rand::random_range(0..ExamToken::SPACE))
}

struct ExamRow {
    id: Uuid,
    title: String,
    subject_id: Uuid,
    exam_type_id: Uuid,
    package_id: Uuid,
    duration_minutes: i32,
    kkm: i16,
    shuffle_questions: bool,
    shuffle_options: bool,
    show_score: bool,
    hide_token: bool,
    religion_filter: Option<String>,
    late_cut: bool,
    token: String,
    question_count: i64,
    created_by: Uuid,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

/// Jadwal dan kelas peserta sekumpulan ujian.
#[derive(Default)]
struct Children {
    windows: HashMap<Uuid, Vec<(SessionWindow, String)>>,
    classes: HashMap<Uuid, Vec<ClassId>>,
}

impl Children {
    /// Jadwal (urut alami nama sesi) dan kelas peserta (urut alami kode kelas) ujian `ids`.
    async fn load(tx: &mut TenantTx<'_>, ids: &[Uuid]) -> Result<Self, ExamPortError> {
        let mut children = Self::default();
        if ids.is_empty() {
            return Ok(children);
        }
        let tenant = tx.tenant_id().as_uuid();
        let windows = sqlx::query!(
            "SELECT w.exam_id, w.session_slot_id, w.starts_at, w.ends_at, s.name
               FROM exam_session_windows w
               JOIN exam_session_slots s
                 ON s.tenant_id = w.tenant_id AND s.id = w.session_slot_id
              WHERE w.tenant_id = $1 AND w.exam_id = ANY($2)
              ORDER BY w.exam_id, s.name COLLATE natural_sort, s.id",
            tenant,
            ids
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        for row in windows {
            children.windows.entry(row.exam_id).or_default().push((
                SessionWindow {
                    session_slot_id: SessionSlotId::from_uuid(row.session_slot_id),
                    starts_at: row.starts_at,
                    ends_at: row.ends_at,
                },
                row.name,
            ));
        }
        let classes = sqlx::query!(
            "SELECT ec.exam_id, ec.class_id
               FROM exam_classes ec
               JOIN classes c ON c.tenant_id = ec.tenant_id AND c.id = ec.class_id
              WHERE ec.tenant_id = $1 AND ec.exam_id = ANY($2)
              ORDER BY ec.exam_id, c.class_code COLLATE natural_sort, c.id",
            tenant,
            ids
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        for row in classes {
            children
                .classes
                .entry(row.exam_id)
                .or_default()
                .push(ClassId::from_uuid(row.class_id));
        }
        Ok(children)
    }

    fn exam(&mut self, row: ExamRow) -> Result<Exam, ExamPortError> {
        let (session_windows, session_slot_names) = self
            .windows
            .remove(&row.id)
            .unwrap_or_default()
            .into_iter()
            .unzip();
        Ok(Exam {
            id: ExamId::from_uuid(row.id),
            body: ExamBody {
                title: row.title,
                subject_id: SubjectId::from_uuid(row.subject_id),
                exam_type_id: ExamTypeId::from_uuid(row.exam_type_id),
                package_id: QuestionPackageId::from_uuid(row.package_id),
                duration_minutes: row.duration_minutes,
                kkm: row.kkm,
                shuffle_questions: row.shuffle_questions,
                shuffle_options: row.shuffle_options,
                show_score: row.show_score,
                hide_token: row.hide_token,
                session_windows,
                class_ids: self.classes.remove(&row.id).unwrap_or_default(),
                religion_filter: row.religion_filter,
                late_cut: row.late_cut,
            },
            token: ExamToken::parse(&row.token)
                .ok_or_else(|| port("token ujian tersimpan tidak sah"))?,
            question_count: u32::try_from(row.question_count).map_err(port)?,
            session_slot_names,
            created_by: UserId::from_uuid(row.created_by),
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// Ujian lengkap dari baris `rows`, urutan tetap.
async fn exams_of(tx: &mut TenantTx<'_>, rows: Vec<ExamRow>) -> Result<Vec<Exam>, ExamPortError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut children = Children::load(tx, &ids).await?;
    rows.into_iter().map(|row| children.exam(row)).collect()
}

async fn fetch_exam(tx: &mut TenantTx<'_>, id: ExamId) -> Result<Option<Exam>, ExamPortError> {
    let row = sqlx::query_as!(
        ExamRow,
        r#"SELECT e.id, e.title, e.subject_id, e.exam_type_id, e.package_id, e.duration_minutes,
                  e.kkm, e.shuffle_questions, e.shuffle_options, e.show_score, e.hide_token,
                  e.religion_filter, e.late_cut, e.token, e.created_by, e.created_at,
                  e.updated_at,
                  (SELECT count(*) FROM exam_questions q
                    WHERE q.tenant_id = e.tenant_id AND q.exam_id = e.id) AS "question_count!"
             FROM exams e
            WHERE e.tenant_id = $1 AND e.id = $2 AND e.deleted_at IS NULL"#,
        tx.tenant_id().as_uuid(),
        id.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    Ok(exams_of(tx, row.into_iter().collect()).await?.pop())
}

/// Mengunci paket yang belum dihapus `FOR SHARE`; `false` bila paket tidak ada.
async fn lock_package(
    tx: &mut TenantTx<'_>,
    package: QuestionPackageId,
) -> Result<bool, ExamPortError> {
    let found = sqlx::query_scalar!(
        "SELECT id FROM question_packages
          WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
            FOR SHARE",
        tx.tenant_id().as_uuid(),
        package.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    Ok(found.is_some())
}

/// Posisi di `wanted` yang tidak ada di `found`.
fn missing(wanted: &[Uuid], found: &[Uuid]) -> Vec<usize> {
    wanted
        .iter()
        .enumerate()
        .filter(|(_, id)| !found.contains(id))
        .map(|(at, _)| at)
        .collect()
}

/// Mengunci sesi dan kelas yang dirujuk `body` `FOR SHARE`; `Some` berisi posisi yang sesi atau
/// kelasnya tidak ada atau sudah dihapus.
async fn lock_refs(
    tx: &mut TenantTx<'_>,
    body: &ExamBody,
) -> Result<Option<ExamSaved>, ExamPortError> {
    let tenant = tx.tenant_id().as_uuid();
    let slots: Vec<Uuid> = body
        .session_windows
        .iter()
        .map(|w| w.session_slot_id.as_uuid())
        .collect();
    let classes: Vec<Uuid> = body.class_ids.iter().map(ClassId::as_uuid).collect();
    let found_slots = sqlx::query_scalar!(
        "SELECT id FROM exam_session_slots
          WHERE tenant_id = $1 AND id = ANY($2) AND deleted_at IS NULL
          ORDER BY id
            FOR SHARE",
        tenant,
        &slots
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let found_classes = sqlx::query_scalar!(
        "SELECT id FROM classes
          WHERE tenant_id = $1 AND id = ANY($2) AND deleted_at IS NULL
          ORDER BY id
            FOR SHARE",
        tenant,
        &classes
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let sessions = missing(&slots, &found_slots);
    let classes = missing(&classes, &found_classes);
    Ok((!sessions.is_empty() || !classes.is_empty())
        .then_some(ExamSaved::UnknownRefs { sessions, classes }))
}

/// Mengisi `exam_questions` dengan seluruh soal paket yang belum dihapus.
async fn fill_questions(
    tx: &mut TenantTx<'_>,
    exam: ExamId,
    package: QuestionPackageId,
) -> Result<(), ExamPortError> {
    sqlx::query!(
        "INSERT INTO exam_questions (tenant_id, exam_id, question_id, sort_order)
         SELECT tenant_id, $2, id, sort_order FROM questions
          WHERE tenant_id = $1 AND package_id = $3 AND deleted_at IS NULL",
        tx.tenant_id().as_uuid(),
        exam.as_uuid(),
        package.as_uuid()
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    Ok(())
}

/// Mengganti jadwal dan kelas peserta ujian `exam` dengan isi `body`.
async fn replace_children(
    tx: &mut TenantTx<'_>,
    exam: ExamId,
    body: &ExamBody,
) -> Result<(), ExamPortError> {
    let tenant = tx.tenant_id().as_uuid();
    sqlx::query!(
        "DELETE FROM exam_session_windows WHERE tenant_id = $1 AND exam_id = $2",
        tenant,
        exam.as_uuid()
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    sqlx::query!(
        "DELETE FROM exam_classes WHERE tenant_id = $1 AND exam_id = $2",
        tenant,
        exam.as_uuid()
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    let slots: Vec<Uuid> = body
        .session_windows
        .iter()
        .map(|w| w.session_slot_id.as_uuid())
        .collect();
    let starts: Vec<OffsetDateTime> = body.session_windows.iter().map(|w| w.starts_at).collect();
    let ends: Vec<OffsetDateTime> = body.session_windows.iter().map(|w| w.ends_at).collect();
    sqlx::query!(
        "INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
         SELECT $1, $2, w.slot, w.starts_at, w.ends_at
           FROM UNNEST($3::uuid[], $4::timestamptz[], $5::timestamptz[])
                AS w (slot, starts_at, ends_at)",
        tenant,
        exam.as_uuid(),
        &slots,
        &starts,
        &ends
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    let classes: Vec<Uuid> = body.class_ids.iter().map(ClassId::as_uuid).collect();
    sqlx::query!(
        "INSERT INTO exam_classes (tenant_id, exam_id, class_id)
         SELECT $1, $2, c FROM UNNEST($3::uuid[]) AS c",
        tenant,
        exam.as_uuid(),
        &classes
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    Ok(())
}

/// SSD konflik kepentingan (Q-129) untuk ujian `exam` yang paketnya diganti ke `package`: ID baris
/// yang menyala bila pemilik paket itu Pengawas ujian ini. Pemanggil memegang kunci RBAC tenant.
async fn package_conflict(
    tx: &mut TenantTx<'_>,
    exam: ExamId,
    package: QuestionPackageId,
) -> Result<Option<Uuid>, ExamPortError> {
    let Some(rule) = conflict_rule(tx).await.map_err(port)? else {
        return Ok(None);
    };
    let proctor = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM user_role_assignments a
                 JOIN roles r ON r.tenant_id = a.tenant_id AND r.id = a.role_id
                 JOIN question_packages p ON p.tenant_id = a.tenant_id AND p.id = $3
                WHERE a.tenant_id = $1 AND a.exam_id = $2 AND a.user_id = p.owner_id
                  AND r.is_system AND r.key = $4
                  AND (a.valid_until IS NULL OR a.valid_until > now())
           ) AS "proctor!""#,
        tx.tenant_id().as_uuid(),
        exam.as_uuid(),
        package.as_uuid(),
        UserRole::Pengawas.as_str()
    )
    .fetch_one(tx.conn())
    .await
    .map_err(port)?;
    Ok(proctor.then_some(rule))
}

#[derive(Clone)]
pub struct PgExams {
    uow: PgTenantUnitOfWork,
}

impl PgExams {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl ExamStore for PgExams {
    async fn religions(&self, tenant: TenantId) -> Result<Vec<String>, ExamPortError> {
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
        scope: &ExamScope,
        query: &ExamQuery,
    ) -> Result<Vec<Exam>, ExamPortError> {
        let (after_at, after_id) = match query.after {
            Some((at, id)) => (Some(at), Some(id.as_uuid())),
            None => (None, None),
        };
        let exams: Vec<Uuid> = scope.exams.iter().map(ExamId::as_uuid).collect();
        let subjects: Vec<Uuid> = scope.subjects.iter().map(SubjectId::as_uuid).collect();
        let classes: Vec<Uuid> = scope.classes.iter().map(ClassId::as_uuid).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_as!(
            ExamRow,
            r#"SELECT e.id, e.title, e.subject_id, e.exam_type_id, e.package_id,
                      e.duration_minutes, e.kkm, e.shuffle_questions, e.shuffle_options,
                      e.show_score, e.hide_token, e.religion_filter, e.late_cut, e.token,
                      e.created_by, e.created_at, e.updated_at,
                      (SELECT count(*) FROM exam_questions q
                        WHERE q.tenant_id = e.tenant_id AND q.exam_id = e.id) AS "question_count!"
                 FROM exams e
                WHERE e.tenant_id = $1 AND e.deleted_at IS NULL
                  AND ($2 OR e.id = ANY($3) OR e.subject_id = ANY($4)
                       OR EXISTS (SELECT 1 FROM exam_classes c
                                   WHERE c.tenant_id = e.tenant_id AND c.exam_id = e.id
                                     AND c.class_id = ANY($5)))
                  AND ($6::timestamptz IS NULL OR (e.created_at, e.id) > ($6, $7::uuid))
                ORDER BY e.created_at, e.id
                LIMIT $8"#,
            tenant.as_uuid(),
            scope.all,
            &exams,
            &subjects,
            &classes,
            after_at,
            after_id,
            i64::from(query.fetch)
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        let exams = exams_of(&mut tx, rows).await?;
        tx.commit().await.map_err(port)?;
        Ok(exams)
    }

    async fn find(&self, tenant: TenantId, id: ExamId) -> Result<Option<Exam>, ExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let found = fetch_exam(&mut tx, id).await?;
        tx.commit().await.map_err(port)?;
        Ok(found)
    }

    async fn create(
        &self,
        tenant: TenantId,
        exam: &NewExam,
        audit: &AuditEntry,
    ) -> Result<ExamSaved, ExamPortError> {
        let body = &exam.body;
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        if !lock_package(&mut tx, body.package_id).await? {
            return Ok(ExamSaved::PackageUnavailable);
        }
        if let Some(refused) = lock_refs(&mut tx, body).await? {
            return Ok(refused);
        }
        let token = new_token();
        sqlx::query!(
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, shuffle_questions, shuffle_options,
                                show_score, hide_token, religion_filter, late_cut, token,
                                created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
            tenant.as_uuid(),
            exam.id.as_uuid(),
            body.title,
            body.subject_id.as_uuid(),
            body.exam_type_id.as_uuid(),
            body.package_id.as_uuid(),
            body.duration_minutes,
            body.kkm,
            body.shuffle_questions,
            body.shuffle_options,
            body.show_score,
            body.hide_token,
            body.religion_filter,
            body.late_cut,
            token.as_str(),
            exam.created_by.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        fill_questions(&mut tx, exam.id, body.package_id).await?;
        replace_children(&mut tx, exam.id, body).await?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let created = fetch_exam(&mut tx, exam.id)
            .await?
            .ok_or_else(|| port("ujian yang baru dibuat tidak terbaca"))?;
        tx.commit().await.map_err(port)?;
        Ok(ExamSaved::Saved(Box::new(created)))
    }

    async fn update(
        &self,
        tenant: TenantId,
        id: ExamId,
        body: &ExamBody,
        regenerate_token: bool,
        audit: &AuditEntry,
    ) -> Result<ExamSaved, ExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let previous = sqlx::query_scalar!(
            "SELECT package_id FROM exams
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
                FOR UPDATE",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let Some(previous) = previous.map(QuestionPackageId::from_uuid) else {
            return Ok(ExamSaved::NotFound);
        };
        let package_changed = previous != body.package_id;
        if package_changed && !lock_package(&mut tx, body.package_id).await? {
            return Ok(ExamSaved::PackageUnavailable);
        }
        if let Some(refused) = lock_refs(&mut tx, body).await? {
            return Ok(refused);
        }
        if package_changed {
            lock_tenant_rbac(&mut tx).await.map_err(port)?;
            if let Some(constraint_id) = package_conflict(&mut tx, id, body.package_id).await? {
                return Ok(ExamSaved::ConflictOfInterest { constraint_id });
            }
        }
        let token = regenerate_token.then(new_token);
        sqlx::query!(
            "UPDATE exams
                SET title = $3, subject_id = $4, exam_type_id = $5, package_id = $6,
                    duration_minutes = $7, kkm = $8, shuffle_questions = $9,
                    shuffle_options = $10, show_score = $11, hide_token = $12,
                    religion_filter = $13, late_cut = $14,
                    token = COALESCE($15, token), updated_at = now()
              WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            id.as_uuid(),
            body.title,
            body.subject_id.as_uuid(),
            body.exam_type_id.as_uuid(),
            body.package_id.as_uuid(),
            body.duration_minutes,
            body.kkm,
            body.shuffle_questions,
            body.shuffle_options,
            body.show_score,
            body.hide_token,
            body.religion_filter,
            body.late_cut,
            token.as_ref().map(ExamToken::as_str)
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if package_changed {
            sqlx::query!(
                "DELETE FROM exam_questions WHERE tenant_id = $1 AND exam_id = $2",
                tenant.as_uuid(),
                id.as_uuid()
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
            fill_questions(&mut tx, id, body.package_id).await?;
        }
        replace_children(&mut tx, id, body).await?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let updated = fetch_exam(&mut tx, id)
            .await?
            .ok_or_else(|| port("ujian yang baru disunting tidak terbaca"))?;
        tx.commit().await.map_err(port)?;
        Ok(ExamSaved::Saved(Box::new(updated)))
    }

    async fn delete(
        &self,
        tenant: TenantId,
        id: ExamId,
        audit: &AuditEntry,
    ) -> Result<bool, ExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let deleted = sqlx::query!(
            "UPDATE exams SET deleted_at = now(), updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if deleted.rows_affected() == 0 {
            return Ok(false);
        }
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(true)
    }
}
