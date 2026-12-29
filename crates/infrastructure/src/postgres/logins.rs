//! Peserta ujian aktif yang belum mulai (BE §11.7, ADR-0024) lewat [`TenantTx`](super::TenantTx).
//! Siapa peserta sama dengan [`super::student_exams`].

use application::ports::identity::PortError;
use application::ports::logins::{ActiveExam, LoginRosters, StartedStudent, WaitingStudent};
use domain::exam::ExamId;
use domain::exam_time::MONITOR_LEAD;
use domain::identity::UserId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::PgTenantUnitOfWork;
use super::tenancy::live_tenants;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PortError {
    PortError::new(err)
}

/// Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgLoginRosters {
    pool: PgPool,
    uow: PgTenantUnitOfWork,
}

impl PgLoginRosters {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool.clone()),
            pool,
        }
    }

    /// [`LoginRosters::active`] pada waktu `at`; bawaan jam database.
    pub async fn active_at(
        &self,
        tenant: TenantId,
        at: Option<OffsetDateTime>,
    ) -> Result<Vec<ActiveExam>, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let exams = sqlx::query_scalar!(
            r#"SELECT e.id
                 FROM exams e
                WHERE e.tenant_id = $1 AND e.deleted_at IS NULL
                  AND EXISTS (SELECT 1 FROM exam_session_windows w
                               WHERE w.tenant_id = e.tenant_id AND w.exam_id = e.id
                                 AND w.starts_at <= COALESCE($2, now()) + make_interval(mins => $3)
                                 AND (w.ends_at >= COALESCE($2, now())
                                      OR w.ends_at + make_interval(mins => exam_extension_minutes(
                                             w.tenant_id, w.exam_id, w.session_slot_id, NULL))
                                         >= COALESCE($2, now())))
                ORDER BY e.id"#,
            tenant.as_uuid(),
            at,
            i32::try_from(MONITOR_LEAD.whole_minutes()).map_err(port)?,
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        if exams.is_empty() {
            tx.commit().await.map_err(port)?;
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"SELECT e.id AS exam_id, s.id AS student_id, s.user_id, p.id AS "participant_id?"
                 FROM exams e
                 JOIN exam_classes ec ON ec.tenant_id = e.tenant_id AND ec.exam_id = e.id
                 JOIN students s ON s.tenant_id = ec.tenant_id AND s.class_id = ec.class_id
                 JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
                 JOIN exam_session_windows w
                   ON w.tenant_id = e.tenant_id AND w.exam_id = e.id
                  AND w.session_slot_id = s.session_slot_id
                 LEFT JOIN exam_participants p
                   ON p.tenant_id = e.tenant_id AND p.exam_id = e.id AND p.student_id = s.id
                WHERE e.tenant_id = $1 AND e.id = ANY($2)
                  AND s.deleted_at IS NULL AND u.status = 'active'
                  AND (e.religion_filter IS NULL OR e.religion_filter = s.religion)
                  AND COALESCE(p.status, 'terjadwal') = 'terjadwal'
                ORDER BY e.id, s.id"#,
            tenant.as_uuid(),
            &exams
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        let mut active: Vec<ActiveExam> = exams
            .into_iter()
            .map(|id| ActiveExam {
                exam: ExamId::from_uuid(id),
                waiting: Vec::new(),
            })
            .collect();
        for row in rows {
            let exam = ExamId::from_uuid(row.exam_id);
            if let Some(active) = active.iter_mut().find(|a| a.exam == exam) {
                active.waiting.push(WaitingStudent {
                    student: StudentId::from_uuid(row.student_id),
                    user: UserId::from_uuid(row.user_id),
                    participant: row.participant_id.map(ParticipantId::from_uuid),
                });
            }
        }
        Ok(active)
    }
}

impl LoginRosters for PgLoginRosters {
    async fn tenants(&self) -> Result<Vec<TenantId>, PortError> {
        live_tenants(&self.pool).await.map_err(port)
    }

    async fn active(&self, tenant: TenantId) -> Result<Vec<ActiveExam>, PortError> {
        self.active_at(tenant, None).await
    }

    async fn started(
        &self,
        tenant: TenantId,
        exam: ExamId,
        students: &[StudentId],
    ) -> Result<Vec<StartedStudent>, PortError> {
        let students: Vec<Uuid> = students.iter().map(|id| id.as_uuid()).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            "SELECT id, student_id, status
               FROM exam_participants
              WHERE tenant_id = $1 AND exam_id = $2 AND student_id = ANY($3)
                AND status <> 'terjadwal'
              ORDER BY student_id",
            tenant.as_uuid(),
            exam.as_uuid(),
            &students
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter()
            .map(|row| {
                Ok(StartedStudent {
                    student: StudentId::from_uuid(row.student_id),
                    participant: ParticipantId::from_uuid(row.id),
                    status: ParticipantStatus::parse(&row.status).map_err(port)?,
                })
            })
            .collect()
    }
}
