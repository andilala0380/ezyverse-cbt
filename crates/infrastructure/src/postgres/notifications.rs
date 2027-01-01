//! `notifications` dan `notification_reads` (PRD NTF-02, NTF-05, NTF-06; ADR-0032) lewat
//! [`TenantTx`](super::TenantTx).

use application::ports::authz::ExamRef;
use application::ports::identity::PortError;
use application::ports::notifications::{
    Inbox, NewNotification, Notification, NotificationInbox, NotificationQuery,
    NotificationRetention, Viewer, Visibility,
};
use domain::anticheat::ViolationKind;
use domain::authz::exam_coverage::ExamCoverage;
use domain::device::DeviceEventKind;
use domain::exam::{DRAFT_STATUS, ExamId};
use domain::identity::UserId;
use domain::notification::{Notice, NotificationId, RETENTION, UNREAD_CAP};
use domain::participant::ParticipantId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::PgTenantUnitOfWork;
use super::tenancy::live_tenants;

/// Baris yang dihapus per transaksi, agar kuncinya pendek.
const PURGE_BATCH: i64 = 1_000;

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PortError {
    PortError::new(err)
}

/// Kolom `kind` dan `data`.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
enum Stored {
    Violation {
        r#type: String,
        strikes: i64,
        strike_limit: i64,
        blocked: bool,
    },
    DeviceEvent {
        kind: String,
        device_label: Option<String>,
        previous_device_label: Option<String>,
    },
    SystemNotice(SystemNotice),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SystemNotice {
    AutoSubmit { count: u32 },
}

impl Stored {
    fn of(notice: &Notice) -> Self {
        match notice.clone() {
            Notice::Violation {
                kind,
                strikes,
                strike_limit,
                blocked,
            } => Self::Violation {
                r#type: kind.as_str().to_owned(),
                strikes,
                strike_limit,
                blocked,
            },
            Notice::Device {
                kind,
                device_label,
                previous_device_label,
            } => Self::DeviceEvent {
                kind: kind.as_str().to_owned(),
                device_label,
                previous_device_label,
            },
            Notice::AutoSubmitted { count } => {
                Self::SystemNotice(SystemNotice::AutoSubmit { count })
            }
        }
    }

    fn notice(self) -> Result<Notice, PortError> {
        Ok(match self {
            Self::Violation {
                r#type,
                strikes,
                strike_limit,
                blocked,
            } => Notice::Violation {
                kind: ViolationKind::parse(&r#type).map_err(port)?,
                strikes,
                strike_limit,
                blocked,
            },
            Self::DeviceEvent {
                kind,
                device_label,
                previous_device_label,
            } => Notice::Device {
                kind: DeviceEventKind::parse(&kind).map_err(port)?,
                device_label,
                previous_device_label,
            },
            Self::SystemNotice(SystemNotice::AutoSubmit { count }) => {
                Notice::AutoSubmitted { count }
            }
        })
    }
}

/// Menulis satu notifikasi dalam transaksi pemanggil.
pub(super) async fn insert(
    conn: &mut PgConnection,
    tenant: TenantId,
    new: &NewNotification,
) -> Result<(), PortError> {
    let stored = serde_json::to_value(Stored::of(&new.notice)).map_err(port)?;
    sqlx::query!(
        "INSERT INTO notifications (tenant_id, id, kind, exam_id, student_id, participant_id, data)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
        tenant.as_uuid(),
        Uuid::now_v7(),
        stored["kind"].as_str(),
        new.exam.map(|id| id.as_uuid()),
        new.student.map(|id| id.as_uuid()),
        new.participant.map(|id| id.as_uuid()),
        stored["data"],
    )
    .execute(conn)
    .await
    .map_err(port)?;
    Ok(())
}

/// Isi `NotificationLog::record`: transaksi sendiri, kegagalannya hanya dicatat.
pub(super) async fn record(uow: &PgTenantUnitOfWork, tenant: TenantId, new: &NewNotification) {
    let result = async {
        let mut tx = uow.begin(tenant).await.map_err(port)?;
        insert(tx.conn(), tenant, new).await?;
        tx.commit().await.map_err(port)
    }
    .await;
    if let Err(err) = result {
        tracing::error!(%tenant, error = ?err, "notifikasi staf tidak tersimpan");
    }
}

/// Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgNotifications {
    pool: PgPool,
    uow: PgTenantUnitOfWork,
}

impl PgNotifications {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool.clone()),
            pool,
        }
    }
}

