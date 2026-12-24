//! `questions`, `question_options`, `question_statements`, `question_pairs` (PRD QB-03, QB-07,
//! QB-12; Q-126 opsi a) lewat [`TenantTx`].
//!
//! - **Urutan:** soal baru mendapat `sort_order` maksimum paket (termasuk soal terhapus) + 1 setelah
//!   baris paket dikunci `FOR UPDATE`, sehingga pembuatan bersamaan berurutan. Menyunting tidak
//!   mengubah `sort_order`; nomor soal dihitung saat dibaca dengan `row_number()` atas soal yang
//!   belum dihapus.
//! - **Turunan:** opsi, pernyataan, dan pasangan disisipkan atau diperbarui menurut ID (`ON CONFLICT
//!   DO UPDATE`), dan yang tidak tercantum lagi dihapus, sehingga ID yang dipertahankan use case
//!   tetap ada.
//! - **Wacana:** wacana yang dirujuk dikunci `FOR SHARE` saat soal disimpan, sehingga tidak dapat
//!   dihapus bersamaan (penghapusan wacana mengunci `FOR UPDATE`, Q-127); FK komposit
//!   `questions_passage_fkey` memastikan wacana milik paket yang sama.
//! - **Ujian:** soal baru masuk `exam_questions` semua ujian yang memakai paketnya, dan soal yang
//!   dihapus dikeluarkan, dalam transaksi yang sama (Q-128). Membuat dan menghapus soal mengunci
//!   baris paket `FOR UPDATE`, sedangkan membuat ujian atau mengganti paketnya mengunci `FOR
//!   SHARE`, sehingga daftar soal ujian tidak tertinggal.
//! - **Kunci paket (QB-12, Q-135):** membuat, menyunting, dan menghapus soal lebih dulu mengunci
//!   baris paket lewat [`guard_package`] dan ditolak bila paket sudah dikerjakan peserta. Paket
//!   selalu dikunci sebelum wacana, sama seperti adapter wacana.
//! - **Import (QB-09, Q-136):** satu transaksi untuk seluruh berkas: paket dikunci lewat
//!   [`guard_package`], soal paket dibaca dan duplikat dicek dengan [`plan_import`], wacana soal yang
//!   disimpan dikunci `FOR SHARE`, lalu soal disisipkan urut berkas seperti membuat satu soal. Import
//!   lain ke paket yang sama menunggu kunci paket, sehingga melihat soal yang baru disimpan.
//! - **Saringan (QB-11):** `type` dan `missing_key` disaring di luar `row_number()`, sehingga
//!   nomor soal tetap nomor di paket. *Tanpa kunci* di SQL mengikuti [`Question::missing_key`]:
//!   tipe berkunci opsi (`QuestionType::keyed_by_options`) tanpa satu pun opsi `is_correct`.

use std::collections::{HashMap, HashSet};

use application::ports::audit::AuditEntry;
use application::ports::questions::{
    ImportItem, ImportSaved, NewQuestion, Question, QuestionBody, QuestionDeleted, QuestionOption,
    QuestionPair, QuestionPortError, QuestionQuery, QuestionSaved, QuestionStatement,
    QuestionStore, QuestionSummary,
};
use domain::identity::UserId;
use domain::media::MediaAssetId;
use domain::question_bank::{
    PassageId, QuestionId, QuestionPackageId, QuestionPartId, QuestionType, QuestionWeight,
};
use domain::question_import::{
    DuplicateKeys, DuplicateMode, ExistingQuestion, ImportPlan, plan_import,
};
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::question_packages::{PackageGuard, guard_package};
use super::{PgTenantUnitOfWork, TenantTx};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> QuestionPortError {
    QuestionPortError::new(err)
}

