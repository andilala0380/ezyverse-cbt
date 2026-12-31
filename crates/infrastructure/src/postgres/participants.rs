//! `exam_participants` dan `participant_status_history` (PRD EXM-11; BE §13.5; Q-130 opsi a) lewat
//! [`TenantTx`].
//!
//! - **Baris peserta** dibuat malas berstatus `terjadwal` (`INSERT … ON CONFLICT DO NOTHING`), lalu
//!   dibaca ulang dengan snapshot baru sehingga pembuatan bersamaan menghasilkan baris yang sama.
//! - **Perpindahan status** mengunci baris peserta `FOR UPDATE` (kunci yang sama dengan submit,
//!   BE §13.3), memeriksa diagram lewat `domain::participant::transition`, memperbarui kolom waktu,
//!   lalu menulis jejak dengan pelakunya dalam transaksi yang sama. Perpindahan yang ditolak tidak
//!   mengubah apa pun.
//! - **Mulai** (Q-131) memakai kunci dan perpindahan yang sama, lalu membuat
//!   `participant_question_orders` sekali per peserta dari `exam_questions` saat itu. Acak dari
//!   CSPRNG (`rand::random_range` memakai `ThreadRng`, ChaCha yang di-seed sistem operasi).
//!   Sebelum `started_at` diisi, baris paket ujian dikunci `FOR SHARE` (QB-12, Q-135): mutasi soal
//!   dan wacana mengunci baris yang sama `FOR UPDATE` lalu memeriksa kunci paket, sehingga tidak
//!   ada soal yang berubah setelah peserta pertama mulai.
//! - **Nilai** (RES-01, 02; Q-146) dihitung `scoring::score` pada setiap perpindahan ke `selesai`,
//!   sebelum status ditulis dan di transaksi yang sama. Simpan jawaban memegang baris peserta
//!   `FOR SHARE`, sehingga jawaban yang dibaca sudah final. Gagal menilai → tidak ada yang berubah.
//! - **Submit** (Q-146) memeriksa kunci idempoten sesudah baris peserta terkunci dan sebelum
//!   status, lalu mencatat kunci itu bersama hasilnya.
//! - **Pelanggaran dan indikasi fokus** (Q-134) memakai kunci yang sama: `client_event_id` yang
//!   sudah ada tidak dicatat ulang (tabel berpartisi tidak bisa UNIQUE tanpa `created_at`), lalu
//!   peserta harus `berlangsung`. `created_at` diisi `clock_timestamp()` sesudah kunci didapat,
//!   sehingga laporan yang menunggu di belakang Buka blokir tercatat sesudah `strike_reset_at`.
//!   Strike mencapai batas tenant → `block` oleh sistem dalam transaksi yang sama, begitu juga
//!   notifikasi stafnya (ADR-0032).
//! - **Buka blokir dan Buka Kembali** (Q-167, ADR-0030) menghitung strike ulang dari 0 dan menandai
//!   pelanggarannya: penyebab blokir `unblocked_at/by`, atau semua yang tersisa `resolved_at/by`.
//! - **Paksa Kumpul dan kumpul otomatis** (ADR-0031) dicatat juga di `exam_force_submits`.

