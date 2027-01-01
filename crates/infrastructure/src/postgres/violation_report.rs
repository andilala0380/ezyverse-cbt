//! Linimasa Laporan Pelanggaran (PRD AUD-01; Q-175 opsi a) lewat [`TenantTx`](super::TenantTx).

use application::ports::violation_report::{
    Mark, TimelineActor, TimelineDetail, TimelineEntry, TimelineQuery, TimelineStudent,
    ViolationReportPortError, ViolationReportStore,
};
use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::authz::exam_coverage::ExamCoverage;
use domain::device::{DeviceRequestKind, DeviceRequestStatus};
use domain::exam::ExamId;
use domain::participant::ParticipantStatus;
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::violation_report::TimelineKind;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::PgTenantUnitOfWork;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ViolationReportPortError {
    ViolationReportPortError::new(err)
}

/// Kolom yang wajib ada bagi jenis barisnya.
fn need<T>(value: Option<T>) -> Result<T, ViolationReportPortError> {
    value.ok_or_else(|| port("baris linimasa tidak lengkap"))
}

/// Keenam sumber kejadian pengawasan sebuah ujian.
#[derive(Clone)]
pub struct PgViolationReport {
    uow: PgTenantUnitOfWork,
}

impl PgViolationReport {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

/// Satu baris halaman; kolom yang bukan milik jenisnya kosong.
struct Row {
    kind: String,
    at: OffsetDateTime,
    id: Uuid,
    student_id: Option<Uuid>,
    student_name: Option<String>,
    nisn: Option<String>,
    class_code: Option<String>,
    /// Pelaku paksa kumpul adalah sistem.
    by_system: bool,
    actor_name: Option<String>,
    /// Jenis pelanggaran, indikasi, atau permintaan; status sebelumnya untuk paksa kumpul.
    subtype: Option<String>,
    occurred_at: Option<OffsetDateTime>,
    unblocked_at: Option<OffsetDateTime>,
    unblocked_by_name: Option<String>,
    resolved_at: Option<OffsetDateTime>,
    resolved_by_name: Option<String>,
    message: Option<String>,
    acknowledged_at: Option<OffsetDateTime>,
    reason: Option<String>,
    minutes: Option<i32>,
    session_slot_name: Option<String>,
    request_status: Option<String>,
    device_label: Option<String>,
    previous_device_label: Option<String>,
    decided_at: Option<OffsetDateTime>,
    used_at: Option<OffsetDateTime>,
}

fn mark(
    at: Option<OffsetDateTime>,
    by_name: Option<String>,
) -> Result<Option<Mark>, ViolationReportPortError> {
    at.map(|at| {
        Ok(Mark {
            at,
            by_name: need(by_name)?,
        })
    })
    .transpose()
}

impl TryFrom<Row> for TimelineEntry {
    type Error = ViolationReportPortError;