/// [`Visibility`] sebagai parameter query; ujian dan bagiannya berpasangan menurut urutan.
#[derive(Default)]
struct Seen {
    whole: Vec<Uuid>,
    slot_exams: Vec<Uuid>,
    slots: Vec<Uuid>,
    room_exams: Vec<Uuid>,
    rooms: Vec<Uuid>,
}

impl Seen {
    fn of(visibility: &Visibility) -> Self {
        let mut seen = Self::default();
        for (exam, coverage) in &visibility.exams {
            let exam = exam.as_uuid();
            match coverage {
                ExamCoverage::Whole => seen.whole.push(exam),
                ExamCoverage::Parts {
                    session_slots,
                    rooms,
                } => {
                    for slot in session_slots {
                        seen.slot_exams.push(exam);
                        seen.slots.push(*slot);
                    }
                    for room in rooms {
                        seen.room_exams.push(exam);
                        seen.rooms.push(*room);
                    }
                }
            }
        }
        seen
    }
}

impl NotificationInbox for PgNotifications {
    async fn exams(&self, tenant: TenantId) -> Result<Vec<ExamRef>, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            "SELECT id, created_by, subject_id FROM exams
              WHERE tenant_id = $1 AND deleted_at IS NULL
                AND id IN (SELECT exam_id FROM notifications WHERE tenant_id = $1)",
            tenant.as_uuid(),
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows
            .into_iter()
            .map(|row| ExamRef {
                id: row.id,
                owner: UserId::from_uuid(row.created_by),
                status: DRAFT_STATUS.to_owned(),
                class_id: None,
                subject_id: Some(row.subject_id),
            })
            .collect())
    }

    async fn list(
        &self,
        tenant: TenantId,
        viewer: Viewer,
        visibility: &Visibility,
        query: NotificationQuery,
    ) -> Result<Inbox, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let staff = match viewer {
            Viewer::Impersonator => None,
            Viewer::Staff(user) => {
                let row = sqlx::query!(
                    "SELECT u.created_at,
                            (SELECT r.read_through FROM notification_reads r
                              WHERE r.tenant_id = u.tenant_id AND r.user_id = u.id) AS read_through
                       FROM users u
                      WHERE u.tenant_id = $1 AND u.id = $2",
                    tenant.as_uuid(),
                    user.as_uuid(),
                )
                .fetch_one(tx.conn())
                .await
                .map_err(port)?;
                Some((row.created_at, row.read_through.unwrap_or_default()))
            }
        };
        let since = staff.map(|(since, _)| since);
        let seen = Seen::of(visibility);
        // Subquery, bukan JOIN: ujian dan siswa boleh kosong menurut jenis notifikasinya.
        let rows = sqlx::query!(
            "SELECT n.id, n.created_at, n.kind, n.exam_id, n.student_id, n.participant_id, n.data,
                    (SELECT e.title FROM exams e
                      WHERE e.tenant_id = n.tenant_id AND e.id = n.exam_id) AS exam_title,
                    (SELECT s.name FROM students s
                      WHERE s.tenant_id = n.tenant_id AND s.id = n.student_id) AS student_name,
                    (SELECT c.class_code
                       FROM students s
                       JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id
                      WHERE s.tenant_id = n.tenant_id AND s.id = n.student_id) AS class_name
               FROM notifications n
              WHERE n.tenant_id = $1
                AND ($2::timestamptz IS NULL OR n.created_at >= $2)
                AND ($3::uuid IS NULL OR n.id < $3)
                AND (n.exam_id = ANY($5)
                     OR (n.exam_id IS NULL AND $6)
                     OR EXISTS (SELECT 1 FROM students s
                                 WHERE s.tenant_id = n.tenant_id AND s.id = n.student_id
                                   AND ((n.exam_id, s.session_slot_id) IN
                                            (SELECT * FROM unnest($7::uuid[], $8::uuid[]))
                                        OR (n.exam_id, s.room_id) IN
                                            (SELECT * FROM unnest($9::uuid[], $10::uuid[])))))
              ORDER BY n.id DESC
              LIMIT $4",
            tenant.as_uuid(),
            since,
            query.before.map(|id| id.as_uuid()),
            i64::from(query.fetch),
            &seen.whole,
            visibility.school,
            &seen.slot_exams,
            &seen.slots,
            &seen.room_exams,
            &seen.rooms,
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        let unread = match staff {
            None => 0,
            Some((since, read_through)) => sqlx::query_scalar!(
                r#"SELECT count(*) AS "count!"
                     FROM (SELECT 1 FROM notifications n
                            WHERE n.tenant_id = $1 AND n.created_at >= $2 AND n.id > $3
                              AND (n.exam_id = ANY($5)
                     OR (n.exam_id IS NULL AND $6)
                     OR EXISTS (SELECT 1 FROM students s
                                 WHERE s.tenant_id = n.tenant_id AND s.id = n.student_id
                                   AND ((n.exam_id, s.session_slot_id) IN
                                            (SELECT * FROM unnest($7::uuid[], $8::uuid[]))
                                        OR (n.exam_id, s.room_id) IN
                                            (SELECT * FROM unnest($9::uuid[], $10::uuid[])))))
                            LIMIT $4) unread"#,
                tenant.as_uuid(),
                since,
                read_through,
                i64::from(UNREAD_CAP),
                &seen.whole,
                visibility.school,
                &seen.slot_exams,
                &seen.slots,
                &seen.room_exams,
                &seen.rooms,
            )
            .fetch_one(tx.conn())
            .await
            .map_err(port)?,
        };
        tx.commit().await.map_err(port)?;
        let items = rows
            .into_iter()
            .map(|row| {
                let stored: Value = json!({ "kind": row.kind, "data": row.data });
                let stored: Stored = serde_json::from_value(stored).map_err(port)?;
                Ok(Notification {
                    id: NotificationId::from_uuid(row.id),
                    created_at: row.created_at,
                    read: staff.is_none_or(|(_, read_through)| row.id <= read_through),
                    exam: row.exam_id.map(ExamId::from_uuid),
                    exam_title: row.exam_title,
                    student: row.student_id.map(StudentId::from_uuid),
                    student_name: row.student_name,
                    class_name: row.class_name,
                    participant: row.participant_id.map(ParticipantId::from_uuid),
                    notice: stored.notice()?,
                })
            })
            .collect::<Result<_, PortError>>()?;
        Ok(Inbox {
            items,
            unread: u32::try_from(unread).map_err(port)?,
        })
    }

    async fn mark_read(
        &self,
        tenant: TenantId,
        user: UserId,
        up_to: NotificationId,
    ) -> Result<bool, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let done = sqlx::query!(
            "INSERT INTO notification_reads (tenant_id, user_id, read_through)
             SELECT n.tenant_id, $2, n.id
               FROM notifications n
              WHERE n.tenant_id = $1 AND n.id = $3
             ON CONFLICT (tenant_id, user_id) DO UPDATE
                SET read_through = GREATEST(notification_reads.read_through, EXCLUDED.read_through)",
            tenant.as_uuid(),
            user.as_uuid(),
            up_to.as_uuid(),
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(done.rows_affected() > 0)
    }
}