use application::ports::job_runs::{IdempotentRequest, Replay};
use application::ports::notifications::NewNotification;
use application::ports::participants::{
    IndicatorOutcome, ParticipantPortError, ParticipantStore, Report, StartOutcome, Submission,
    SubmitOutcome, TransitionOutcome, ViolationOutcome,
};
use domain::anticheat::{
    DEFAULT_STRIKE_LIMIT, FOCUS_INDICATOR_LIMIT, IndicatorKind, ViolationKind, reaches_limit,
};
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::notification::Notice;
use domain::participant::{
    Begin, OrderSource, ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus,
    TIME_OVER, begin, build_order, transition,
};
use domain::question_bank::{QuestionId, QuestionPartId, QuestionType};
use domain::student::StudentId;
use domain::tenant::TenantId;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use super::{PgTenantUnitOfWork, idempotency, notifications, scoring};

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
        let Some(locked) = lock(tx.conn(), tenant, participant).await? else {
            return Ok(TransitionOutcome::NotFound);
        };
        let from = locked.status;
        let Ok(to) = transition(from, event) else {
            return Ok(TransitionOutcome::Invalid { from });
        };
        apply(tx.conn(), tenant, participant, from, to, event, actor).await?;
        tx.commit().await.map_err(port)?;
        Ok(TransitionOutcome::Changed { from, to })
    }

    async fn start(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        actor: UserId,
    ) -> Result<StartOutcome, ParticipantPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(locked) = lock(tx.conn(), tenant, participant).await? else {
            return Ok(StartOutcome::NotFound);
        };
        let from = locked.status;
        let outcome = match begin(from) {
            Err(_) => return Ok(StartOutcome::Invalid { from }),
            Ok(Begin::Resume) => StartOutcome::Resumed {
                started_at: locked
                    .started_at
                    .ok_or_else(|| port("peserta berlangsung tanpa started_at"))?,
            },
            Ok(Begin::Start) => {
                sqlx::query!(
                    "SELECT q.id FROM question_packages q
                       JOIN exams e ON e.tenant_id = q.tenant_id AND e.package_id = q.id
                      WHERE e.tenant_id = $1 AND e.id = $2
                        FOR SHARE OF q",
                    tenant.as_uuid(),
                    locked.exam
                )
                .fetch_optional(tx.conn())
                .await
                .map_err(port)?;
                let event = ParticipantEvent::Start;
                let to = ParticipantStatus::Berlangsung;
                let started_at = apply(
                    tx.conn(),
                    tenant,
                    participant,
                    from,
                    to,
                    event,
                    ParticipantActor::User(actor),
                )
                .await?
                .started_at
                .ok_or_else(|| port("start tanpa started_at"))?;
                StartOutcome::Started { started_at }
            }
        };
        create_orders(tx.conn(), tenant, participant, locked.exam).await?;
        tx.commit().await.map_err(port)?;
        Ok(outcome)
    }

    async fn submit(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        time: ExamTime,
        now: OffsetDateTime,
        request: &IdempotentRequest,
    ) -> Result<SubmitOutcome, ParticipantPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(locked) = lock(tx.conn(), tenant, participant).await? else {
            return Ok(SubmitOutcome::NotFound);
        };
        match idempotency::replay(&mut tx, request).await.map_err(port)? {
            Replay::Same(response) => {
                return Ok(SubmitOutcome::Replayed(stored_submission(&response)?));
            }
            Replay::Conflict => return Ok(SubmitOutcome::KeyConflict),
            Replay::Fresh => {}
        }
        let (from, event) = (locked.status, ParticipantEvent::Submit);
        let Ok(to) = transition(from, event) else {
            return Ok(SubmitOutcome::Invalid { from });
        };
        if !time.accepts_submit(now) {
            return Ok(SubmitOutcome::TimeOver);
        }
        let actor = ParticipantActor::User(request.user);
        let applied = apply(tx.conn(), tenant, participant, from, to, event, actor).await?;
        let (Some(finished_at), Some(final_score)) = (applied.finished_at, applied.final_score)
        else {
            return Err(port("submit tanpa finished_at atau final_score"));
        };
        let submission = Submission {
            finished_at,
            final_score,
        };
        let response = submission_json(submission)?;
        if !idempotency::claim(&mut tx, request, &response)
            .await
            .map_err(port)?
        {
            // Kunci yang sama baru saja dipakai peserta lain; transaksi ini dibatalkan.
            return Ok(SubmitOutcome::KeyConflict);
        }
        tx.commit().await.map_err(port)?;
        Ok(SubmitOutcome::Submitted(submission))
    }

    async fn record_violation(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        report: Report<ViolationKind>,
    ) -> Result<ViolationOutcome, ParticipantPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(locked) = lock(tx.conn(), tenant, participant).await? else {
            return Ok(ViolationOutcome::NotFound);
        };
        let duplicate = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM exam_violations
                    WHERE tenant_id = $1 AND participant_id = $2 AND client_event_id = $3
               ) AS "exists!""#,
            tenant.as_uuid(),
            participant.as_uuid(),
            report.client_event_id,
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        if !duplicate && locked.status != ParticipantStatus::Berlangsung {
            return Ok(ViolationOutcome::Invalid {
                from: locked.status,
            });
        }
        if !duplicate {
            sqlx::query!(
                "INSERT INTO exam_violations
                     (tenant_id, id, created_at, exam_id, participant_id, client_event_id, type,
                      occurred_at)
                 VALUES ($1, $2, clock_timestamp(), $3, $4, $5, $6, $7)",
                tenant.as_uuid(),
                Uuid::now_v7(),
                locked.exam,
                participant.as_uuid(),
                report.client_event_id,
                report.kind.as_str(),
                report.occurred_at,
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
        }
        let strikes = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!"
                 FROM exam_violations
                WHERE tenant_id = $1 AND participant_id = $2
                  AND ($3::timestamptz IS NULL OR created_at >= $3)"#,
            tenant.as_uuid(),
            participant.as_uuid(),
            locked.strike_reset_at,
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        let strike_limit = sqlx::query_scalar!(
            "SELECT strike_limit FROM tenant_settings WHERE tenant_id = $1",
            tenant.as_uuid(),
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?
        .map_or(DEFAULT_STRIKE_LIMIT, i64::from);
        let mut status = locked.status;
        if !duplicate && reaches_limit(strikes, strike_limit) {
            let event = ParticipantEvent::Block;
            let to = transition(status, event).map_err(port)?;
            apply(
                tx.conn(),
                tenant,
                participant,
                status,
                to,
                event,
                ParticipantActor::System,
            )
            .await?;
            status = to;
        }
        if !duplicate {
            let notification = NewNotification {
                exam: Some(ExamId::from_uuid(locked.exam)),
                student: Some(StudentId::from_uuid(locked.student)),
                participant: Some(participant),
                notice: Notice::Violation {
                    kind: report.kind,
                    strikes,
                    strike_limit,
                    blocked: status == ParticipantStatus::Diblokir,
                },
            };
            notifications::insert(tx.conn(), tenant, &notification)
                .await
                .map_err(port)?;
        }
        tx.commit().await.map_err(port)?;
        Ok(ViolationOutcome::Done {
            recorded: !duplicate,
            strikes,
            strike_limit,
            status,
        })
    }

    async fn record_indicator(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        report: Report<IndicatorKind>,
    ) -> Result<IndicatorOutcome, ParticipantPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let Some(locked) = lock(tx.conn(), tenant, participant).await? else {
            return Ok(IndicatorOutcome::NotFound);
        };
        let row = sqlx::query!(
            r#"SELECT count(*) AS "count!",
                      coalesce(bool_or(client_event_id = $3), false) AS "duplicate!"
                 FROM exam_focus_indicators
                WHERE tenant_id = $1 AND participant_id = $2"#,
            tenant.as_uuid(),
            participant.as_uuid(),
            report.client_event_id,
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        if !row.duplicate && locked.status != ParticipantStatus::Berlangsung {
            return Ok(IndicatorOutcome::Invalid {
                from: locked.status,
            });
        }
        if row.duplicate || row.count >= FOCUS_INDICATOR_LIMIT {
            return Ok(IndicatorOutcome::Done {
                recorded: false,
                count: row.count,
            });
        }
        sqlx::query!(
            "INSERT INTO exam_focus_indicators
                 (tenant_id, id, created_at, exam_id, participant_id, client_event_id, type,
                  occurred_at)
             VALUES ($1, $2, clock_timestamp(), $3, $4, $5, $6, $7)",
            tenant.as_uuid(),
            Uuid::now_v7(),
            locked.exam,
            participant.as_uuid(),
            report.client_event_id,
            report.kind.as_str(),
            report.occurred_at,
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(IndicatorOutcome::Done {
            recorded: true,
            count: row.count + 1,
        })
    }
}

/// Baris peserta yang dikunci `FOR UPDATE`.
pub(super) struct Locked {
    pub(super) status: ParticipantStatus,
    pub(super) started_at: Option<OffsetDateTime>,
    strike_reset_at: Option<OffsetDateTime>,
    pub(super) exam: Uuid,
    student: Uuid,
}

pub(super) async fn lock(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
) -> Result<Option<Locked>, ParticipantPortError> {
    let Some(row) = sqlx::query!(
        "SELECT status, started_at, strike_reset_at, exam_id, student_id
           FROM exam_participants
          WHERE tenant_id = $1 AND id = $2
            FOR UPDATE",
        tenant.as_uuid(),
        participant.as_uuid(),
    )
    .fetch_optional(conn)
    .await
    .map_err(port)?
    else {
        return Ok(None);
    };
    Ok(Some(Locked {
        status: ParticipantStatus::parse(&row.status).map_err(port)?,
        started_at: row.started_at,
        strike_reset_at: row.strike_reset_at,
        exam: row.exam_id,
        student: row.student_id,
    }))
}

/// Hasil submit untuk `idempotency_keys.response`. Nilai disimpan sebagai teks agar terbaca kembali
/// persis sama.
fn submission_json(submission: Submission) -> Result<Value, ParticipantPortError> {
    Ok(json!({
        "finished_at": submission.finished_at.format(&Rfc3339).map_err(port)?,
        "final_score": submission.final_score.to_string(),
    }))
}

fn stored_submission(response: &Value) -> Result<Submission, ParticipantPortError> {
    let text = |key: &str| {
        response[key]
            .as_str()
            .ok_or_else(|| port(format!("jawaban idempoten submit tanpa {key}")))
    };
    Ok(Submission {
        finished_at: OffsetDateTime::parse(text("finished_at")?, &Rfc3339).map_err(port)?,
        final_score: text("final_score")?.parse().map_err(port)?,
    })
}

/// Kolom peserta sesudah perpindahan.
pub(super) struct Applied {
    started_at: Option<OffsetDateTime>,
    finished_at: Option<OffsetDateTime>,
    final_score: Option<f64>,
}

/// Menulis perpindahan `from` → `to` beserta kolom waktu, nilai bila `selesai`, penanda
/// pelanggaran, catatan paksa kumpul, dan jejaknya.
pub(super) async fn apply(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
    from: ParticipantStatus,
    to: ParticipantStatus,
    event: ParticipantEvent,
    actor: ParticipantActor,
) -> Result<Applied, ParticipantPortError> {
    let final_score = match to {
        ParticipantStatus::Selesai => Some(
            scoring::score(&mut *conn, tenant, participant)
                .await
                .map_err(port)?,
        ),
        _ => None,
    };
    let applied = sqlx::query_as!(
        Applied,
        "UPDATE exam_participants
            SET status = $3,
                started_at = CASE WHEN $4 = 'start' THEN COALESCE(started_at, now())
                                  ELSE started_at END,
                finished_at = CASE WHEN $3 = 'selesai' THEN now() END,
                strike_reset_at = CASE WHEN $4 IN ('unblock', 'reopen') THEN clock_timestamp()
                                       ELSE strike_reset_at END,
                final_score = $5,
                updated_at = now()
          WHERE tenant_id = $1 AND id = $2
         RETURNING started_at, finished_at, final_score",
        tenant.as_uuid(),
        participant.as_uuid(),
        to.as_str(),
        event.as_str(),
        final_score,
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(port)?;
    let (actor_type, actor_id) = match actor {
        ParticipantActor::User(user) => ("user", Some(user.as_uuid())),
        ParticipantActor::System => ("system", None),
    };
    if let Some(by) = actor_id {
        mark_violations(&mut *conn, tenant, participant, event, by).await?;
    }
    if let ParticipantEvent::ForceSubmit | ParticipantEvent::AutoSubmit = event {
        sqlx::query!(
            "INSERT INTO exam_force_submits
                 (tenant_id, id, created_at, exam_id, participant_id, actor_type, actor_id,
                  previous_status, reason)
             SELECT tenant_id, $3, clock_timestamp(), exam_id, id,
                    CASE WHEN $4::uuid IS NULL THEN 'system' ELSE 'staff' END, $4, $5, $6
               FROM exam_participants WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            participant.as_uuid(),
            Uuid::now_v7(),
            actor_id,
            from.as_str(),
            (event == ParticipantEvent::AutoSubmit).then_some(TIME_OVER),
        )
        .execute(&mut *conn)
        .await
        .map_err(port)?;
    }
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
    .execute(conn)
    .await
    .map_err(port)?;
    Ok(applied)
}

/// Menandai pelanggaran yang diampuni `by` lewat `event` (AC-03, ADR-0030).
async fn mark_violations(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
    event: ParticipantEvent,
    by: Uuid,
) -> Result<(), ParticipantPortError> {
    let marked = match event {
        // Penyebab blokir = pelanggaran terakhir: peserta yang diblokir tidak bisa mencatat lagi.
        ParticipantEvent::Unblock => sqlx::query!(
            "UPDATE exam_violations
                SET unblocked_at = clock_timestamp(), unblocked_by = $3
              WHERE tenant_id = $1
                AND (created_at, id) = (
                    SELECT v.created_at, v.id FROM exam_violations v
                     WHERE v.tenant_id = $1 AND v.participant_id = $2
                       AND v.unblocked_at IS NULL AND v.resolved_at IS NULL
                     ORDER BY v.created_at DESC, v.id DESC
                     LIMIT 1)",
            tenant.as_uuid(),
            participant.as_uuid(),
            by,
        ),
        ParticipantEvent::Reopen => sqlx::query!(
            "UPDATE exam_violations
                SET resolved_at = clock_timestamp(), resolved_by = $3
              WHERE tenant_id = $1 AND participant_id = $2 AND resolved_at IS NULL",
            tenant.as_uuid(),
            participant.as_uuid(),
            by,
        ),
        _ => return Ok(()),
    };
    marked.execute(conn).await.map_err(port)?;
    Ok(())
}

/// Urutan soal dan opsi peserta, bila belum ada (Q-131). Dipanggil dengan baris peserta terkunci,
/// sehingga mulai bersamaan tidak membuatnya dua kali.
async fn create_orders(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
    exam: Uuid,
) -> Result<(), ParticipantPortError> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM participant_question_orders
                WHERE tenant_id = $1 AND participant_id = $2
           ) AS "exists!""#,
        tenant.as_uuid(),
        participant.as_uuid(),
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(port)?;
    if exists {
        return Ok(());
    }
    let flags = sqlx::query!(
        "SELECT shuffle_questions, shuffle_options FROM exams WHERE tenant_id = $1 AND id = $2",
        tenant.as_uuid(),
        exam,
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(port)?;
    let rows = sqlx::query!(
        r#"SELECT q.id, q.type AS kind,
                  ARRAY(SELECT o.id FROM question_options o
                         WHERE o.tenant_id = q.tenant_id AND o.question_id = q.id
                         ORDER BY o.sort_order) AS "option_ids!",
                  ARRAY(SELECT p.id FROM question_pairs p
                         WHERE p.tenant_id = q.tenant_id AND p.question_id = q.id
                         ORDER BY p.sort_order) AS "pair_ids!"
             FROM exam_questions eq
             JOIN questions q ON q.tenant_id = eq.tenant_id AND q.id = eq.question_id
            WHERE eq.tenant_id = $1 AND eq.exam_id = $2 AND q.deleted_at IS NULL
            ORDER BY eq.sort_order, q.id"#,
        tenant.as_uuid(),
        exam,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(port)?;
    let mut sources = Vec::with_capacity(rows.len());
    for row in rows {
        sources.push(OrderSource {
            question_id: QuestionId::from_uuid(row.id),
            kind: QuestionType::parse(&row.kind).map_err(port)?,
            option_ids: row
                .option_ids
                .into_iter()
                .map(QuestionPartId::from_uuid)
                .collect(),
            pair_ids: row
                .pair_ids
                .into_iter()
                .map(QuestionPartId::from_uuid)
                .collect(),
        });
    }
    let orders = build_order(
        sources,
        flags.shuffle_questions,
        flags.shuffle_options,
        &mut |n| rand::random_range(0..n),
    );
    // Satu pernyataan untuk semua soal; larik per soal dikirim sebagai literal larik teks.
    let mut question_ids = Vec::with_capacity(orders.len());
    let mut positions = Vec::with_capacity(orders.len());
    let mut option_ids = Vec::with_capacity(orders.len());
    let mut pair_ids = Vec::with_capacity(orders.len());
    for order in orders {
        question_ids.push(order.question_id.as_uuid());
        positions.push(i32::try_from(order.position).map_err(port)?);
        option_ids.push(array_literal(&order.option_ids));
        pair_ids.push(array_literal(&order.pair_ids));
    }
    sqlx::query!(
        "INSERT INTO participant_question_orders
             (tenant_id, participant_id, question_id, position, option_ids, pair_ids)
         SELECT $1, $2, x.question_id, x.position, x.option_ids::uuid[], x.pair_ids::uuid[]
           FROM UNNEST($3::uuid[], $4::int4[], $5::text[], $6::text[])
             AS x (question_id, position, option_ids, pair_ids)",
        tenant.as_uuid(),
        participant.as_uuid(),
        &question_ids,
        &positions,
        &option_ids,
        &pair_ids,
    )
    .execute(conn)
    .await
    .map_err(port)?;
    Ok(())
}

/// Literal larik PostgreSQL `{a,b}` dari UUID (tanpa karakter yang perlu di-escape).
fn array_literal(ids: &[QuestionPartId]) -> String {
    let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
    format!("{{{}}}", ids.join(","))
}