    fn try_from(row: Row) -> Result<Self, Self::Error> {
        let student = row
            .student_id
            .map(|id| {
                Ok::<_, ViolationReportPortError>(TimelineStudent {
                    id: StudentId::from_uuid(id),
                    name: need(row.student_name)?,
                    nisn: row.nisn,
                    class_name: need(row.class_code)?,
                })
            })
            .transpose()?;
        let actor = if row.by_system {
            Some(TimelineActor::System)
        } else {
            row.actor_name.map(|name| TimelineActor::Staff { name })
        };
        let detail = match TimelineKind::parse(&row.kind).map_err(port)? {
            TimelineKind::Violation => TimelineDetail::Violation {
                kind: ViolationKind::parse(&need(row.subtype)?).map_err(port)?,
                occurred_at: need(row.occurred_at)?,
                unblocked: mark(row.unblocked_at, row.unblocked_by_name)?,
                resolved: mark(row.resolved_at, row.resolved_by_name)?,
            },
            TimelineKind::FocusIndicator => TimelineDetail::FocusIndicator {
                kind: IndicatorKind::parse(&need(row.subtype)?).map_err(port)?,
                occurred_at: need(row.occurred_at)?,
            },
            TimelineKind::Warning => TimelineDetail::Warning {
                message: need(row.message)?,
                acknowledged_at: row.acknowledged_at,
            },
            TimelineKind::ForceSubmit => TimelineDetail::ForceSubmit {
                previous_status: ParticipantStatus::parse(&need(row.subtype)?).map_err(port)?,
                reason: row.reason,
            },
            TimelineKind::TimeExtension => TimelineDetail::TimeExtension {
                minutes: need(row.minutes)?,
                reason: row.reason,
                session_slot_name: row.session_slot_name,
            },
            TimelineKind::DeviceRequest => TimelineDetail::DeviceRequest {
                kind: DeviceRequestKind::parse(&need(row.subtype)?).map_err(port)?,
                status: DeviceRequestStatus::parse(&need(row.request_status)?).map_err(port)?,
                device_label: row.device_label,
                previous_device_label: row.previous_device_label,
                reason: row.reason,
                decided_at: row.decided_at,
                used_at: row.used_at,
            },
        };
        Ok(Self {
            id: row.id,
            at: row.at,
            student,
            actor,
            detail,
        })
    }
}

impl ViolationReportStore for PgViolationReport {
    async fn timeline(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        query: &TimelineQuery,
    ) -> Result<Vec<TimelineEntry>, ViolationReportPortError> {
        // Tanpa cursor dimulai dari kunci terkecil, bukan `$n IS NULL OR …`, agar indeks per ujian
        // tetap menjadi batas bawah.
        let (at, id) = query
            .after
            .map_or((OffsetDateTime::UNIX_EPOCH, Uuid::nil()), |key| {
                (key.at, key.id)
            });
        let kinds: Vec<String> = query
            .kinds
            .iter()
            .map(|kind| kind.as_str().to_owned())
            .collect();
        let everyone = query.class.is_none() && query.student.is_none() && coverage.is_whole();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // `matched` hanya dijalankan bila ada saringan kelas atau siswa, atau cakupannya sebagian.
        // Tiap sumber dibatasi satu halaman, lalu isinya baru dibaca untuk baris halaman yang terpilih. Kolom wajib dibaca lewat
        // subquery, bukan `LEFT JOIN`: sqlx menebak nullability-nya dari rencana query, yang berbeda
        // di database kosong.
        let rows = sqlx::query_as!(
            Row,
            r#"WITH matched AS (
                   SELECT s.id AS student_id, s.session_slot_id, p.id AS participant_id,
                          p.id IS NOT NULL
                          OR (s.deleted_at IS NULL
                              AND (e.religion_filter IS NULL OR e.religion_filter = s.religion)
                              AND EXISTS (SELECT 1 FROM exam_classes ec
                                           WHERE ec.tenant_id = e.tenant_id AND ec.exam_id = e.id
                                             AND ec.class_id = s.class_id)) AS enrolled
                     FROM exams e
                     JOIN students s ON s.tenant_id = e.tenant_id
                     LEFT JOIN exam_participants p
                       ON p.tenant_id = e.tenant_id AND p.exam_id = e.id AND p.student_id = s.id
                    WHERE e.tenant_id = $1 AND e.id = $2
                      AND ($3::uuid IS NULL OR s.class_id = $3)
                      AND ($4::uuid IS NULL OR s.id = $4)
                      AND ($10 OR s.session_slot_id = ANY($11) OR s.room_id = ANY($12))
               ),
               staff AS (
                   SELECT u.id, COALESCE(sp.name, u.username) AS name
                     FROM users u
                     LEFT JOIN staff_profiles sp
                       ON sp.tenant_id = u.tenant_id AND sp.user_id = u.id
                    WHERE u.tenant_id = $1
               ),
               page AS (
                   SELECT kind, at, id,
                          COALESCE(student_id, (SELECT p.student_id FROM exam_participants p
                                                 WHERE p.tenant_id = $1 AND p.id = participant_id))
                              AS student_id
                     FROM (
                       (SELECT 'violation' AS kind, t.created_at AS at, t.id, t.participant_id,
                               NULL::uuid AS student_id
                          FROM exam_violations t
                         WHERE 'violation' = ANY($5::text[])
                           AND t.tenant_id = $1 AND t.exam_id = $2
                           AND t.created_at >= $6 AND (t.created_at, t.id) > ($6, $7::uuid)
                           AND ($9
                                OR t.participant_id IN (SELECT participant_id FROM matched))
                         ORDER BY t.created_at, t.id LIMIT $8)
                       UNION ALL
                       (SELECT 'focus_indicator', t.created_at, t.id, t.participant_id, NULL
                          FROM exam_focus_indicators t
                         WHERE 'focus_indicator' = ANY($5)
                           AND t.tenant_id = $1 AND t.exam_id = $2
                           AND t.created_at >= $6 AND (t.created_at, t.id) > ($6, $7)
                           AND ($9
                                OR t.participant_id IN (SELECT participant_id FROM matched))
                         ORDER BY t.created_at, t.id LIMIT $8)
                       UNION ALL
                       (SELECT 'warning', t.created_at, t.id, t.participant_id, NULL
                          FROM exam_warnings t
                         WHERE 'warning' = ANY($5)
                           AND t.tenant_id = $1 AND t.exam_id = $2
                           AND (t.created_at, t.id) > ($6, $7)
                           AND ($9
                                OR t.participant_id IN (SELECT participant_id FROM matched))
                         ORDER BY t.created_at, t.id LIMIT $8)
                       UNION ALL
                       (SELECT 'force_submit', t.created_at, t.id, t.participant_id, NULL
                          FROM exam_force_submits t
                         WHERE 'force_submit' = ANY($5)
                           AND t.tenant_id = $1 AND t.exam_id = $2
                           AND (t.created_at, t.id) > ($6, $7)
                           AND ($9
                                OR t.participant_id IN (SELECT participant_id FROM matched))
                         ORDER BY t.created_at, t.id LIMIT $8)
                       UNION ALL
                       (SELECT 'time_extension', t.created_at, t.id, t.participant_id, NULL
                          FROM exam_time_extensions t
                         WHERE 'time_extension' = ANY($5)
                           AND t.tenant_id = $1 AND t.exam_id = $2
                           AND (t.created_at, t.id) > ($6, $7)
                           AND ($9
                                OR t.participant_id IN (SELECT participant_id FROM matched)
                                OR t.session_slot_id IN (SELECT session_slot_id FROM matched
                                                          WHERE enrolled))
                         ORDER BY t.created_at, t.id LIMIT $8)
                       UNION ALL
                       (SELECT 'device_request', t.requested_at, t.id, NULL, t.student_id
                          FROM device_change_requests t
                         WHERE 'device_request' = ANY($5)
                           AND t.tenant_id = $1 AND t.exam_id = $2
                           AND (t.requested_at, t.id) > ($6, $7)
                           AND ($9
                                OR t.student_id IN (SELECT student_id FROM matched))
                         ORDER BY t.requested_at, t.id LIMIT $8)
                     ) events
                    ORDER BY at, id
                    LIMIT $8
               )
               SELECT page.kind AS "kind!", page.at AS "at!", page.id AS "id!",
                      page.student_id AS "student_id?",
                      (SELECT st.name FROM students st
                        WHERE st.tenant_id = $1 AND st.id = page.student_id) AS "student_name?",
                      (SELECT st.nisn FROM students st
                        WHERE st.tenant_id = $1 AND st.id = page.student_id) AS "nisn?",
                      (SELECT c.class_code FROM students st
                         JOIN classes c ON c.tenant_id = st.tenant_id AND c.id = st.class_id
                        WHERE st.tenant_id = $1 AND st.id = page.student_id) AS "class_code?",
                      COALESCE(fs.actor_type = 'system', false) AS "by_system!",
                      (SELECT name FROM staff
                        WHERE id = COALESCE(w.created_by, fs.actor_id, x.created_by, d.decided_by))
                          AS "actor_name?",
                      COALESCE(v.type, fi.type, fs.previous_status, d.kind) AS "subtype?",
                      COALESCE(v.occurred_at, fi.occurred_at) AS "occurred_at?",
                      v.unblocked_at AS "unblocked_at?",
                      (SELECT name FROM staff WHERE id = v.unblocked_by) AS "unblocked_by_name?",
                      v.resolved_at AS "resolved_at?",
                      (SELECT name FROM staff WHERE id = v.resolved_by) AS "resolved_by_name?",
                      (SELECT m.message FROM exam_warnings m
                        WHERE m.tenant_id = $1 AND m.id = w.id) AS "message?",
                      w.acknowledged_at AS "acknowledged_at?",
                      COALESCE(fs.reason, x.reason, d.reason) AS "reason?",
                      (SELECT m.minutes FROM exam_time_extensions m
                        WHERE m.tenant_id = $1 AND m.id = x.id) AS "minutes?",
                      (SELECT slot.name FROM exam_session_slots slot
                        WHERE slot.tenant_id = $1 AND slot.id = x.session_slot_id)
                          AS "session_slot_name?",
                      (SELECT r.status FROM device_change_requests r
                        WHERE r.tenant_id = $1 AND r.id = d.id) AS "request_status?",
                      d.device_label AS "device_label?",
                      d.previous_device_label AS "previous_device_label?",
                      d.decided_at AS "decided_at?", d.used_at AS "used_at?"
                 FROM page
                 LEFT JOIN exam_violations v
                   ON page.kind = 'violation' AND v.tenant_id = $1
                  AND v.created_at = page.at AND v.id = page.id
                 LEFT JOIN exam_focus_indicators fi
                   ON page.kind = 'focus_indicator' AND fi.tenant_id = $1
                  AND fi.created_at = page.at AND fi.id = page.id
                 LEFT JOIN exam_warnings w
                   ON page.kind = 'warning' AND w.tenant_id = $1 AND w.id = page.id
                 LEFT JOIN exam_force_submits fs
                   ON page.kind = 'force_submit' AND fs.tenant_id = $1 AND fs.id = page.id
                 LEFT JOIN exam_time_extensions x
                   ON page.kind = 'time_extension' AND x.tenant_id = $1 AND x.id = page.id
                 LEFT JOIN device_change_requests d
                   ON page.kind = 'device_request' AND d.tenant_id = $1 AND d.id = page.id
                ORDER BY page.at, page.id"#,
            tenant.as_uuid(),
            exam.as_uuid(),
            query.class.map(|id| id.as_uuid()),
            query.student.map(|id| id.as_uuid()),
            &kinds,
            at,
            id,
            i64::from(query.fetch),
            everyone,
            coverage.is_whole(),
            &coverage.session_slots(),
            &coverage.rooms()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter().map(TimelineEntry::try_from).collect()
    }
}
