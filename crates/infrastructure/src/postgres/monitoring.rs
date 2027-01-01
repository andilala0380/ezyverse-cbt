//! Daftar peserta Live Monitoring (PRD PRC-01; Q-161 opsi a, ADR-0025) lewat
//! [`TenantTx`](super::TenantTx). Siapa peserta sama dengan [`super::student_exams`], ditambah
//! siapa pun yang sudah pernah mulai: siswa yang pindah kelas atau dinonaktifkan di tengah ujian
//! tetap terpantau.
//!
//! Hitungan per peserta dibaca dengan satu query per tabel. Tabel berpartisi dibatasi sejak peserta
//! pertama mulai, sehingga partisi bulan sebelumnya tidak ikut dibaca.

use std::collections::{HashMap, HashSet};

use application::ports::monitoring::{
    AnswerReviewStore, AssignedStudents, MonitoringPortError, MonitoringStore, ParticipantAnswers,
    ProgressStore, Roster, RosterEntry, RosterQuery,
};
use application::ports::realtime::ParticipantProgress;
use domain::anticheat::DEFAULT_STRIKE_LIMIT;
use domain::authz::exam_coverage::ExamCoverage;
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::master::ClassId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::students::contains_pattern;
use super::{PgTenantUnitOfWork, TenantTx, scoring, student_exams};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> MonitoringPortError {
    MonitoringPortError::new(err)
}

#[derive(Clone)]
pub struct PgMonitoring {
    uow: PgTenantUnitOfWork,
}

