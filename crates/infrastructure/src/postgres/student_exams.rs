//! Ujian tempat siswa menjadi peserta (PRD STU-01, 04, EXM-05..08; Q-131 opsi a) lewat
//! [`TenantTx`](super::TenantTx).
//!
//! Peserta = siswa dengan akun aktif yang belum dihapus, kelasnya terdaftar di `exam_classes`,
//! agamanya memenuhi `religion_filter` (NULL = semua; ejaan keduanya mengikuti daftar agama
//! tenant), dan sesinya punya baris di `exam_session_windows` ujian itu; ujian belum dihapus.
//! Jendela peserta = jendela sesinya.

use application::ports::student_exams::{StudentExam, StudentExamPortError, StudentExamStore};
use domain::exam::{ExamId, ExamToken};
use domain::identity::UserId;
use domain::master::SubjectId;
use domain::participant::ParticipantStatus;
use domain::student::StudentId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgTenantUnitOfWork;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> StudentExamPortError {
    StudentExamPortError::new(err)
}

#[derive(Clone)]
pub struct PgStudentExams {
    uow: PgTenantUnitOfWork,
}

impl PgStudentExams {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }

    /// Ujian peserta milik `user`; hanya `exam` bila diberikan.
    async fn query(
        &self,
        tenant: TenantId,
        user: UserId,
        exam: Option<ExamId>,
    ) -> Result<Vec<StudentExam>, StudentExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            r#"SELECT e.id, s.id AS student_id, e.title, e.subject_id,
                      sub.name AS subject_name, et.name AS exam_type_name, e.duration_minutes,
                      (SELECT count(*)
                         FROM exam_questions eq
                         JOIN questions q ON q.tenant_id = eq.tenant_id AND q.id = eq.question_id
                        WHERE eq.tenant_id = e.tenant_id AND eq.exam_id = e.id
                          AND q.deleted_at IS NULL) AS "question_count!",
                      e.religion_filter, slot.name AS session_slot_name, w.starts_at, w.ends_at,
                      COALESCE(p.status, 'terjadwal') AS "status!", e.hide_token, e.token,
                      e.created_by
                 FROM students s
                 JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
                 JOIN exam_classes ec ON ec.tenant_id = s.tenant_id AND ec.class_id = s.class_id
                 JOIN exams e ON e.tenant_id = ec.tenant_id AND e.id = ec.exam_id
                 JOIN exam_session_windows w
                   ON w.tenant_id = e.tenant_id AND w.exam_id = e.id
                  AND w.session_slot_id = s.session_slot_id
                 JOIN exam_session_slots slot
                   ON slot.tenant_id = w.tenant_id AND slot.id = w.session_slot_id
                 JOIN subjects sub ON sub.tenant_id = e.tenant_id AND sub.id = e.subject_id
                 JOIN exam_types et ON et.tenant_id = e.tenant_id AND et.id = e.exam_type_id
                 LEFT JOIN exam_participants p
                   ON p.tenant_id = e.tenant_id AND p.exam_id = e.id AND p.student_id = s.id
                WHERE s.tenant_id = $1 AND s.user_id = $2 AND s.deleted_at IS NULL
                  AND u.status = 'active'
                  AND e.deleted_at IS NULL
                  AND (e.religion_filter IS NULL OR e.religion_filter = s.religion)
                  AND ($3::uuid IS NULL OR e.id = $3)
                ORDER BY w.starts_at, e.title, e.id"#,
            tenant.as_uuid(),
            user.as_uuid(),
            exam.map(|id| id.as_uuid()) as Option<Uuid>,
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter()
            .map(|row| {
                Ok(StudentExam {
                    id: ExamId::from_uuid(row.id),
                    student: StudentId::from_uuid(row.student_id),
                    title: row.title,
                    subject_id: SubjectId::from_uuid(row.subject_id),
                    subject_name: row.subject_name,
                    exam_type_name: row.exam_type_name,
                    duration_minutes: row.duration_minutes,
                    question_count: u32::try_from(row.question_count).map_err(port)?,
                    religion_filter: row.religion_filter,
                    session_slot_name: row.session_slot_name,
                    starts_at: row.starts_at,
                    ends_at: row.ends_at,
                    status: ParticipantStatus::parse(&row.status).map_err(port)?,
                    hide_token: row.hide_token,
                    token: ExamToken::parse(&row.token)
                        .ok_or_else(|| port("token ujian tersimpan tidak sah"))?,
                    created_by: UserId::from_uuid(row.created_by),
                })
            })
            .collect()
    }
}

impl StudentExamStore for PgStudentExams {
    async fn list(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> Result<Vec<StudentExam>, StudentExamPortError> {
        self.query(tenant, user, None).await
    }

    async fn find(
        &self,
        tenant: TenantId,
        user: UserId,
        exam: ExamId,
    ) -> Result<Option<StudentExam>, StudentExamPortError> {
        Ok(self
            .query(tenant, user, Some(exam))
            .await?
            .into_iter()
            .next())
    }
}
