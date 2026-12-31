//! Kumpulkan otomatis saat waktu habis (PRD PRC-10; BE §12, §13.2; ADR-0031) lewat
//! [`TenantTx`](super::TenantTx). Setiap peserta satu transaksi: status dan tenggatnya diperiksa
//! ulang sesudah barisnya terkunci, sehingga submit, tambah waktu, dan worker lain yang bersamaan
//! tidak membuatnya terkumpul dua kali atau terlalu cepat.

use application::ports::auto_submit::{ExpiredExam, ExpiredExams, ExpiredParticipant};
use application::ports::identity::PortError;
use application::ports::notifications::{NewNotification, NotificationLog};
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::participant::{ParticipantActor, ParticipantEvent, ParticipantId, transition};
use domain::student::StudentId;
use domain::tenant::TenantId;
use sqlx::PgPool;

use super::tenancy::live_tenants;
use super::{PgTenantUnitOfWork, notifications, participants, proctoring};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PortError {
    PortError::new(err)
}

/// Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgExpiredExams {
    pool: PgPool,
    uow: PgTenantUnitOfWork,
}

impl PgExpiredExams {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool.clone()),
            pool,
        }
    }

    /// Tanpa `even_if_off`, kosong bila tenant tidak menyalakan `auto_submit_expired`.
    async fn due(
        &self,
        tenant: TenantId,
        even_if_off: bool,
    ) -> Result<Vec<ExpiredExam>, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            r#"SELECT p.exam_id, e.title, p.id, p.student_id, s.user_id,
                      p.started_at AS "started_at!",
                      w.starts_at, w.ends_at, e.duration_minutes, e.late_cut,
                      exam_extension_minutes(w.tenant_id, w.exam_id, w.session_slot_id, p.id)
                          AS "extension_minutes!",
                      now() AS "now!"
                 FROM tenant_settings t
                 JOIN exam_participants p ON p.tenant_id = t.tenant_id
                 JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
                 JOIN exams e ON e.tenant_id = p.tenant_id AND e.id = p.exam_id
                 JOIN exam_session_windows w
                   ON w.tenant_id = p.tenant_id AND w.exam_id = p.exam_id
                  AND w.session_slot_id = s.session_slot_id
                WHERE t.tenant_id = $1 AND (t.auto_submit_expired OR $2)
                  AND p.status IN ('berlangsung', 'diblokir')
                  AND e.deleted_at IS NULL
                ORDER BY p.exam_id, p.id"#,
            tenant.as_uuid(),
            even_if_off,
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        let mut expired: Vec<ExpiredExam> = Vec::new();
        for row in rows {
            let time = ExamTime {
                starts_at: row.starts_at,
                ends_at: row.ends_at,
                duration_minutes: row.duration_minutes,
                late_cut: row.late_cut,
                extension_minutes: u32::try_from(row.extension_minutes).map_err(port)?,
            };
            if !time.auto_submit_due(row.started_at, row.now) {
                continue;
            }
            let exam = ExamId::from_uuid(row.exam_id);
            let participant = ExpiredParticipant {
                participant: ParticipantId::from_uuid(row.id),
                student: StudentId::from_uuid(row.student_id),
                user: UserId::from_uuid(row.user_id),
            };
            // Baris urut ujian.
            match expired.last_mut() {
                Some(last) if last.exam == exam => last.participants.push(participant),
                _ => expired.push(ExpiredExam {
                    exam,
                    title: row.title,
                    participants: vec![participant],
                }),
            }
        }
        Ok(expired)
    }
}

impl ExpiredExams for PgExpiredExams {
    async fn tenants(&self) -> Result<Vec<TenantId>, PortError> {
        live_tenants(&self.pool).await.map_err(port)
    }

    async fn expired(&self, tenant: TenantId) -> Result<Vec<ExpiredExam>, PortError> {
        self.due(tenant, false).await
    }

    async fn preview(&self, tenant: TenantId) -> Result<Vec<ExpiredExam>, PortError> {
        self.due(tenant, true).await
    }

    async fn collect(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> Result<bool, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(locked) = participants::lock(tx.conn(), tenant, participant)
            .await
            .map_err(port)?
        else {
            return Ok(false);
        };
        let (from, event) = (locked.status, ParticipantEvent::AutoSubmit);
        let (Ok(to), Some(started_at)) = (transition(from, event), locked.started_at) else {
            return Ok(false);
        };
        let due = proctoring::time_of(&mut tx, participant)
            .await
            .map_err(port)?
            .is_some_and(|(time, now)| time.auto_submit_due(started_at, now));
        if !due {
            return Ok(false);
        }
        let actor = ParticipantActor::System;
        participants::apply(tx.conn(), tenant, participant, from, to, event, actor)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(true)
    }
}

impl NotificationLog for PgExpiredExams {
    async fn record(&self, tenant: TenantId, notification: &NewNotification) {
        notifications::record(&self.uow, tenant, notification).await;
    }
}