impl PgMonitoring {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

/// Hitungan satu peserta yang sudah pernah mulai.
#[derive(Default, Clone, Copy)]
struct Counts {
    answered: i64,
    doubtful: i64,
    questions: i64,
    strikes: i64,
    focus_indicators: i64,
}

async fn counts(
    tx: &mut TenantTx<'_>,
    participants: &[Uuid],
    since: OffsetDateTime,
) -> sqlx::Result<HashMap<Uuid, Counts>> {
    let tenant = tx.tenant_id().as_uuid();
    let mut counts: HashMap<Uuid, Counts> = HashMap::with_capacity(participants.len());
    for row in sqlx::query!(
        r#"SELECT participant_id, count(*) AS "questions!"
             FROM participant_question_orders
            WHERE tenant_id = $1 AND participant_id = ANY($2)
            GROUP BY participant_id"#,
        tenant,
        participants
    )
    .fetch_all(tx.conn())
    .await?
    {
        counts.entry(row.participant_id).or_default().questions = row.questions;
    }
    for row in sqlx::query!(
        r#"SELECT participant_id,
                  count(*) FILTER (WHERE value NOT IN ('null', '""', '[]', '{}')) AS "answered!",
                  count(*) FILTER (WHERE doubtful) AS "doubtful!"
             FROM answers
            WHERE tenant_id = $1 AND participant_id = ANY($2) AND created_at >= $3
            GROUP BY participant_id"#,
        tenant,
        participants,
        since
    )
    .fetch_all(tx.conn())
    .await?
    {
        let counts = counts.entry(row.participant_id).or_default();
        (counts.answered, counts.doubtful) = (row.answered, row.doubtful);
    }
    for row in sqlx::query!(
        r#"SELECT v.participant_id, count(*) AS "strikes!"
             FROM exam_violations v
             JOIN exam_participants p ON p.tenant_id = v.tenant_id AND p.id = v.participant_id
            WHERE v.tenant_id = $1 AND v.participant_id = ANY($2) AND v.created_at >= $3
              AND (p.strike_reset_at IS NULL OR v.created_at >= p.strike_reset_at)
            GROUP BY v.participant_id"#,
        tenant,
        participants,
        since
    )
    .fetch_all(tx.conn())
    .await?
    {
        counts.entry(row.participant_id).or_default().strikes = row.strikes;
    }
    for row in sqlx::query!(
        r#"SELECT participant_id, count(*) AS "indicators!"
             FROM exam_focus_indicators
            WHERE tenant_id = $1 AND participant_id = ANY($2) AND created_at >= $3
            GROUP BY participant_id"#,
        tenant,
        participants,
        since
    )
    .fetch_all(tx.conn())
    .await?
    {
        counts
            .entry(row.participant_id)
            .or_default()
            .focus_indicators = row.indicators;
    }
    Ok(counts)
}

impl ProgressStore for PgMonitoring {
    async fn progress(
        &self,
        tenant: TenantId,
        participants: &[ParticipantId],
    ) -> Result<Vec<(ExamId, ParticipantProgress)>, MonitoringPortError> {
        let ids: Vec<Uuid> = participants.iter().map(|id| id.as_uuid()).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // `created_at` = `started_at`: hanya satu partisi per peserta. Hitungannya sama dengan
        // [`counts`].
        let rows = sqlx::query!(
            r#"SELECT p.exam_id, p.id, p.student_id,
                      count(a.question_id)
                          FILTER (WHERE a.value NOT IN ('null', '""', '[]', '{}')) AS "answered!",
                      count(a.question_id) FILTER (WHERE a.doubtful) AS "doubtful!"
                 FROM exam_participants p
                 JOIN answers a ON a.tenant_id = p.tenant_id AND a.participant_id = p.id
                               AND a.created_at = p.started_at
                WHERE p.tenant_id = $1 AND p.id = ANY($2)
                GROUP BY p.exam_id, p.id, p.student_id"#,
            tenant.as_uuid(),
            &ids
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter()
            .map(|row| {
                let progress = ParticipantProgress {
                    participant: ParticipantId::from_uuid(row.id),
                    student: StudentId::from_uuid(row.student_id),
                    answered: u32::try_from(row.answered).map_err(port)?,
                    doubtful: u32::try_from(row.doubtful).map_err(port)?,
                };
                Ok((ExamId::from_uuid(row.exam_id), progress))
            })
            .collect()
    }
}

impl AssignedStudents for PgMonitoring {
    async fn students(
        &self,
        tenant: TenantId,
        session_slots: &[Uuid],
        rooms: &[Uuid],
    ) -> Result<HashSet<StudentId>, MonitoringPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let ids = sqlx::query_scalar!(
            "SELECT id FROM students
              WHERE tenant_id = $1
                AND (session_slot_id = ANY($2) OR room_id = ANY($3))",
            tenant.as_uuid(),
            session_slots,
            rooms,
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(ids.into_iter().map(StudentId::from_uuid).collect())
    }
}

impl AnswerReviewStore for PgMonitoring {
    async fn answers(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        participant: ParticipantId,
    ) -> Result<Option<ParticipantAnswers>, MonitoringPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let enrolled = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1
                                FROM exam_participants p
                                JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
                               WHERE p.tenant_id = $1 AND p.exam_id = $2 AND p.id = $3
                                 AND ($4 OR s.session_slot_id = ANY($5) OR s.room_id = ANY($6)))
                      AS "enrolled!""#,
            tenant.as_uuid(),
            exam.as_uuid(),
            participant.as_uuid(),
            coverage.is_whole(),
            &coverage.session_slots(),
            &coverage.rooms(),
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        if !enrolled {
            return Ok(None);
        }
        let paper = student_exams::paper(tx.conn(), tenant, participant)
            .await
            .map_err(port)?;
        let answers = scoring::load(tx.conn(), tenant, participant)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(Some(ParticipantAnswers { paper, answers }))
    }
}

