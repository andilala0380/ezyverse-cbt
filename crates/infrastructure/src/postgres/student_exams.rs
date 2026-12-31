//! Ujian tempat siswa menjadi peserta (PRD STU-01, 04, EXM-05..08; Q-131 opsi a) lewat
//! [`TenantTx`](super::TenantTx).
//!
//! Peserta = siswa dengan akun aktif yang belum dihapus, kelasnya terdaftar di `exam_classes`,
//! agamanya memenuhi `religion_filter` (NULL = semua; ejaan keduanya mengikuti daftar agama
//! tenant), dan sesinya punya baris di `exam_session_windows` ujian itu; ujian belum dihapus.
//! Jendela peserta = jendela sesinya.
//!
//! Paper peserta (Q-132 opsi a) dibangun dari `participant_question_orders` tanpa membaca kolom
//! kunci (`is_correct`, `is_true`, `explanation`, `weight`), sehingga kunci tidak pernah keluar
//! dari basis data lewat jalur siswa (SEC-001). Penyimpanan jawaban ada di [`super::answers`].

use std::collections::{BTreeMap, BTreeSet};

use application::ports::student_exams::{
    AnswerDraft, Paper, PaperPart, PaperPassage, PaperQuestion, PendingWarning, SaveOutcome,
    SavedAnswer, StudentExam, StudentExamPortError, StudentExamStore,
};
use domain::exam::{ExamId, ExamToken};
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::master::SubjectId;
use domain::media::MediaAssetId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::question_bank::{PassageId, QuestionId, QuestionPartId, QuestionType};
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::warning::WarningId;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{PgTenantUnitOfWork, answers};

pub(super) fn port(
    err: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> StudentExamPortError {
    StudentExamPortError::new(err)
}

#[derive(Clone)]
pub struct PgStudentExams {
    uow: PgTenantUnitOfWork,
}

impl PgStudentExams {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }

    /// Ujian peserta milik `user`; hanya `exam` bila diberikan.
    async fn query(
        &self,
        tenant: TenantId,
        user: UserId,
        exam: Option<ExamId>,
    ) -> Result<Vec<StudentExam>, StudentExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            r#"SELECT e.id, s.id AS student_id, s.name AS student_name,
                      c.class_code,
                      s.photo_asset_id AS "student_photo?", e.title, e.subject_id,
                      sub.name AS subject_name, et.name AS exam_type_name, e.duration_minutes,
                      (SELECT count(*)
                         FROM exam_questions eq
                         JOIN questions q ON q.tenant_id = eq.tenant_id AND q.id = eq.question_id
                        WHERE eq.tenant_id = e.tenant_id AND eq.exam_id = e.id
                          AND q.deleted_at IS NULL) AS "question_count!",
                      e.religion_filter, slot.name AS session_slot_name, w.starts_at, w.ends_at,
                      COALESCE(p.status, 'terjadwal') AS "status!", e.hide_token, e.token,
                      e.created_by, e.late_cut,
                      exam_extension_minutes(e.tenant_id, e.id, s.session_slot_id, p.id)
                          AS "extension_minutes!",
                      p.id AS "participant_id?",
                      p.started_at AS "started_at?", e.show_score,
                      p.final_score AS "final_score?"
                 FROM students s
                 JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
                 JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id
                 JOIN exam_classes ec ON ec.tenant_id = s.tenant_id AND ec.class_id = s.class_id
                 JOIN exams e ON e.tenant_id = ec.tenant_id AND e.id = ec.exam_id
                 JOIN exam_session_windows w
                   ON w.tenant_id = e.tenant_id AND w.exam_id = e.id
                  AND w.session_slot_id = s.session_slot_id
                 JOIN exam_session_slots slot
                   ON slot.tenant_id = w.tenant_id AND slot.id = w.session_slot_id
                 JOIN subjects sub ON sub.tenant_id = e.tenant_id AND sub.id = e.subject_id
                 JOIN exam_types et ON et.tenant_id = e.tenant_id AND et.id = e.exam_type_id
                 LEFT JOIN exam_participants p
                   ON p.tenant_id = e.tenant_id AND p.exam_id = e.id AND p.student_id = s.id
                WHERE s.tenant_id = $1 AND s.user_id = $2 AND s.deleted_at IS NULL
                  AND u.status = 'active'
                  AND e.deleted_at IS NULL
                  AND (e.religion_filter IS NULL OR e.religion_filter = s.religion)
                  AND ($3::uuid IS NULL OR e.id = $3)
                ORDER BY w.starts_at, e.title, e.id"#,
            tenant.as_uuid(),
            user.as_uuid(),
            exam.map(|id| id.as_uuid()) as Option<Uuid>,
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter()
            .map(|row| {
                Ok(StudentExam {
                    id: ExamId::from_uuid(row.id),
                    student: StudentId::from_uuid(row.student_id),
                    student_name: row.student_name,
                    class_name: row.class_code,
                    student_photo: row.student_photo.map(MediaAssetId::from_uuid),
                    title: row.title,
                    subject_id: SubjectId::from_uuid(row.subject_id),
                    subject_name: row.subject_name,
                    exam_type_name: row.exam_type_name,
                    duration_minutes: row.duration_minutes,
                    question_count: u32::try_from(row.question_count).map_err(port)?,
                    religion_filter: row.religion_filter,
                    session_slot_name: row.session_slot_name,
                    starts_at: row.starts_at,
                    ends_at: row.ends_at,
                    late_cut: row.late_cut,
                    extension_minutes: u32::try_from(row.extension_minutes).map_err(port)?,
                    participant: row.participant_id.map(ParticipantId::from_uuid),
                    status: ParticipantStatus::parse(&row.status).map_err(port)?,
                    started_at: row.started_at,
                    show_score: row.show_score,
                    final_score: row.final_score,
                    hide_token: row.hide_token,
                    token: ExamToken::parse(&row.token)
                        .ok_or_else(|| port("token ujian tersimpan tidak sah"))?,
                    created_by: UserId::from_uuid(row.created_by),
                })
            })
            .collect()
    }
}

