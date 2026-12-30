//! Tindakan pengawas pada peserta (PRD PRC-03..08, PRC-12; ADR-0028..0031) lewat
//! [`TenantTx`](super::TenantTx). Perpindahan statusnya milik [`super::participants`].

use std::collections::HashMap;

use application::ports::job_runs::{IdempotentRequest, Replay};
use application::ports::participants::TransitionOutcome;
use application::ports::proctoring::{
    BulkDone, BulkOutcome, BulkRequest, ExtendOutcome, Extended, ExtensionTarget, KickOutcome,
    NewExtension, NewWarning, ProctorPortError, ProctorStore, ProctoredParticipant, ReopenOutcome,
    Reopening, SentWarning, WarnOutcome,
};
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::participant::{
    BulkSkip, ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus, transition,
};
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::warning::{WarningId, can_be_warned};
use serde_json::{Value, json};
use shared::error::AppError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{PgTenantUnitOfWork, TenantTx, idempotency, identity, participants};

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

/// Hasil untuk `idempotency_keys.response`.
fn bulk_json(done: &BulkDone) -> Value {
    json!({
        "processed": done.processed.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "skipped": done
            .skipped
            .iter()
            .map(|(id, reason)| json!({ "id": id.to_string(), "reason": reason.as_str() }))
            .collect::<Vec<_>>(),
    })
}

fn stored_bulk(response: &Value) -> Result<BulkDone, ProctorPortError> {
    let broken = || port("jawaban idempoten tindakan massal rusak");
    let id = |value: &Value| {
        value
            .as_str()
            .and_then(|text| Uuid::parse_str(text).ok())
            .map(ParticipantId::from_uuid)
            .ok_or_else(broken)
    };
    let list = |key: &str| response[key].as_array().ok_or_else(broken);
    Ok(BulkDone {
        processed: list("processed")?
            .iter()
            .map(id)
            .collect::<Result<_, _>>()?,
        skipped: list("skipped")?
            .iter()
            .map(|item| {
                let reason = item["reason"].as_str().ok_or_else(broken)?;
                Ok((id(&item["id"])?, BulkSkip::parse(reason).map_err(port)?))
            })
            .collect::<Result<_, ProctorPortError>>()?,
    })
}

/// Hasil untuk `idempotency_keys.response`.
fn extended_json(extended: &Extended) -> Value {
    let texts = |ids: &[ParticipantId]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();
    json!({
        "processed": texts(&extended.processed),
        "finished": texts(&extended.finished),
    })
}

fn stored_extended(response: &Value) -> Result<Extended, ProctorPortError> {
    let broken = || port("jawaban idempoten tambah waktu rusak");
    let list = |key: &str| -> Result<Vec<_>, ProctorPortError> {
        response[key]
            .as_array()
            .ok_or_else(broken)?
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .and_then(|text| Uuid::parse_str(text).ok())
                    .map(ParticipantId::from_uuid)
                    .ok_or_else(broken)
            })
            .collect()
    };
    Ok(Extended {
        processed: list("processed")?,
        finished: list("finished")?,
    })
}

