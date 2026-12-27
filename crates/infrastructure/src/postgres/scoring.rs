//! Memuat paper, kunci, bobot, dan jawaban satu peserta untuk dinilai `domain::scoring` (PRD RES-01,
//! 02; BE §13.4; Q-146 opsi a). Satu kueri dalam transaksi pemanggil: kegagalan membaca menjadi
//! galat dan tidak pernah menjadi nilai 0.

use domain::answer::AnswerValue;
use domain::participant::ParticipantId;
use domain::question_bank::{QuestionPartId, QuestionType};
use domain::scoring::{AnswerKey, ScoredQuestion, final_score};
use domain::tenant::TenantId;
use sqlx::PgConnection;
use uuid::Uuid;

type LoadError = Box<dyn std::error::Error + Send + Sync>;

fn part_ids(ids: Vec<Uuid>) -> Vec<QuestionPartId> {
    ids.into_iter().map(QuestionPartId::from_uuid).collect()
}

/// Nilai akhir peserta dari jawaban tersimpan. Soal yang dihapus sesudah peserta mulai dilewati,
/// seperti di `/paper`.
pub(super) async fn score(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
) -> Result<f64, LoadError> {
    let rows = sqlx::query!(
        r#"SELECT q.type AS kind, q.weight::float8 AS "weight!", o.pair_ids AS right_order,
                  (SELECT a.value FROM answers a
                    WHERE a.tenant_id = o.tenant_id AND a.participant_id = o.participant_id
                      AND a.question_id = o.question_id AND a.created_at = p.started_at)
                      AS "answer?",
                  ARRAY(SELECT c.id FROM question_options c
                         WHERE c.tenant_id = q.tenant_id AND c.question_id = q.id
                           AND c.is_correct) AS "correct_ids!",
                  ARRAY(SELECT s.id FROM question_statements s
                         WHERE s.tenant_id = q.tenant_id AND s.question_id = q.id
                         ORDER BY s.id) AS "statement_ids!",
                  ARRAY(SELECT s.is_true FROM question_statements s
                         WHERE s.tenant_id = q.tenant_id AND s.question_id = q.id
                         ORDER BY s.id) AS "statement_truths!",
                  ARRAY(SELECT r.id FROM question_pairs r
                         WHERE r.tenant_id = q.tenant_id AND r.question_id = q.id
                         ORDER BY r.id) AS "pair_ids!",
                  ARRAY(SELECT r.right_content FROM question_pairs r
                         WHERE r.tenant_id = q.tenant_id AND r.question_id = q.id
                         ORDER BY r.id) AS "pair_rights!"
             FROM participant_question_orders o
             JOIN exam_participants p ON p.tenant_id = o.tenant_id AND p.id = o.participant_id
             JOIN questions q ON q.tenant_id = o.tenant_id AND q.id = o.question_id
            WHERE o.tenant_id = $1 AND o.participant_id = $2 AND q.deleted_at IS NULL
            ORDER BY o.position"#,
        tenant.as_uuid(),
        participant.as_uuid(),
    )
    .fetch_all(conn)
    .await?;
    let questions = rows
        .into_iter()
        .map(|row| {
            let key = match QuestionType::parse(&row.kind)? {
                QuestionType::MultipleChoice | QuestionType::TrueFalse => AnswerKey::SingleChoice {
                    correct: part_ids(row.correct_ids),
                },
                QuestionType::ComplexMultipleChoice => AnswerKey::ComplexChoice {
                    correct: part_ids(row.correct_ids),
                },
                QuestionType::MultipleTrueFalse => AnswerKey::Statements(
                    part_ids(row.statement_ids)
                        .into_iter()
                        .zip(row.statement_truths)
                        .collect(),
                ),
                QuestionType::Matching => AnswerKey::Matching {
                    pairs: part_ids(row.pair_ids)
                        .into_iter()
                        .zip(row.pair_rights)
                        .collect(),
                    right_order: part_ids(row.right_order),
                },
                QuestionType::Essay => AnswerKey::Essay,
            };
            Ok(ScoredQuestion {
                weight: row.weight,
                key,
                answer: row.answer.map(AnswerValue),
            })
        })
        .collect::<Result<Vec<_>, LoadError>>()?;
    Ok(final_score(&questions))
}
