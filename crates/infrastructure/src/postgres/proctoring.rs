//! Tindakan pengawas pada seorang peserta (PRD PRC-03, PRC-12; Q-165 opsi a, ADR-0028) lewat
//! [`TenantTx`](super::TenantTx).

use application::ports::proctoring::{
    NewWarning, ProctorPortError, ProctorStore, ProctoredParticipant, SentWarning, WarnOutcome,
};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::tenant::TenantId;
use domain::warning::{WarningId, can_be_warned};
use sqlx::PgPool;
use uuid::Uuid;

use super::PgTenantUnitOfWork;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ProctorPortError {
    ProctorPortError::new(err)
}

#[derive(Clone)]
pub struct PgProctoring {
    uow: PgTenantUnitOfWork,
}

impl PgProctoring {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl ProctorStore for PgProctoring {
    async fn participant(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
    ) -> Result<Option<ProctoredParticipant>, ProctorPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query!(
            "SELECT s.user_id, s.session_slot_id, s.room_id, s.class_id
               FROM exam_participants p
               JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
              WHERE p.tenant_id = $1 AND p.exam_id = $2 AND p.id = $3",
            tenant.as_uuid(),
            exam.as_uuid(),
            participant.as_uuid(),
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(row.map(|row| ProctoredParticipant {
            user: UserId::from_uuid(row.user_id),
            session_slot: row.session_slot_id,
            room: row.room_id,
            class: row.class_id,
        }))
    }

    async fn warn(
        &self,
        tenant: TenantId,
        warning: &NewWarning,
    ) -> Result<WarnOutcome, ProctorPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let status = sqlx::query_scalar!(
            "SELECT status FROM exam_participants
              WHERE tenant_id = $1 AND exam_id = $2 AND id = $3
                FOR SHARE",
            tenant.as_uuid(),
            warning.exam.as_uuid(),
            warning.participant.as_uuid(),
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let Some(status) = status else {
            return Ok(WarnOutcome::NotFound);
        };
        let from = ParticipantStatus::parse(&status).map_err(port)?;
        if !can_be_warned(from) {
            return Ok(WarnOutcome::Invalid { from });
        }
        let id = WarningId::from_uuid(Uuid::now_v7());
        // Bukan `now()`: transaksi bisa lebih dulu menunggu kunci peserta.
        let sent_at = sqlx::query_scalar!(
            "INSERT INTO exam_warnings
                 (tenant_id, id, created_at, exam_id, participant_id, message, created_by)
             VALUES ($1, $2, clock_timestamp(), $3, $4, $5, $6)
             RETURNING created_at",
            tenant.as_uuid(),
            id.as_uuid(),
            warning.exam.as_uuid(),
            warning.participant.as_uuid(),
            warning.message,
            warning.by.as_uuid(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(WarnOutcome::Sent(SentWarning { id, sent_at }))
    }
}