impl NotificationRetention for PgNotifications {
    async fn tenants(&self) -> Result<Vec<TenantId>, PortError> {
        live_tenants(&self.pool).await.map_err(port)
    }

    async fn purge(&self, tenant: TenantId) -> Result<u64, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let done = sqlx::query!(
            "DELETE FROM notifications
              WHERE tenant_id = $1
                AND id IN (SELECT id FROM notifications
                            WHERE tenant_id = $1
                              AND created_at < now() - make_interval(hours => $2)
                            ORDER BY created_at
                            LIMIT $3)",
            tenant.as_uuid(),
            i32::try_from(RETENTION.whole_hours()).map_err(port)?,
            PURGE_BATCH,
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(done.rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isi_tersimpan_seperti_adr_0032_dan_terbaca_kembali() {
        let cases = [
            (
                Notice::Violation {
                    kind: ViolationKind::TabHidden,
                    strikes: 5,
                    strike_limit: 5,
                    blocked: true,
                },
                json!({ "kind": "violation", "data": {
                    "type": "tab_hidden", "strikes": 5, "strike_limit": 5, "blocked": true,
                } }),
            ),
            (
                Notice::Device {
                    kind: DeviceEventKind::Switched,
                    device_label: Some("Chrome di Android".to_owned()),
                    previous_device_label: None,
                },
                json!({ "kind": "device_event", "data": {
                    "kind": "switched", "device_label": "Chrome di Android",
                    "previous_device_label": null,
                } }),
            ),
            (
                Notice::AutoSubmitted { count: 3 },
                json!({ "kind": "system_notice", "data": { "kind": "auto_submit", "count": 3 } }),
            ),
        ];
        for (notice, expected) in cases {
            let stored = serde_json::to_value(Stored::of(&notice)).unwrap();
            assert_eq!(stored, expected);
            let read: Stored = serde_json::from_value(stored).unwrap();
            assert_eq!(read.notice().unwrap(), notice);
        }
    }
}