/// Sesi `exam` yang sudah dibuka dan submitnya masih diterima, termasuk tambahan waktunya.
async fn running_slots(tx: &mut TenantTx<'_>, exam: ExamId) -> Result<Vec<Uuid>, ProctorPortError> {
    let rows = sqlx::query!(
        r#"SELECT w.session_slot_id, w.starts_at, w.ends_at, e.duration_minutes, e.late_cut,
                  exam_extension_minutes(w.tenant_id, w.exam_id, w.session_slot_id, NULL)
                      AS "extension_minutes!",
                  clock_timestamp() AS "now!"
             FROM exam_session_windows w
             JOIN exams e ON e.tenant_id = w.tenant_id AND e.id = w.exam_id
            WHERE w.tenant_id = $1 AND w.exam_id = $2 AND e.deleted_at IS NULL
            ORDER BY w.session_slot_id"#,
        tx.tenant_id().as_uuid(),
        exam.as_uuid(),
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let mut slots = Vec::new();
    for row in rows {
        let time = ExamTime {
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            duration_minutes: row.duration_minutes,
            late_cut: row.late_cut,
            extension_minutes: u32::try_from(row.extension_minutes).map_err(port)?,
        };
        if time.accepts_submit(row.now) {
            slots.push(row.session_slot_id);
        }
    }
    Ok(slots)
}

/// Batas waktu `participant` sekarang dan jam database; `None` bila sesinya tidak punya jendela di
/// ujian itu.
pub(super) async fn time_of(
    tx: &mut TenantTx<'_>,
    participant: ParticipantId,
) -> Result<Option<(ExamTime, OffsetDateTime)>, ProctorPortError> {
    let row = sqlx::query!(
        r#"SELECT w.starts_at, w.ends_at, e.duration_minutes, e.late_cut,
                  exam_extension_minutes(w.tenant_id, w.exam_id, w.session_slot_id, p.id)
                      AS "extension_minutes!",
                  clock_timestamp() AS "now!"
             FROM exam_participants p
             JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
             JOIN exams e ON e.tenant_id = p.tenant_id AND e.id = p.exam_id
             JOIN exam_session_windows w
               ON w.tenant_id = p.tenant_id AND w.exam_id = p.exam_id
              AND w.session_slot_id = s.session_slot_id
            WHERE p.tenant_id = $1 AND p.id = $2 AND e.deleted_at IS NULL"#,
        tx.tenant_id().as_uuid(),
        participant.as_uuid(),
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    row.map(|row| {
        let time = ExamTime {
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            duration_minutes: row.duration_minutes,
            late_cut: row.late_cut,
            extension_minutes: u32::try_from(row.extension_minutes).map_err(port)?,
        };
        Ok((time, row.now))
    })
    .transpose()
}

/// Perpindahan `event` oleh `by` bila `participant` peserta `exam`; baris pesertanya terkunci
/// sampai transaksi selesai.
async fn move_to(
    tx: &mut TenantTx<'_>,
    exam: ExamId,
    participant: ParticipantId,
    event: ParticipantEvent,
    by: UserId,
) -> Result<TransitionOutcome, ProctorPortError> {
    let tenant = tx.tenant_id();
    let locked = participants::lock(tx.conn(), tenant, participant)
        .await
        .map_err(port)?
        .filter(|locked| locked.exam == exam.as_uuid());
    let Some(locked) = locked else {
        return Ok(TransitionOutcome::NotFound);
    };
    let from = locked.status;
    let Ok(to) = transition(from, event) else {
        return Ok(TransitionOutcome::Invalid { from });
    };
    let actor = ParticipantActor::User(by);
    participants::apply(tx.conn(), tenant, participant, from, to, event, actor)
        .await
        .map_err(port)?;
    Ok(TransitionOutcome::Changed { from, to })
}

/// Peserta `exam` yang siswanya di salah satu `slots`.
async fn extended_in(
    tx: &mut TenantTx<'_>,
    exam: ExamId,
    slots: &[Uuid],
) -> Result<Extended, ProctorPortError> {
    let rows = sqlx::query!(
        "SELECT p.id, p.status
           FROM exam_participants p
           JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
          WHERE p.tenant_id = $1 AND p.exam_id = $2 AND s.session_slot_id = ANY($3)
          ORDER BY p.id",
        tx.tenant_id().as_uuid(),
        exam.as_uuid(),
        slots,
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let mut extended = Extended::default();
    for row in rows {
        let id = ParticipantId::from_uuid(row.id);
        match ParticipantStatus::parse(&row.status).map_err(port)? {
            ParticipantStatus::Selesai => extended.finished.push(id),
            _ => extended.processed.push(id),
        }
    }
    Ok(extended)
}

impl ProctorStore for PgProctoring {
    async fn participants(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participants: &[ParticipantId],
    ) -> Result<HashMap<ParticipantId, ProctoredParticipant>, ProctorPortError> {
        let ids: Vec<Uuid> = participants.iter().map(ParticipantId::as_uuid).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            "SELECT p.id, p.student_id, s.user_id, s.session_slot_id, s.room_id, s.class_id
               FROM exam_participants p
               JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
              WHERE p.tenant_id = $1 AND p.exam_id = $2 AND p.id = ANY($3)",
            tenant.as_uuid(),
            exam.as_uuid(),
            &ids,
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let proctored = ProctoredParticipant {
                    student: StudentId::from_uuid(row.student_id),
                    user: UserId::from_uuid(row.user_id),
                    session_slot: row.session_slot_id,
                    room: row.room_id,
                    class: row.class_id,
                };
                (ParticipantId::from_uuid(row.id), proctored)
            })
            .collect())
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

    async fn extend(
        &self,
        tenant: TenantId,
        extension: &NewExtension,
        request: &IdempotentRequest,
    ) -> Result<ExtendOutcome, ProctorPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match idempotency::replay(&mut tx, request).await.map_err(port)? {
            Replay::Same(response) => {
                return Ok(ExtendOutcome::Replayed(stored_extended(&response)?));
            }
            Replay::Conflict => return Ok(ExtendOutcome::KeyConflict),
            Replay::Fresh => {}
        }

        let (slots, participants, extended) = match extension.target {
            ExtensionTarget::Participant(participant) => {
                // Terkunci sampai commit: submit yang bersamaan menunggu atau terlihat di sini.
                let status = sqlx::query_scalar!(
                    "SELECT status FROM exam_participants
                      WHERE tenant_id = $1 AND exam_id = $2 AND id = $3
                        FOR SHARE",
                    tenant.as_uuid(),
                    extension.exam.as_uuid(),
                    participant.as_uuid(),
                )
                .fetch_optional(tx.conn())
                .await
                .map_err(port)?;
                let Some(status) = status else {
                    return Ok(ExtendOutcome::NotFound);
                };
                let from = ParticipantStatus::parse(&status).map_err(port)?;
                if from == ParticipantStatus::Selesai {
                    return Ok(ExtendOutcome::Invalid { from });
                }
                let extended = Extended {
                    processed: vec![participant],
                    finished: Vec::new(),
                };
                (vec![None], vec![Some(participant.as_uuid())], extended)
            }
            ExtensionTarget::RunningSessions => {
                let slots = running_slots(&mut tx, extension.exam).await?;
                if slots.is_empty() {
                    return Ok(ExtendOutcome::NotOpen);
                }
                let extended = extended_in(&mut tx, extension.exam, &slots).await?;
                let none = vec![None; slots.len()];
                (slots.into_iter().map(Some).collect(), none, extended)
            }
        };
        let ids: Vec<Uuid> = slots.iter().map(|_| Uuid::now_v7()).collect();
        sqlx::query!(
            "INSERT INTO exam_time_extensions
                 (tenant_id, id, created_at, exam_id, session_slot_id, participant_id, minutes,
                  reason, created_by)
             SELECT $1, t.id, clock_timestamp(), $2, t.slot, t.participant, $3, $4, $5
               FROM unnest($6::uuid[], $7::uuid[], $8::uuid[]) AS t (id, slot, participant)",
            tenant.as_uuid(),
            extension.exam.as_uuid(),
            extension.minutes,
            extension.reason.as_deref(),
            request.user.as_uuid(),
            &ids,
            &slots as &[Option<Uuid>],
            &participants as &[Option<Uuid>],
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;

        if !idempotency::claim(&mut tx, request, &extended_json(&extended))
            .await
            .map_err(port)?
        {
            // Kunci yang sama baru saja dipakai kiriman lain; transaksi ini dibatalkan.
            return match idempotency::replay(&mut tx, request).await.map_err(port)? {
                Replay::Same(response) => Ok(ExtendOutcome::Replayed(stored_extended(&response)?)),
                Replay::Conflict | Replay::Fresh => Ok(ExtendOutcome::KeyConflict),
            };
        }
        tx.commit().await.map_err(port)?;
        Ok(ExtendOutcome::Extended(extended))
    }

    async fn unblock(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
        by: UserId,
    ) -> Result<TransitionOutcome, ProctorPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let event = ParticipantEvent::Unblock;
        let outcome = move_to(&mut tx, exam, participant, event, by).await?;
        tx.commit().await.map_err(port)?;
        Ok(outcome)
    }

    async fn force_submit(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
        by: UserId,
    ) -> Result<TransitionOutcome, ProctorPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let event = ParticipantEvent::ForceSubmit;
        let outcome = move_to(&mut tx, exam, participant, event, by).await?;
        tx.commit().await.map_err(port)?;
        Ok(outcome)
    }

    async fn bulk(
        &self,
        tenant: TenantId,
        bulk: &BulkRequest,
        request: &IdempotentRequest,
    ) -> Result<BulkOutcome, ProctorPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match idempotency::replay(&mut tx, request).await.map_err(port)? {
            Replay::Same(response) => return Ok(BulkOutcome::Replayed(stored_bulk(&response)?)),
            Replay::Conflict => return Ok(BulkOutcome::KeyConflict),
            Replay::Fresh => {}
        }

        // Urutan penguncian yang sama untuk semua permintaan, agar dua tindakan massal tidak saling
        // menunggu.
        let mut participants = bulk.participants.clone();
        participants.sort_unstable();
        let mut done = BulkDone {
            processed: Vec::with_capacity(participants.len()),
            skipped: bulk.skipped.clone(),
        };
        for participant in participants {
            let mut one = tx.savepoint().await.map_err(port)?;
            let event = bulk.action.event();
            let moved = move_to(&mut one, bulk.exam, participant, event, request.user).await;
            if matches!(moved, Ok(TransitionOutcome::Changed { .. })) {
                one.commit().await.map_err(port)?;
            } else {
                // Koneksi yang putus juga gagal di sini, sehingga seluruh tindakan dibatalkan.
                one.rollback().await.map_err(port)?;
            }
            match moved {
                Ok(TransitionOutcome::Changed { .. }) => done.processed.push(participant),
                Ok(TransitionOutcome::Invalid { from }) => {
                    done.skipped.push((participant, bulk.action.skip(from)));
                }
                Ok(TransitionOutcome::NotFound) => {
                    done.skipped.push((participant, BulkSkip::NotFound));
                }
                Err(error) => {
                    tracing::error!(
                        %participant,
                        event = event.as_str(),
                        error = &error as &dyn std::error::Error,
                        "satu peserta tindakan massal gagal"
                    );
                    done.skipped.push((participant, BulkSkip::Failed));
                }
            }
        }
        done.skipped.sort_unstable_by_key(|(id, _)| *id);

        if !idempotency::claim(&mut tx, request, &bulk_json(&done))
            .await
            .map_err(port)?
        {
            // Kunci yang sama baru saja dipakai kiriman lain; transaksi ini dibatalkan.
            return match idempotency::replay(&mut tx, request).await.map_err(port)? {
                Replay::Same(response) => Ok(BulkOutcome::Replayed(stored_bulk(&response)?)),
                Replay::Conflict | Replay::Fresh => Ok(BulkOutcome::KeyConflict),
            };
        }
        tx.commit().await.map_err(port)?;
        Ok(BulkOutcome::Done(done))
    }

    async fn kick<F, Fut>(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
        by: UserId,
        release: F,
    ) -> Result<KickOutcome, AppError>
    where
        F: FnOnce(UserId) -> Fut + Send,
        Fut: Future<Output = Result<(), AppError>> + Send,
    {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match move_to(&mut tx, exam, participant, ParticipantEvent::Kick, by).await? {
            TransitionOutcome::Changed { .. } => {}
            TransitionOutcome::Invalid { from } => return Ok(KickOutcome::Invalid { from }),
            TransitionOutcome::NotFound => return Ok(KickOutcome::NotFound),
        }
        // Baris peserta dikunci lebih dulu daripada akunnya, urutan yang sama dengan submit
        // (jejaknya merujuk akun siswa). Login mengunci akun yang sama, sehingga yang mengantre
        // melihat perangkat yang sudah dilepas.
        let user = sqlx::query_scalar!(
            "SELECT u.id FROM users u
               JOIN students s ON s.tenant_id = u.tenant_id AND s.user_id = u.id
               JOIN exam_participants p ON p.tenant_id = s.tenant_id AND p.student_id = s.id
              WHERE p.tenant_id = $1 AND p.id = $2
                FOR UPDATE OF u",
            tenant.as_uuid(),
            participant.as_uuid(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        let user = UserId::from_uuid(user);
        let sessions = identity::revoke_all(&mut tx, user).await.map_err(port)?;
        release(user).await?;
        tx.commit().await.map_err(port)?;
        Ok(KickOutcome::Kicked(sessions))
    }

    async fn reopen(
        &self,
        tenant: TenantId,
        reopening: &Reopening,
    ) -> Result<ReopenOutcome, ProctorPortError> {
        let participant = reopening.participant;
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let locked = participants::lock(tx.conn(), tenant, participant)
            .await
            .map_err(port)?
            .filter(|locked| locked.exam == reopening.exam.as_uuid());
        let Some(locked) = locked else {
            return Ok(ReopenOutcome::NotFound);
        };
        let (from, event) = (locked.status, ParticipantEvent::Reopen);
        let Ok(to) = transition(from, event) else {
            return Ok(ReopenOutcome::Invalid { from });
        };
        let started_at = locked
            .started_at
            .ok_or_else(|| port("peserta selesai tanpa started_at"))?;
        let Some((time, now)) = time_of(&mut tx, participant).await? else {
            return Ok(ReopenOutcome::NotOpen);
        };
        let needed_minutes = time.minutes_to_reopen(started_at, now);
        if i64::from(reopening.minutes) < needed_minutes {
            return Ok(ReopenOutcome::NoTimeLeft { needed_minutes });
        }
        if reopening.minutes > 0 {
            sqlx::query!(
                "INSERT INTO exam_time_extensions
                     (tenant_id, id, created_at, exam_id, participant_id, minutes, created_by)
                 VALUES ($1, $2, clock_timestamp(), $3, $4, $5, $6)",
                tenant.as_uuid(),
                Uuid::now_v7(),
                reopening.exam.as_uuid(),
                participant.as_uuid(),
                reopening.minutes,
                reopening.by.as_uuid(),
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
        }
        let actor = ParticipantActor::User(reopening.by);
        participants::apply(tx.conn(), tenant, participant, from, to, event, actor)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(ReopenOutcome::Reopened)
    }
}