impl MonitoringStore for PgMonitoring {
    async fn roster(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        query: &RosterQuery,
    ) -> Result<Roster, MonitoringPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let head = sqlx::query!(
            r#"SELECT now() AS "now!",
                      (SELECT strike_limit FROM tenant_settings
                        WHERE tenant_id = $1) AS strike_limit,
                      (SELECT warning_presets FROM tenant_settings
                        WHERE tenant_id = $1) AS warning_presets,
                      (SELECT count(*)
                         FROM exam_questions eq
                         JOIN questions q ON q.tenant_id = eq.tenant_id AND q.id = eq.question_id
                        WHERE eq.tenant_id = $1 AND eq.exam_id = $2
                          AND q.deleted_at IS NULL) AS "question_count!""#,
            tenant.as_uuid(),
            exam.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        let rows = sqlx::query!(
            r#"SELECT s.id, s.user_id, s.name, u.username, s.nisn, s.class_id, c.class_code,
                      (SELECT r.name FROM rooms r
                        WHERE r.tenant_id = s.tenant_id AND r.id = s.room_id) AS room_name,
                      (SELECT slot.name FROM exam_session_slots slot
                        WHERE slot.tenant_id = s.tenant_id
                          AND slot.id = s.session_slot_id) AS session_slot_name,
                      p.id AS "participant_id?", COALESCE(p.status, 'terjadwal') AS "status!",
                      p.started_at AS "started_at?", p.finished_at AS "finished_at?",
                      w.starts_at AS "starts_at?", w.ends_at AS "ends_at?",
                      e.duration_minutes, e.late_cut,
                      exam_extension_minutes(e.tenant_id, e.id, s.session_slot_id, p.id)
                          AS "extension_minutes!"
                 FROM exams e
                 JOIN students s ON s.tenant_id = e.tenant_id
                 JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
                 JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id
                 LEFT JOIN exam_session_windows w
                   ON w.tenant_id = e.tenant_id AND w.exam_id = e.id
                  AND w.session_slot_id = s.session_slot_id
                 LEFT JOIN exam_participants p
                   ON p.tenant_id = e.tenant_id AND p.exam_id = e.id AND p.student_id = s.id
                WHERE e.tenant_id = $1 AND e.id = $2
                  AND (p.started_at IS NOT NULL
                       OR (s.deleted_at IS NULL AND u.status = 'active'
                           AND w.starts_at IS NOT NULL
                           AND (e.religion_filter IS NULL OR e.religion_filter = s.religion)
                           AND EXISTS (SELECT 1 FROM exam_classes ec
                                        WHERE ec.tenant_id = e.tenant_id AND ec.exam_id = e.id
                                          AND ec.class_id = s.class_id)))
                  AND ($3::uuid IS NULL OR s.class_id = $3)
                  AND ($4::text IS NULL OR s.name ILIKE $4 OR u.username ILIKE $4
                       OR s.nisn LIKE $4)
                  AND ($5 OR s.session_slot_id = ANY($6) OR s.room_id = ANY($7))
                ORDER BY c.grade_level, c.class_code COLLATE "C", s.name COLLATE natural_sort, s.id"#,
            tenant.as_uuid(),
            exam.as_uuid(),
            query.class_id.map(|id| id.as_uuid()),
            query.search.as_deref().map(contains_pattern),
            coverage.is_whole(),
            &coverage.session_slots(),
            &coverage.rooms(),
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        let started: Vec<Uuid> = rows
            .iter()
            .filter(|row| row.started_at.is_some())
            .filter_map(|row| row.participant_id)
            .collect();
        let counts = match rows.iter().filter_map(|row| row.started_at).min() {
            Some(since) => counts(&mut tx, &started, since).await.map_err(port)?,
            None => HashMap::new(),
        };
        tx.commit().await.map_err(port)?;
        let entries = rows
            .into_iter()
            .map(|row| {
                let count = row.participant_id.and_then(|id| counts.get(&id)).copied();
                let questions = match count {
                    Some(count) if count.questions > 0 => count.questions,
                    _ => head.question_count,
                };
                let count = count.unwrap_or_default();
                let extension_minutes = u32::try_from(row.extension_minutes).map_err(port)?;
                Ok(RosterEntry {
                    student: StudentId::from_uuid(row.id),
                    user: UserId::from_uuid(row.user_id),
                    participant: row.participant_id.map(ParticipantId::from_uuid),
                    name: row.name,
                    username: row.username,
                    nisn: row.nisn,
                    class_id: ClassId::from_uuid(row.class_id),
                    class_name: row.class_code,
                    room_name: row.room_name,
                    session_slot_name: row.session_slot_name,
                    status: ParticipantStatus::parse(&row.status).map_err(port)?,
                    started_at: row.started_at,
                    finished_at: row.finished_at,
                    time: row
                        .starts_at
                        .zip(row.ends_at)
                        .map(|(starts_at, ends_at)| ExamTime {
                            starts_at,
                            ends_at,
                            duration_minutes: row.duration_minutes,
                            late_cut: row.late_cut,
                            extension_minutes,
                        }),
                    answered: u32::try_from(count.answered).map_err(port)?,
                    doubtful: u32::try_from(count.doubtful).map_err(port)?,
                    question_count: u32::try_from(questions).map_err(port)?,
                    strikes: count.strikes,
                    focus_indicators: count.focus_indicators,
                })
            })
            .collect::<Result<_, MonitoringPortError>>()?;
        Ok(Roster {
            now: head.now,
            strike_limit: head.strike_limit.map_or(DEFAULT_STRIKE_LIMIT, i64::from),
            warning_presets: head.warning_presets.unwrap_or_default(),
            entries,
        })
    }
}