/// Bagian soal per soal: opsi, pernyataan, atau pasangan.
type Parts<T> = BTreeMap<Uuid, Vec<T>>;

fn part(id: Uuid, content: String) -> PaperPart {
    PaperPart {
        id: QuestionPartId::from_uuid(id),
        content,
    }
}

/// Paper peserta dari urutan tersimpannya, tanpa kunci.
pub(super) async fn paper(
    conn: &mut PgConnection,
    tenant: TenantId,
    participant: ParticipantId,
) -> Result<Paper, StudentExamPortError> {
    let orders = sqlx::query!(
        r#"SELECT o.question_id, o.position, o.option_ids, o.pair_ids,
                  q.type AS kind, q.content, q.passage_id,
                  COALESCE((SELECT a.version FROM answers a
                             WHERE a.tenant_id = o.tenant_id
                               AND a.participant_id = o.participant_id
                               AND a.question_id = o.question_id
                               AND a.created_at = p.started_at), 0) AS "version!"
             FROM participant_question_orders o
             JOIN exam_participants p
               ON p.tenant_id = o.tenant_id AND p.id = o.participant_id
             JOIN questions q ON q.tenant_id = o.tenant_id AND q.id = o.question_id
            WHERE o.tenant_id = $1 AND o.participant_id = $2 AND q.deleted_at IS NULL
            ORDER BY o.position"#,
        tenant.as_uuid(),
        participant.as_uuid(),
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(port)?;
    let ids: Vec<Uuid> = orders.iter().map(|o| o.question_id).collect();

    let mut options: BTreeMap<Uuid, String> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT id, content FROM question_options
          WHERE tenant_id = $1 AND question_id = ANY($2)",
        tenant.as_uuid(),
        &ids,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(port)?
    {
        options.insert(row.id, row.content);
    }
    let mut statements: Parts<PaperPart> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT question_id, id, content FROM question_statements
          WHERE tenant_id = $1 AND question_id = ANY($2)
          ORDER BY question_id, sort_order",
        tenant.as_uuid(),
        &ids,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(port)?
    {
        statements
            .entry(row.question_id)
            .or_default()
            .push(part(row.id, row.content));
    }
    let mut left: Parts<PaperPart> = BTreeMap::new();
    let mut right: BTreeMap<Uuid, String> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT question_id, id, left_content, right_content FROM question_pairs
          WHERE tenant_id = $1 AND question_id = ANY($2)
          ORDER BY question_id, sort_order",
        tenant.as_uuid(),
        &ids,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(port)?
    {
        right.insert(row.id, row.right_content);
        left.entry(row.question_id)
            .or_default()
            .push(part(row.id, row.left_content));
    }

    let mut questions = Vec::with_capacity(orders.len());
    let mut passage_order: Vec<Uuid> = Vec::new();
    let mut seen = BTreeSet::new();
    for order in orders {
        if let Some(passage) = order.passage_id
            && seen.insert(passage)
        {
            passage_order.push(passage);
        }
        questions.push(PaperQuestion {
            id: QuestionId::from_uuid(order.question_id),
            position: u32::try_from(order.position).map_err(port)?,
            kind: QuestionType::parse(&order.kind).map_err(port)?,
            content: order.content,
            passage_id: order.passage_id.map(PassageId::from_uuid),
            options: order
                .option_ids
                .iter()
                .filter_map(|id| options.get(id).map(|c| part(*id, c.clone())))
                .collect(),
            statements: statements.remove(&order.question_id).unwrap_or_default(),
            left: left.remove(&order.question_id).unwrap_or_default(),
            right: order
                .pair_ids
                .iter()
                .filter_map(|id| right.get(id).cloned())
                .collect(),
            version: order.version,
        });
    }

    let mut passages: BTreeMap<Uuid, PaperPassage> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT id, title, content FROM passages
          WHERE tenant_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
        tenant.as_uuid(),
        &passage_order,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(port)?
    {
        passages.insert(
            row.id,
            PaperPassage {
                id: PassageId::from_uuid(row.id),
                title: row.title,
                content: row.content,
            },
        );
    }
    Ok(Paper {
        questions,
        passages: passage_order
            .iter()
            .filter_map(|id| passages.remove(id))
            .collect(),
    })
}

impl StudentExamStore for PgStudentExams {
    async fn list(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> Result<Vec<StudentExam>, StudentExamPortError> {
        self.query(tenant, user, None).await
    }

    async fn find(
        &self,
        tenant: TenantId,
        user: UserId,
        exam: ExamId,
    ) -> Result<Option<StudentExam>, StudentExamPortError> {
        Ok(self
            .query(tenant, user, Some(exam))
            .await?
            .into_iter()
            .next())
    }

    async fn paper(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> Result<Paper, StudentExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let paper = paper(tx.conn(), tenant, participant).await?;
        tx.commit().await.map_err(port)?;
        Ok(paper)
    }

    async fn save_answers(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        time: ExamTime,
        now: OffsetDateTime,
        drafts: Vec<AnswerDraft>,
    ) -> Result<SaveOutcome, StudentExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let outcome = answers::save(tx.conn(), tenant, participant, time, now, drafts).await?;
        tx.commit().await.map_err(port)?;
        Ok(outcome)
    }

    async fn answers(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> Result<Vec<SavedAnswer>, StudentExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let saved = answers::list(tx.conn(), tenant, participant).await?;
        tx.commit().await.map_err(port)?;
        Ok(saved)
    }

    async fn pending_warnings(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> Result<Vec<PendingWarning>, StudentExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            "SELECT id, message, created_at FROM exam_warnings
              WHERE tenant_id = $1 AND participant_id = $2 AND acknowledged_at IS NULL
              ORDER BY created_at, id",
            tenant.as_uuid(),
            participant.as_uuid(),
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows
            .into_iter()
            .map(|row| PendingWarning {
                id: WarningId::from_uuid(row.id),
                message: row.message,
                sent_at: row.created_at,
            })
            .collect())
    }

    async fn acknowledge_warning(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        warning: WarningId,
    ) -> Result<Option<OffsetDateTime>, StudentExamPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let acknowledged_at = sqlx::query_scalar!(
            r#"UPDATE exam_warnings
                  SET acknowledged_at = COALESCE(acknowledged_at, clock_timestamp())
                WHERE tenant_id = $1 AND participant_id = $2 AND id = $3
            RETURNING acknowledged_at AS "acknowledged_at!""#,
            tenant.as_uuid(),
            participant.as_uuid(),
            warning.as_uuid(),
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(acknowledged_at)
    }
}
