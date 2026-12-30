//! Jawaban siswa di `answers` (PRD STU-05, EXM-10; BE §13.3; Q-145 opsi a).
//!
//! - **Kunci:** baris peserta dikunci `FOR SHARE`, sehingga jawaban beberapa soal dapat disimpan
//!   bersamaan, sedangkan submit, blokir, dan perpindahan lain (`FOR UPDATE`) saling menunggu
//!   dengannya. Status dan batas waktu diperiksa sesudah kunci didapat.
//! - **Status:** hanya `berlangsung`, atau baru dikeluarkan dari `berlangsung`: perangkatnya mengirim
//!   jawaban yang tertunda dulu (STU-06; ADR-0031).
//! - **Versi:** upsert hanya menggantikan versi yang lebih lama. Soal yang sama lebih dari sekali
//!   dalam satu kiriman diwakili versi tertingginya. Baris ditulis urut soal agar dua kiriman yang
//!   bersamaan tidak saling mengunci (deadlock).
//! - **Partisi:** `created_at` = `exam_participants.started_at` (BE §10.4), sehingga setiap kueri
//!   hanya membaca satu partisi.

use std::collections::{BTreeMap, HashMap};

use application::identity::LAST_ANSWERS_WINDOW;
use application::ports::student_exams::{
    AnswerDraft, AnswerResult, SaveOutcome, SavedAnswer, StudentExamPortError,
};
use domain::answer::{AnswerParts, AnswerValue, DEFAULT_ANSWER_GRACE_MINUTES};
use domain::exam_time::ExamTime;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::question_bank::{QuestionId, QuestionPartId, QuestionType};
use domain::tenant::TenantId;
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::student_exams::port;

/// Peserta `terjadwal` yang dikeluarkan dari `berlangsung` kurang dari [`LAST_ANSWERS_WINDOW`] lalu.
async fn just_kicked(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
) -> Result<bool, StudentExamPortError> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM participant_status_history
                WHERE tenant_id = $1 AND participant_id = $2
                  AND event = 'kick' AND from_status = 'berlangsung'
                  AND created_at > clock_timestamp() - make_interval(secs => $3)
           ) AS "kicked!""#,
        tenant.as_uuid(),
        participant.as_uuid(),
        LAST_ANSWERS_WINDOW.as_secs_f64(),
    )
    .fetch_one(conn)
    .await
    .map_err(port)
}