struct QuestionRow {
    id: Uuid,
    package_id: Uuid,
    passage_id: Option<Uuid>,
    kind: String,
    content: String,
    explanation: Option<String>,
    weight: i32,
    sort_order: i32,
    number: i64,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

struct OptionRow {
    question_id: Uuid,
    id: Uuid,
    content: String,
    is_correct: bool,
}

struct StatementRow {
    question_id: Uuid,
    id: Uuid,
    content: String,
    is_true: bool,
}

struct PairRow {
    question_id: Uuid,
    id: Uuid,
    left_content: String,
    right_content: String,
}

/// Melengkapi `rows` dengan opsi, pernyataan, dan pasangannya, dengan urutan baris tetap.
async fn with_parts(
    tx: &mut TenantTx<'_>,
    rows: Vec<QuestionRow>,
) -> Result<Vec<Question>, QuestionPortError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let tenant = tx.tenant_id().as_uuid();
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let options = sqlx::query_as!(
        OptionRow,
        "SELECT question_id, id, content, is_correct FROM question_options
          WHERE tenant_id = $1 AND question_id = ANY($2)
          ORDER BY question_id, sort_order",
        tenant,
        &ids
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let statements = sqlx::query_as!(
        StatementRow,
        "SELECT question_id, id, content, is_true FROM question_statements
          WHERE tenant_id = $1 AND question_id = ANY($2)
          ORDER BY question_id, sort_order",
        tenant,
        &ids
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let pairs = sqlx::query_as!(
        PairRow,
        "SELECT question_id, id, left_content, right_content FROM question_pairs
          WHERE tenant_id = $1 AND question_id = ANY($2)
          ORDER BY question_id, sort_order",
        tenant,
        &ids
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;

    let mut by_option: HashMap<Uuid, Vec<QuestionOption>> = HashMap::new();
    for row in options {
        by_option
            .entry(row.question_id)
            .or_default()
            .push(QuestionOption {
                id: QuestionPartId::from_uuid(row.id),
                content: row.content,
                is_correct: row.is_correct,
            });
    }
    let mut by_statement: HashMap<Uuid, Vec<QuestionStatement>> = HashMap::new();
    for row in statements {
        by_statement
            .entry(row.question_id)
            .or_default()
            .push(QuestionStatement {
                id: QuestionPartId::from_uuid(row.id),
                content: row.content,
                is_true: row.is_true,
            });
    }
    let mut by_pair: HashMap<Uuid, Vec<QuestionPair>> = HashMap::new();
    for row in pairs {
        by_pair
            .entry(row.question_id)
            .or_default()
            .push(QuestionPair {
                id: QuestionPartId::from_uuid(row.id),
                left_content: row.left_content,
                right_content: row.right_content,
            });
    }

    rows.into_iter()
        .map(|row| {
            Ok(Question {
                id: QuestionId::from_uuid(row.id),
                package_id: QuestionPackageId::from_uuid(row.package_id),
                number: u32::try_from(row.number).map_err(port)?,
                sort_order: row.sort_order,
                kind: QuestionType::parse(&row.kind).map_err(port)?,
                body: QuestionBody {
                    passage_id: row.passage_id.map(PassageId::from_uuid),
                    content: row.content,
                    explanation: row.explanation,
                    weight: QuestionWeight::from_hundredths(
                        u32::try_from(row.weight).map_err(port)?,
                    )
                    .map_err(port)?,
                    options: by_option.remove(&row.id).unwrap_or_default(),
                    statements: by_statement.remove(&row.id).unwrap_or_default(),
                    pairs: by_pair.remove(&row.id).unwrap_or_default(),
                },
                created_at: row.created_at,
                updated_at: row.updated_at,
            })
        })
        .collect()
}

async fn fetch_question(
    tx: &mut TenantTx<'_>,
    package: QuestionPackageId,
    id: QuestionId,
) -> Result<Option<Question>, QuestionPortError> {
    let row = sqlx::query_as!(
        QuestionRow,
        r#"SELECT id AS "id!", package_id AS "package_id!", passage_id, kind AS "kind!",
                  content AS "content!", explanation, weight AS "weight!",
                  sort_order AS "sort_order!", number AS "number!",
                  created_at AS "created_at!", updated_at AS "updated_at!"
             FROM (SELECT id, package_id, passage_id, type AS kind, content, explanation,
                          (weight * 100)::integer AS weight, sort_order,
                          row_number() OVER (ORDER BY sort_order) AS number,
                          created_at, updated_at
                     FROM questions
                    WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL) q
            WHERE id = $3"#,
        tx.tenant_id().as_uuid(),
        package.as_uuid(),
        id.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    Ok(with_parts(tx, row.into_iter().collect()).await?.pop())
}

/// Semua soal `package` yang belum dihapus, urut `sort_order`, beserta nomornya.
async fn fetch_all(
    tx: &mut TenantTx<'_>,
    package: QuestionPackageId,
) -> Result<Vec<Question>, QuestionPortError> {
    let rows = sqlx::query_as!(
        QuestionRow,
        r#"SELECT id AS "id!", package_id AS "package_id!", passage_id, type AS "kind!",
                  content AS "content!", explanation, (weight * 100)::integer AS "weight!",
                  sort_order AS "sort_order!",
                  row_number() OVER (ORDER BY sort_order) AS "number!",
                  created_at AS "created_at!", updated_at AS "updated_at!"
             FROM questions
            WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL
            ORDER BY sort_order"#,
        tx.tenant_id().as_uuid(),
        package.as_uuid()
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    with_parts(tx, rows).await
}

/// Menyisipkan `question` di akhir paketnya (`sort_order` maksimum + 1) beserta turunannya, lalu
/// memasukkannya ke `exam_questions` semua ujian yang memakai paket itu (Q-128). Baris paket sudah
/// dikunci dan wacananya sudah diperiksa pemanggil.
async fn insert_question(
    tx: &mut TenantTx<'_>,
    question: &NewQuestion,
) -> Result<(), QuestionPortError> {
    let tenant = tx.tenant_id().as_uuid();
    let body = &question.body;
    sqlx::query!(
        "INSERT INTO questions (tenant_id, id, package_id, passage_id, type, content,
                                explanation, weight, sort_order, created_by)
         SELECT $1, $2, $3, $9, $4, $5, $6, $7::integer::numeric / 100,
                COALESCE(max(sort_order), 0) + 1, $8
           FROM questions
          WHERE tenant_id = $1 AND package_id = $3",
        tenant,
        question.id.as_uuid(),
        question.package_id.as_uuid(),
        question.kind.as_str(),
        body.content,
        body.explanation.as_deref(),
        i32::try_from(body.weight.hundredths()).map_err(port)?,
        question.created_by.as_uuid(),
        body.passage_id.map(|id| id.as_uuid())
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    sync_parts(tx, question.id, body).await?;
    sqlx::query!(
        "INSERT INTO exam_questions (tenant_id, exam_id, question_id, sort_order)
         SELECT e.tenant_id, e.id, q.id, q.sort_order
           FROM exams e
           JOIN questions q ON q.tenant_id = e.tenant_id AND q.id = $3
          WHERE e.tenant_id = $1 AND e.package_id = $2 AND e.deleted_at IS NULL",
        tenant,
        question.package_id.as_uuid(),
        question.id.as_uuid()
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    Ok(())
}

/// Mengunci wacana `passage` milik `package` yang belum dihapus `FOR SHARE`; `false` bila tidak
/// ada. Tanpa wacana selalu `true`.
async fn lock_passage(
    tx: &mut TenantTx<'_>,
    package: QuestionPackageId,
    passage: Option<PassageId>,
) -> Result<bool, QuestionPortError> {
    let Some(passage) = passage else {
        return Ok(true);
    };
    let found = sqlx::query_scalar!(
        "SELECT id FROM passages
          WHERE tenant_id = $1 AND package_id = $2 AND id = $3 AND deleted_at IS NULL
            FOR SHARE",
        tx.tenant_id().as_uuid(),
        package.as_uuid(),
        passage.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    Ok(found.is_some())
}

/// Menyamakan turunan soal `question` dengan `body`: yang ID-nya ada diperbarui, yang baru
/// disisipkan, yang tidak tercantum dihapus. `sort_order` turunan = urutan di `body`, mulai 1.
async fn sync_parts(
    tx: &mut TenantTx<'_>,
    question: QuestionId,
    body: &QuestionBody,
) -> Result<(), QuestionPortError> {
    let tenant = tx.tenant_id().as_uuid();
    let question = question.as_uuid();
    let order = |len: usize| -> Result<Vec<i16>, QuestionPortError> {
        (1..=len)
            .map(|at| i16::try_from(at).map_err(port))
            .collect()
    };

    let ids: Vec<Uuid> = body.options.iter().map(|o| o.id.as_uuid()).collect();
    let contents: Vec<String> = body.options.iter().map(|o| o.content.clone()).collect();
    let correct: Vec<bool> = body.options.iter().map(|o| o.is_correct).collect();
    sqlx::query!(
        "DELETE FROM question_options
          WHERE tenant_id = $1 AND question_id = $2 AND id <> ALL($3)",
        tenant,
        question,
        &ids
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    sqlx::query!(
        "INSERT INTO question_options (tenant_id, id, question_id, sort_order, content, is_correct)
         SELECT $1, id, $2, sort_order, content, is_correct
           FROM unnest($3::uuid[], $4::smallint[], $5::text[], $6::boolean[])
                AS p(id, sort_order, content, is_correct)
         ON CONFLICT (tenant_id, id) DO UPDATE
            SET sort_order = EXCLUDED.sort_order, content = EXCLUDED.content,
                is_correct = EXCLUDED.is_correct
          WHERE question_options.question_id = EXCLUDED.question_id",
        tenant,
        question,
        &ids,
        &order(ids.len())?,
        &contents,
        &correct
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;

    let ids: Vec<Uuid> = body.statements.iter().map(|s| s.id.as_uuid()).collect();
    let contents: Vec<String> = body.statements.iter().map(|s| s.content.clone()).collect();
    let truth: Vec<bool> = body.statements.iter().map(|s| s.is_true).collect();
    sqlx::query!(
        "DELETE FROM question_statements
          WHERE tenant_id = $1 AND question_id = $2 AND id <> ALL($3)",
        tenant,
        question,
        &ids
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    sqlx::query!(
        "INSERT INTO question_statements (tenant_id, id, question_id, sort_order, content, is_true)
         SELECT $1, id, $2, sort_order, content, is_true
           FROM unnest($3::uuid[], $4::smallint[], $5::text[], $6::boolean[])
                AS p(id, sort_order, content, is_true)
         ON CONFLICT (tenant_id, id) DO UPDATE
            SET sort_order = EXCLUDED.sort_order, content = EXCLUDED.content,
                is_true = EXCLUDED.is_true
          WHERE question_statements.question_id = EXCLUDED.question_id",
        tenant,
        question,
        &ids,
        &order(ids.len())?,
        &contents,
        &truth
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;

    let ids: Vec<Uuid> = body.pairs.iter().map(|p| p.id.as_uuid()).collect();
    let lefts: Vec<String> = body.pairs.iter().map(|p| p.left_content.clone()).collect();
    let rights: Vec<String> = body.pairs.iter().map(|p| p.right_content.clone()).collect();
    sqlx::query!(
        "DELETE FROM question_pairs
          WHERE tenant_id = $1 AND question_id = $2 AND id <> ALL($3)",
        tenant,
        question,
        &ids
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    sqlx::query!(
        "INSERT INTO question_pairs (tenant_id, id, question_id, sort_order, left_content,
                                     right_content)
         SELECT $1, id, $2, sort_order, left_content, right_content
           FROM unnest($3::uuid[], $4::smallint[], $5::text[], $6::text[])
                AS p(id, sort_order, left_content, right_content)
         ON CONFLICT (tenant_id, id) DO UPDATE
            SET sort_order = EXCLUDED.sort_order, left_content = EXCLUDED.left_content,
                right_content = EXCLUDED.right_content
          WHERE question_pairs.question_id = EXCLUDED.question_id",
        tenant,
        question,
        &ids,
        &order(ids.len())?,
        &lefts,
        &rights
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    Ok(())
}

/// Menyalin wacana dan soal paket `from` yang belum dihapus ke paket `to`, milik `created_by`:
/// wacana mendapat ID baru (Q-127), soal mendapat ID baru dengan `sort_order` sama beserta opsi,
/// pernyataan, dan pasangannya (Q-126), dan `passage_id` soal salinan menunjuk wacana salinan.
/// Dipanggil dalam transaksi pembuatan salinan paket.
pub(crate) async fn copy_contents(
    tx: &mut TenantTx<'_>,
    from: QuestionPackageId,
    to: QuestionPackageId,
    created_by: UserId,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let tenant = tx.tenant_id().as_uuid();
    let passages = sqlx::query_scalar!(
        "SELECT id FROM passages
          WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL
          ORDER BY created_at, id",
        tenant,
        from.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;
    let passage_copies: Vec<Uuid> = passages.iter().map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        "INSERT INTO passages (tenant_id, id, package_id, title, content, created_by)
         SELECT p.tenant_id, m.new_id, $2, p.title, p.content, $3
           FROM passages p
           JOIN unnest($4::uuid[], $5::uuid[]) WITH ORDINALITY AS m(old_id, new_id, at)
             ON m.old_id = p.id
          WHERE p.tenant_id = $1
          ORDER BY m.at",
        tenant,
        to.as_uuid(),
        created_by.as_uuid(),
        &passages,
        &passage_copies
    )
    .execute(tx.conn())
    .await?;
    let sources = sqlx::query_scalar!(
        "SELECT id FROM questions
          WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL
          ORDER BY sort_order",
        tenant,
        from.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;
    if sources.is_empty() {
        return Ok(());
    }
    let copies: Vec<Uuid> = sources.iter().map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        "INSERT INTO questions (tenant_id, id, package_id, passage_id, type, content, explanation,
                                weight, sort_order, created_by)
         SELECT q.tenant_id, m.new_id, $2, pm.new_id, q.type, q.content, q.explanation, q.weight,
                q.sort_order, $3
           FROM questions q
           JOIN unnest($4::uuid[], $5::uuid[]) AS m(old_id, new_id) ON m.old_id = q.id
           LEFT JOIN unnest($6::uuid[], $7::uuid[]) AS pm(old_id, new_id)
             ON pm.old_id = q.passage_id
          WHERE q.tenant_id = $1",
        tenant,
        to.as_uuid(),
        created_by.as_uuid(),
        &sources,
        &copies,
        &passages,
        &passage_copies
    )
    .execute(tx.conn())
    .await?;
    sqlx::query!(
        "INSERT INTO question_options (tenant_id, id, question_id, sort_order, content, is_correct)
         SELECT o.tenant_id, uuidv7(), m.new_id, o.sort_order, o.content, o.is_correct
           FROM question_options o
           JOIN unnest($2::uuid[], $3::uuid[]) AS m(old_id, new_id) ON m.old_id = o.question_id
          WHERE o.tenant_id = $1",
        tenant,
        &sources,
        &copies
    )
    .execute(tx.conn())
    .await?;
    sqlx::query!(
        "INSERT INTO question_statements (tenant_id, id, question_id, sort_order, content, is_true)
         SELECT s.tenant_id, uuidv7(), m.new_id, s.sort_order, s.content, s.is_true
           FROM question_statements s
           JOIN unnest($2::uuid[], $3::uuid[]) AS m(old_id, new_id) ON m.old_id = s.question_id
          WHERE s.tenant_id = $1",
        tenant,
        &sources,
        &copies
    )
    .execute(tx.conn())
    .await?;
    sqlx::query!(
        "INSERT INTO question_pairs (tenant_id, id, question_id, sort_order, left_content,
                                     right_content)
         SELECT p.tenant_id, uuidv7(), m.new_id, p.sort_order, p.left_content, p.right_content
           FROM question_pairs p
           JOIN unnest($2::uuid[], $3::uuid[]) AS m(old_id, new_id) ON m.old_id = p.question_id
          WHERE p.tenant_id = $1",
        tenant,
        &sources,
        &copies
    )
    .execute(tx.conn())
    .await?;
    Ok(())
}

#[derive(Clone)]
pub struct PgQuestions {
    uow: PgTenantUnitOfWork,
}

impl PgQuestions {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl QuestionStore for PgQuestions {
    async fn list(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        query: &QuestionQuery,
    ) -> Result<Vec<Question>, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_as!(
            QuestionRow,
            r#"SELECT id AS "id!", package_id AS "package_id!", passage_id, kind AS "kind!",
                      content AS "content!", explanation, weight AS "weight!",
                      sort_order AS "sort_order!", number AS "number!",
                      created_at AS "created_at!", updated_at AS "updated_at!"
                 FROM (SELECT id, package_id, passage_id, type AS kind, content, explanation,
                              (weight * 100)::integer AS weight, sort_order,
                              row_number() OVER (ORDER BY sort_order) AS number,
                              created_at, updated_at,
                              type IN ('multiple_choice', 'complex_multiple_choice', 'true_false')
                              AND NOT EXISTS (SELECT 1 FROM question_options o
                                               WHERE o.tenant_id = questions.tenant_id
                                                 AND o.question_id = questions.id
                                                 AND o.is_correct) AS missing_key
                         FROM questions
                        WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL) q
                WHERE ($3::integer IS NULL OR sort_order > $3)
                  AND ($5::text IS NULL OR kind = $5)
                  AND ($6::boolean IS NULL OR missing_key = $6)
                ORDER BY sort_order
                LIMIT $4"#,
            tenant.as_uuid(),
            package.as_uuid(),
            query.after,
            i64::from(query.fetch),
            query.kind.map(|kind| kind.as_str()),
            query.missing_key
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        let questions = with_parts(&mut tx, rows).await?;
        tx.commit().await.map_err(port)?;
        Ok(questions)
    }

    async fn summary(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
    ) -> Result<QuestionSummary, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            r#"SELECT type AS "kind!", count(*) AS "total!",
                      count(*) FILTER (
                          WHERE type IN ('multiple_choice', 'complex_multiple_choice', 'true_false')
                            AND NOT EXISTS (SELECT 1 FROM question_options o
                                             WHERE o.tenant_id = q.tenant_id
                                               AND o.question_id = q.id
                                               AND o.is_correct)
                      ) AS "missing_key!"
                 FROM questions q
                WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL
                GROUP BY type"#,
            tenant.as_uuid(),
            package.as_uuid()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        let mut summary = QuestionSummary {
            total: 0,
            missing_key: 0,
            by_type: QuestionType::ALL
                .into_iter()
                .map(|kind| (kind, 0))
                .collect(),
        };
        for row in rows {
            let kind = QuestionType::parse(&row.kind).map_err(port)?;
            let total = u32::try_from(row.total).map_err(port)?;
            summary.total = summary.total.saturating_add(total);
            summary.missing_key = summary
                .missing_key
                .saturating_add(u32::try_from(row.missing_key).map_err(port)?);
            if let Some(slot) = summary.by_type.iter_mut().find(|(k, _)| *k == kind) {
                slot.1 = total;
            }
        }
        Ok(summary)
    }

    async fn find(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        id: QuestionId,
    ) -> Result<Option<Question>, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let found = fetch_question(&mut tx, package, id).await?;
        tx.commit().await.map_err(port)?;
        Ok(found)
    }

    async fn next_number(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
    ) -> Result<u32, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let count = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM questions
                WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL"#,
            tenant.as_uuid(),
            package.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        u32::try_from(count.saturating_add(1)).map_err(port)
    }

    async fn missing_media(
        &self,
        tenant: TenantId,
        ids: &[MediaAssetId],
    ) -> Result<Vec<MediaAssetId>, QuestionPortError> {
        let wanted: Vec<Uuid> = ids.iter().map(MediaAssetId::as_uuid).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let found: HashSet<Uuid> = sqlx::query_scalar!(
            "SELECT id FROM media_assets
              WHERE tenant_id = $1 AND id = ANY($2) AND category = 'media'
                AND deleted_at IS NULL",
            tenant.as_uuid(),
            &wanted
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?
        .into_iter()
        .collect();
        tx.commit().await.map_err(port)?;
        Ok(ids
            .iter()
            .copied()
            .filter(|id| !found.contains(&id.as_uuid()))
            .collect())
    }

    async fn all(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
    ) -> Result<Vec<Question>, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let questions = fetch_all(&mut tx, package).await?;
        tx.commit().await.map_err(port)?;
        Ok(questions)
    }

    async fn passage_usable(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        passage: PassageId,
    ) -> Result<bool, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let found = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM passages
                               WHERE tenant_id = $1 AND package_id = $2 AND id = $3
                                 AND deleted_at IS NULL) AS "found!""#,
            tenant.as_uuid(),
            package.as_uuid(),
            passage.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(found)
    }

    async fn create(
        &self,
        tenant: TenantId,
        question: &NewQuestion,
        audit: &AuditEntry,
    ) -> Result<QuestionSaved, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match guard_package(&mut tx, question.package_id)
            .await
            .map_err(port)?
        {
            PackageGuard::Missing => return Ok(QuestionSaved::NotFound),
            PackageGuard::Locked => return Ok(QuestionSaved::Locked),
            PackageGuard::Open => {}
        }
        if !lock_passage(&mut tx, question.package_id, question.body.passage_id).await? {
            return Ok(QuestionSaved::PassageUnavailable);
        }
        insert_question(&mut tx, question).await?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let created = fetch_question(&mut tx, question.package_id, question.id)
            .await?
            .ok_or_else(|| port("soal yang baru dibuat tidak terbaca"))?;
        tx.commit().await.map_err(port)?;
        Ok(QuestionSaved::Saved(Box::new(created)))
    }

    async fn import(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        items: &[ImportItem],
        mode: DuplicateMode,
    ) -> Result<ImportSaved, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match guard_package(&mut tx, package).await.map_err(port)? {
            PackageGuard::Missing => return Ok(ImportSaved::NotFound),
            PackageGuard::Locked => return Ok(ImportSaved::Locked),
            PackageGuard::Open => {}
        }
        let existing: Vec<ExistingQuestion> = fetch_all(&mut tx, package)
            .await?
            .iter()
            .map(Question::as_existing)
            .collect();
        let incoming: Vec<DuplicateKeys> = items
            .iter()
            .map(|item| item.question.body.duplicate_keys(item.question.kind))
            .collect();
        let (save, skipped) = match plan_import(&existing, &incoming, mode) {
            ImportPlan::Rejected(duplicates) => return Ok(ImportSaved::Rejected(duplicates)),
            ImportPlan::Save { save, skipped } => {
                (save.into_iter().collect::<HashSet<_>>(), skipped)
            }
        };
        let saved: Vec<(u32, &ImportItem)> = items
            .iter()
            .enumerate()
            .filter(|(at, _)| save.contains(at))
            .map(|(at, item)| Ok((u32::try_from(at + 1).map_err(port)?, item)))
            .collect::<Result<_, QuestionPortError>>()?;

        let mut usable: HashSet<PassageId> = HashSet::new();
        for (number, item) in &saved {
            let Some(passage) = item.question.body.passage_id else {
                continue;
            };
            if usable.contains(&passage) {
                continue;
            }
            if !lock_passage(&mut tx, package, Some(passage)).await? {
                return Ok(ImportSaved::PassageUnavailable { number: *number });
            }
            usable.insert(passage);
        }
        for (_, item) in &saved {
            if item.question.package_id != package {
                return Err(port("soal import bukan milik paket tujuan"));
            }
            insert_question(&mut tx, &item.question).await?;
            insert_audit_entry(&mut tx, &item.audit)
                .await
                .map_err(port)?;
        }
        tx.commit().await.map_err(port)?;
        Ok(ImportSaved::Saved {
            created: u32::try_from(saved.len()).map_err(port)?,
            skipped,
        })
    }

    async fn update(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        id: QuestionId,
        body: &QuestionBody,
        audit: &AuditEntry,
    ) -> Result<QuestionSaved, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match guard_package(&mut tx, package).await.map_err(port)? {
            PackageGuard::Missing => return Ok(QuestionSaved::NotFound),
            PackageGuard::Locked => return Ok(QuestionSaved::Locked),
            PackageGuard::Open => {}
        }
        if !lock_passage(&mut tx, package, body.passage_id).await? {
            return Ok(QuestionSaved::PassageUnavailable);
        }
        let updated = sqlx::query!(
            "UPDATE questions
                SET passage_id = $7, content = $4, explanation = $5,
                    weight = $6::integer::numeric / 100, updated_at = now()
              WHERE tenant_id = $1 AND package_id = $2 AND id = $3 AND deleted_at IS NULL",
            tenant.as_uuid(),
            package.as_uuid(),
            id.as_uuid(),
            body.content,
            body.explanation.as_deref(),
            i32::try_from(body.weight.hundredths()).map_err(port)?,
            body.passage_id.map(|id| id.as_uuid())
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if updated.rows_affected() == 0 {
            return Ok(QuestionSaved::NotFound);
        }
        sync_parts(&mut tx, id, body).await?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let question = fetch_question(&mut tx, package, id)
            .await?
            .ok_or_else(|| port("soal yang baru disunting tidak terbaca"))?;
        tx.commit().await.map_err(port)?;
        Ok(QuestionSaved::Saved(Box::new(question)))
    }

    async fn delete(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        id: QuestionId,
        audit: &AuditEntry,
    ) -> Result<QuestionDeleted, QuestionPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match guard_package(&mut tx, package).await.map_err(port)? {
            PackageGuard::Missing => return Ok(QuestionDeleted::NotFound),
            PackageGuard::Locked => return Ok(QuestionDeleted::Locked),
            PackageGuard::Open => {}
        }
        let deleted = sqlx::query!(
            "UPDATE questions SET deleted_at = now(), updated_at = now()
              WHERE tenant_id = $1 AND package_id = $2 AND id = $3 AND deleted_at IS NULL",
            tenant.as_uuid(),
            package.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if deleted.rows_affected() == 0 {
            return Ok(QuestionDeleted::NotFound);
        }
        sqlx::query!(
            "DELETE FROM exam_questions WHERE tenant_id = $1 AND question_id = $2",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(QuestionDeleted::Deleted)
    }
}
