//! Perpindahan status peserta (PRD EXM-11; BE §13.5; Q-130 opsi a). Dipakai use case mulai,
//! kumpul, blokir, dan Live Monitoring di tugas pemakainya (F1-11.1, F1-12.2, F1-14.1).

use domain::participant::{ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus};
use domain::tenant::TenantId;
use serde_json::json;
use shared::error::{AppError, ConflictCode};

use crate::ports::participants::{ParticipantStore, TransitionOutcome};

/// Menerapkan `event` lewat `store` dan mengembalikan status baru. Perpindahan di luar diagram
/// EXM-11 → 409 `invalid_transition`; peserta tidak ada → 404 `participant`.
pub async fn transition<S: ParticipantStore>(
    store: &S,
    tenant: TenantId,
    participant: ParticipantId,
    event: ParticipantEvent,
    actor: ParticipantActor,
) -> Result<ParticipantStatus, AppError> {
    match store
        .transition(tenant, participant, event, actor)
        .await
        .map_err(AppError::internal)?
    {
        TransitionOutcome::Changed { to, .. } => Ok(to),
        TransitionOutcome::Invalid { .. } => Err(AppError::Conflict {
            code: ConflictCode::InvalidTransition,
            details: json!({}),
        }),
        TransitionOutcome::NotFound => Err(AppError::not_found("participant")),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::exam::ExamId;
    use domain::participant::{ParticipantId, transition as next};
    use domain::student::StudentId;
    use shared::error::ErrorCode;
    use uuid::Uuid;

    use super::*;
    use crate::ports::participants::ParticipantPortError;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ID: ParticipantId = ParticipantId::from_uuid(Uuid::from_u128(2));

    /// Satu peserta dengan status `status`, memakai fungsi domain seperti adapter asli.
    struct Store {
        status: Mutex<Option<ParticipantStatus>>,
    }

    impl ParticipantStore for Store {
        async fn ensure(
            &self,
            _: TenantId,
            _: ExamId,
            _: StudentId,
        ) -> Result<Option<ParticipantId>, ParticipantPortError> {
            Ok(Some(ID))
        }

        async fn transition(
            &self,
            _: TenantId,
            participant: ParticipantId,
            event: ParticipantEvent,
            _: ParticipantActor,
        ) -> Result<TransitionOutcome, ParticipantPortError> {
            let mut status = self
                .status
                .lock()
                .map_err(|_| ParticipantPortError::new("kunci"))?;
            let Some(from) = *status else {
                return Ok(TransitionOutcome::NotFound);
            };
            if participant != ID {
                return Ok(TransitionOutcome::NotFound);
            }
            Ok(match next(from, event) {
                Ok(to) => {
                    *status = Some(to);
                    TransitionOutcome::Changed { from, to }
                }
                Err(_) => TransitionOutcome::Invalid { from },
            })
        }

        async fn start(
            &self,
            _: TenantId,
            _: ParticipantId,
            _: domain::identity::UserId,
        ) -> Result<crate::ports::participants::StartOutcome, ParticipantPortError> {
            unreachable!("tidak dipakai tes perpindahan")
        }

        async fn submit(
            &self,
            _: TenantId,
            _: ParticipantId,
            _: domain::exam_time::ExamTime,
            _: time::OffsetDateTime,
            _: &crate::ports::job_runs::IdempotentRequest,
        ) -> Result<crate::ports::participants::SubmitOutcome, ParticipantPortError> {
            unreachable!("tidak dipakai tes perpindahan")
        }

        async fn record_violation(
            &self,
            _: TenantId,
            _: ParticipantId,
            _: crate::ports::participants::Report<domain::anticheat::ViolationKind>,
        ) -> Result<crate::ports::participants::ViolationOutcome, ParticipantPortError> {
            unreachable!("tidak dipakai tes perpindahan")
        }

        async fn record_indicator(
            &self,
            _: TenantId,
            _: ParticipantId,
            _: crate::ports::participants::Report<domain::anticheat::IndicatorKind>,
        ) -> Result<crate::ports::participants::IndicatorOutcome, ParticipantPortError> {
            unreachable!("tidak dipakai tes perpindahan")
        }
    }

    fn store(status: Option<ParticipantStatus>) -> Store {
        Store {
            status: Mutex::new(status),
        }
    }

    #[tokio::test]
    async fn perpindahan_sah_mengembalikan_status_baru() {
        let store = store(Some(ParticipantStatus::Terjadwal));
        let status = transition(
            &store,
            TENANT,
            ID,
            ParticipantEvent::Start,
            ParticipantActor::System,
        )
        .await
        .expect("berpindah");
        assert_eq!(status, ParticipantStatus::Berlangsung);
    }

    #[tokio::test]
    async fn perpindahan_di_luar_diagram_menjadi_invalid_transition() {
        let store = store(Some(ParticipantStatus::Selesai));
        let err = transition(
            &store,
            TENANT,
            ID,
            ParticipantEvent::Kick,
            ParticipantActor::System,
        )
        .await
        .expect_err("ditolak");
        assert!(
            matches!(
                err,
                AppError::Conflict {
                    code: ConflictCode::InvalidTransition,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(err.code(), ErrorCode::InvalidTransition);
    }

    #[tokio::test]
    async fn peserta_tidak_ada_menjadi_not_found() {
        let err = transition(
            &store(None),
            TENANT,
            ID,
            ParticipantEvent::Start,
            ParticipantActor::System,
        )
        .await
        .expect_err("tidak ada");
        assert!(
            matches!(
                err,
                AppError::NotFound {
                    entity: "participant"
                }
            ),
            "{err:?}"
        );
    }
}