pub(super) async fn save(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
    time: ExamTime,
    now: OffsetDateTime,
    answers: Vec<AnswerDraft>,
) -> Result<SaveOutcome, StudentExamPortError> {
    let Some(row) = sqlx::query!(
        "SELECT status, started_at FROM exam_participants
          WHERE tenant_id = $1 AND id = $2
            FOR SHARE",
        tenant.as_uuid(),
        participant.as_uuid(),
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(port)?
    else {
        return Ok(SaveOutcome::NotFound);
    };
    let status = ParticipantStatus::parse(&row.status).map_err(port)?;
    let Some(started_at) = row.started_at else {
        return Ok(SaveOutcome::Invalid { from: status });
    };
    let writable = match status {
        ParticipantStatus::Berlangsung => true,
        ParticipantStatus::Terjadwal => just_kicked(conn, tenant, participant).await?,
        ParticipantStatus::Diblokir | ParticipantStatus::Selesai => false,
    };
    if !writable {
        return Ok(SaveOutcome::Invalid { from: status });
    }
    let grace = sqlx::query_scalar!(
        "SELECT answer_grace_minutes FROM tenant_settings WHERE tenant_id = $1",
        tenant.as_uuid(),
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(port)?
    .map_or(DEFAULT_ANSWER_GRACE_MINUTES, i64::from);
    if !time.accepts_answer(started_at, Duration::minutes(grace), now) {
        return Ok(SaveOutcome::TimeOver);
    }

    let parts = answer_parts(conn, tenant, participant, &answers).await?;
    let mut results: Vec<AnswerResult> = answers
        .iter()
        .map(|answer| match parts.get(&answer.question) {
            None => AnswerResult::UnknownQuestion,
            Some(parts) if !parts.accepts(&answer.value) => AnswerResult::InvalidValue,
            // Diisi di bawah dari versi yang tersimpan.
            Some(_) => AnswerResult::Saved {
                applied: false,
                version: 0,
            },
        })
        .collect();

    // Versi tertinggi per soal, urut soal; bila sama, yang pertama dikirim.
    let mut newest: BTreeMap<Uuid, usize> = BTreeMap::new();
    for (index, answer) in answers.iter().enumerate() {
        if matches!(results[index], AnswerResult::Saved { .. }) {
            let chosen = newest.entry(answer.question.as_uuid()).or_insert(index);
            if answers[*chosen].version < answer.version {
                *chosen = index;
            }
        }
    }
    let applied = upsert(conn, tenant, participant, started_at, &answers, &newest).await?;
    let stale: Vec<Uuid> = newest
        .keys()
        .filter(|question| !applied.contains_key(question))
        .copied()
        .collect();
    let mut stored = applied.clone();
    if !stale.is_empty() {
        for row in sqlx::query!(
            "SELECT question_id, version FROM answers
              WHERE tenant_id = $1 AND participant_id = $2 AND created_at = $3
                AND question_id = ANY($4)",
            tenant.as_uuid(),
            participant.as_uuid(),
            started_at,
            &stale,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(port)?
        {
            stored.insert(row.question_id, row.version);
        }
    }
    for (index, (answer, result)) in answers.iter().zip(&mut results).enumerate() {
        if let AnswerResult::Saved {
            applied: done,
            version,
        } = result
        {
            let question = answer.question.as_uuid();
            *done = applied.contains_key(&question) && newest.get(&question) == Some(&index);
            *version = *stored
                .get(&question)
                .ok_or_else(|| port("versi jawaban tersimpan tidak terbaca"))?;
        }
    }
    Ok(SaveOutcome::Done(results))
}

/// Bagian soal paper peserta untuk soal yang dijawab; soal di luar paper atau sudah dihapus tidak
/// ada di hasil. Kolom kunci jawaban tidak dibaca.
async fn answer_parts(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
    answers: &[AnswerDraft],
) -> Result<HashMap<QuestionId, AnswerParts>, StudentExamPortError> {
    let ids: Vec<Uuid> = answers.iter().map(|a| a.question.as_uuid()).collect();
    sqlx::query!(
        r#"SELECT o.question_id, o.option_ids, o.pair_ids, q.type AS kind,
                  ARRAY(SELECT s.id FROM question_statements s
                         WHERE s.tenant_id = o.tenant_id AND s.question_id = o.question_id)
                      AS "statement_ids!"
             FROM participant_question_orders o
             JOIN questions q ON q.tenant_id = o.tenant_id AND q.id = o.question_id
            WHERE o.tenant_id = $1 AND o.participant_id = $2 AND o.question_id = ANY($3)
              AND q.deleted_at IS NULL"#,
        tenant.as_uuid(),
        participant.as_uuid(),
        &ids,
    )
    .fetch_all(conn)
    .await
    .map_err(port)?
    .into_iter()
    .map(|row| {
        let part_ids = |ids: Vec<Uuid>| ids.into_iter().map(QuestionPartId::from_uuid).collect();
        Ok((
            QuestionId::from_uuid(row.question_id),
            AnswerParts {
                kind: QuestionType::parse(&row.kind).map_err(port)?,
                options: part_ids(row.option_ids),
                statements: part_ids(row.statement_ids),
                pairs: part_ids(row.pair_ids),
            },
        ))
    })
    .collect()
}

/// Menulis jawaban terpilih `newest` (soal → indeks); mengembalikan versi soal yang berubah.
async fn upsert(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
    started_at: OffsetDateTime,
    answers: &[AnswerDraft],
    newest: &BTreeMap<Uuid, usize>,
) -> Result<HashMap<Uuid, i64>, StudentExamPortError> {
    if newest.is_empty() {
        return Ok(HashMap::new());
    }
    let chosen = || newest.values().map(|index| &answers[*index]);
    let questions: Vec<Uuid> = newest.keys().copied().collect();
    let values: Vec<serde_json::Value> = chosen().map(|a| a.value.0.clone()).collect();
    let doubtful: Vec<bool> = chosen().map(|a| a.doubtful).collect();
    let versions: Vec<i64> = chosen().map(|a| a.version).collect();
    Ok(sqlx::query!(
        "INSERT INTO answers (tenant_id, participant_id, question_id, created_at, value, doubtful,
                              version)
         SELECT $1, $2, a.question_id, $3, a.value, a.doubtful, a.version
           FROM unnest($4::uuid[], $5::jsonb[], $6::boolean[], $7::bigint[])
                AS a (question_id, value, doubtful, version)
          ORDER BY a.question_id
         ON CONFLICT (tenant_id, participant_id, question_id, created_at)
         DO UPDATE SET value = EXCLUDED.value, doubtful = EXCLUDED.doubtful,
                       version = EXCLUDED.version, updated_at = now()
          WHERE answers.version < EXCLUDED.version
         RETURNING question_id, version",
        tenant.as_uuid(),
        participant.as_uuid(),
        started_at,
        &questions,
        &values,
        &doubtful,
        &versions,
    )
    .fetch_all(conn)
    .await
    .map_err(port)?
    .into_iter()
    .map(|row| (row.question_id, row.version))
    .collect())
}

pub(super) async fn list(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
) -> Result<Vec<SavedAnswer>, StudentExamPortError> {
    Ok(sqlx::query!(
        "SELECT a.question_id, a.version, a.value, a.doubtful
           FROM exam_participants p
           JOIN answers a
             ON a.tenant_id = p.tenant_id AND a.participant_id = p.id
            AND a.created_at = p.started_at
           JOIN participant_question_orders o
             ON o.tenant_id = a.tenant_id AND o.participant_id = a.participant_id
            AND o.question_id = a.question_id
          WHERE p.tenant_id = $1 AND p.id = $2
          ORDER BY o.position",
        tenant.as_uuid(),
        participant.as_uuid(),
    )
    .fetch_all(conn)
    .await
    .map_err(port)?
    .into_iter()
    .map(|row| SavedAnswer {
        question: QuestionId::from_uuid(row.question_id),
        version: row.version,
        value: AnswerValue(row.value),
        doubtful: row.doubtful,
    })
    .collect())
}
