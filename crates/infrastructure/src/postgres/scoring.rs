//! Memuat paper, kunci, bobot, dan jawaban satu peserta untuk dinilai `domain::scoring` (PRD RES-01,
//! 02; BE §13.4; Q-146 opsi a). Satu kueri dalam transaksi pemanggil: kegagalan membaca menjadi
//! galat dan tidak pernah menjadi nilai 0. Submit dan detail jawaban bagi pengawas (ADR-0027)
//! memakai [`load`] yang sama.

use application::ports::monitoring::ReviewedAnswer;
use domain::answer::AnswerValue;
use domain::participant::ParticipantId;
use domain::question_bank::{QuestionId, QuestionPartId, QuestionType};
use domain::scoring::{AnswerKey, ScoredQuestion, final_score};
use domain::tenant::TenantId;
use sqlx::PgConnection;
use uuid::Uuid;

type LoadError = Box<dyn std::error::Error + Send + Sync>;

fn part_ids(ids: Vec<Uuid>) -> Vec<QuestionPartId> {
    ids.into_iter().map(QuestionPartId::from_uuid).collect()
}

/// Nilai akhir peserta dari jawaban tersimpan.
pub(super) async fn score(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
) -> Result<f64, LoadError> {
    let questions: Vec<_> = load(conn, tenant, participant)
        .await?
        .into_iter()
        .map(|answer| answer.scored)
        .collect();
    Ok(final_score(&questions))
}

/// Setiap soal paper dengan kunci dan jawaban tersimpannya, urut nomor. Soal yang dihapus sesudah
/// peserta mulai dilewati, seperti di `/paper`.
pub(super) async fn load(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
) -> Result<Vec<ReviewedAnswer>, LoadError> {
    let rows = sqlx::query!(
        r#"SELECT o.question_id, q.type AS kind, q.weight::float8 AS "weight!", o.pair_ids AS right_order,
                  (SELECT a.value FROM answers a
                    WHERE a.tenant_id = o.tenant_id AND a.participant_id = o.participant_id
                      AND a.question_id = o.question_id AND a.created_at = p.started_at)
                      AS "answer?",
                  COALESCE((SELECT a.doubtful FROM answers a
                             WHERE a.tenant_id = o.tenant_id
                               AND a.participant_id = o.participant_id
                               AND a.question_id = o.question_id
                               AND a.created_at = p.started_at), false) AS "doubtful!",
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
    rows.into_iter()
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
            Ok(ReviewedAnswer {
                question: QuestionId::from_uuid(row.question_id),
                doubtful: row.doubtful,
                scored: ScoredQuestion {
                    weight: row.weight,
                    key,
                    answer: row.answer.map(AnswerValue),
                },
            })
        })
        .collect()
}
