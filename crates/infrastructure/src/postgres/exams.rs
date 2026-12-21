//! `exams` dan `exam_questions` (PRD EXM-01..03; Q-128 opsi a) lewat [`TenantTx`].
//!
//! - **Token:** 6 digit dari CSPRNG (`rand::random_range` memakai `ThreadRng`, ChaCha yang
//!   di-seed dari OS) saat ujian dibuat atau saat diminta dibuat ulang.
//! - **Daftar soal:** saat ujian dibuat atau paketnya diganti, baris paket dikunci `FOR SHARE` lalu
//!   `exam_questions` diisi seluruh soal paket yang belum dihapus. Membuat dan menghapus soal
//!   mengunci paket `FOR UPDATE` dan menyinkronkan `exam_questions` (lihat `questions.rs`), dan
//!   menghapus paket menolak paket yang masih dipakai ujian.

use application::ports::audit::AuditEntry;
use application::ports::exams::{
    Exam, ExamBody, ExamPortError, ExamQuery, ExamSaved, ExamScope, ExamStore, NewExam,
};
use domain::exam::{ExamId, ExamToken};
use domain::identity::UserId;
use domain::master::{ExamTypeId, SubjectId};
use domain::question_bank::QuestionPackageId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::insert_audit_entry;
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
    token: String,
    question_count: i64,
    created_by: Uuid,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TryFrom<ExamRow> for Exam {
    type Error = ExamPortError;

    fn try_from(row: ExamRow) -> Result<Self, Self::Error> {
        Ok(Self {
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
            },
            token: ExamToken::parse(&row.token)
                .ok_or_else(|| port("token ujian tersimpan tidak sah"))?,
            question_count: u32::try_from(row.question_count).map_err(port)?,
            created_by: UserId::from_uuid(row.created_by),
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

async fn fetch_exam(tx: &mut TenantTx<'_>, id: ExamId) -> Result<Option<Exam>, ExamPortError> {
    let row = sqlx::query_as!(
        ExamRow,
        r#"SELECT e.id, e.title, e.subject_id, e.exam_type_id, e.package_id, e.duration_minutes,
                  e.kkm, e.shuffle_questions, e.shuffle_options, e.show_score, e.hide_token,
                  e.token, e.created_by, e.created_at, e.updated_at,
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
    row.map(Exam::try_from).transpose()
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
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_as!(
            ExamRow,
            r#"SELECT e.id, e.title, e.subject_id, e.exam_type_id, e.package_id,
                      e.duration_minutes, e.kkm, e.shuffle_questions, e.shuffle_options,
                      e.show_score, e.hide_token, e.token, e.created_by, e.created_at,
                      e.updated_at,
                      (SELECT count(*) FROM exam_questions q
                        WHERE q.tenant_id = e.tenant_id AND q.exam_id = e.id) AS "question_count!"
                 FROM exams e
                WHERE e.tenant_id = $1 AND e.deleted_at IS NULL
                  AND ($2 OR e.id = ANY($3) OR e.subject_id = ANY($4))
                  AND ($5::timestamptz IS NULL OR (e.created_at, e.id) > ($5, $6::uuid))
                ORDER BY e.created_at, e.id
                LIMIT $7"#,
            tenant.as_uuid(),
            scope.all,
            &exams,
            &subjects,
            after_at,
            after_id,
            i64::from(query.fetch)
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter().map(Exam::try_from).collect()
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
        let token = new_token();
        sqlx::query!(
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, shuffle_questions, shuffle_options,
                                show_score, hide_token, token, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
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
            token.as_str(),
            exam.created_by.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        fill_questions(&mut tx, exam.id, body.package_id).await?;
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
        let token = regenerate_token.then(new_token);
        sqlx::query!(
            "UPDATE exams
                SET title = $3, subject_id = $4, exam_type_id = $5, package_id = $6,
                    duration_minutes = $7, kkm = $8, shuffle_questions = $9,
                    shuffle_options = $10, show_score = $11, hide_token = $12,
                    token = COALESCE($13, token), updated_at = now()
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
