//! `exam_participants` dan `participant_status_history` (PRD EXM-11; BE §13.5; Q-130 opsi a) lewat
//! [`TenantTx`].
//!
//! - **Baris peserta** dibuat malas berstatus `terjadwal` (`INSERT … ON CONFLICT DO NOTHING`), lalu
//!   dibaca ulang dengan snapshot baru sehingga pembuatan bersamaan menghasilkan baris yang sama.
//! - **Perpindahan status** mengunci baris peserta `FOR UPDATE` (kunci yang sama dengan submit,
//!   BE §13.3), memeriksa diagram lewat `domain::participant::transition`, memperbarui kolom waktu,
//!   lalu menulis jejak dengan pelakunya dalam transaksi yang sama. Perpindahan yang ditolak tidak
//!   mengubah apa pun.

use application::ports::participants::{ParticipantPortError, ParticipantStore, TransitionOutcome};
use domain::exam::ExamId;
use domain::participant::{
    ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus, transition,
};
use domain::student::StudentId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgTenantUnitOfWork;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ParticipantPortError {
    ParticipantPortError::new(err)
}

#[derive(Clone)]
pub struct PgParticipants {
    uow: PgTenantUnitOfWork,
}

impl PgParticipants {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl ParticipantStore for PgParticipants {
    async fn ensure(
        &self,
        tenant: TenantId,
        exam: ExamId,
        student: StudentId,
    ) -> Result<Option<ParticipantId>, ParticipantPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        sqlx::query!(
            "INSERT INTO exam_participants (tenant_id, id, exam_id, student_id)
             SELECT $1, $2, e.id, s.id
               FROM exams e, students s
              WHERE e.tenant_id = $1 AND e.id = $3 AND e.deleted_at IS NULL
                AND s.tenant_id = $1 AND s.id = $4 AND s.deleted_at IS NULL
             ON CONFLICT (tenant_id, exam_id, student_id) DO NOTHING",
            tenant.as_uuid(),
            Uuid::now_v7(),
            exam.as_uuid(),
            student.as_uuid(),
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        let id = sqlx::query_scalar!(
            "SELECT p.id
               FROM exam_participants p
               JOIN exams e ON e.tenant_id = p.tenant_id AND e.id = p.exam_id
               JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
              WHERE p.tenant_id = $1 AND p.exam_id = $2 AND p.student_id = $3
                AND e.deleted_at IS NULL AND s.deleted_at IS NULL",
            tenant.as_uuid(),
            exam.as_uuid(),
            student.as_uuid(),
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(id.map(ParticipantId::from_uuid))
    }

    async fn transition(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        event: ParticipantEvent,
        actor: ParticipantActor,
    ) -> Result<TransitionOutcome, ParticipantPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(current) = sqlx::query_scalar!(
            "SELECT status FROM exam_participants WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
            tenant.as_uuid(),
            participant.as_uuid(),
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?
        else {
            return Ok(TransitionOutcome::NotFound);
        };
        let from = ParticipantStatus::parse(&current).map_err(port)?;
        let Ok(to) = transition(from, event) else {
            return Ok(TransitionOutcome::Invalid { from });
        };
        sqlx::query!(
            "UPDATE exam_participants
                SET status = $3,
                    started_at = CASE WHEN $4 = 'start' THEN COALESCE(started_at, now())
                                      ELSE started_at END,
                    finished_at = CASE WHEN $3 = 'selesai' THEN now() END,
                    strike_reset_at = CASE WHEN $4 = 'unblock' THEN now()
                                           ELSE strike_reset_at END,
                    updated_at = now()
              WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            participant.as_uuid(),
            to.as_str(),
            event.as_str(),
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        let (actor_type, actor_id) = match actor {
            ParticipantActor::User(user) => ("user", Some(user.as_uuid())),
            ParticipantActor::System => ("system", None),
        };
        sqlx::query!(
            "INSERT INTO participant_status_history
                 (tenant_id, id, participant_id, from_status, to_status, event, actor_type, actor_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            tenant.as_uuid(),
            Uuid::now_v7(),
            participant.as_uuid(),
            from.as_str(),
            to.as_str(),
            event.as_str(),
            actor_type,
            actor_id,
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(TransitionOutcome::Changed { from, to })
    }
}
