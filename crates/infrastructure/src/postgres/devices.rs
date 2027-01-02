//! Perangkat siswa saat login (PRD AUTH-04..06; BE §8.4; ADR-0021): perangkat sesi terakhir, ujian
//! yang mengunci atau menerima permintaan, dan `device_change_requests`. Semua fungsi berjalan di
//! transaksi login yang sudah mengunci baris pengguna.

use application::ports::identity::{
    LastDevice, LoginDevices, LoginExam, LoginStudent, NewDeviceRequest, PasswordStamp, PortError,
};
use domain::device::{DeviceRequest, DeviceRequestId, DeviceRequestStatus};
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use uuid::Uuid;

use super::TenantTx;

fn port(err: impl std::error::Error + Send + Sync + 'static) -> PortError {
    PortError::new(err)
}

/// Keadaan perangkat `user` yang login dari `device`; `password` dibaca bersama kunci barisnya.
pub(super) async fn login_devices(
    tx: &mut TenantTx<'_>,
    user: UserId,
    password: Option<PasswordStamp>,
    device: Option<&str>,
) -> Result<LoginDevices, PortError> {
    let last = sqlx::query!(
        r#"SELECT device_id AS "device_id!", device_label,
                  device_released_at IS NOT NULL AS "released!"
             FROM sessions
            WHERE tenant_id = $1 AND user_id = $2 AND device_id IS NOT NULL
            ORDER BY created_at DESC
            LIMIT 1"#,
        tx.tenant_id().as_uuid(),
        user.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?
    .filter(|row| !row.released)
    .map(|row| LastDevice {
        id: row.device_id,
        label: row.device_label,
    });
    let student = sqlx::query!(
        r#"SELECT s.id, s.name, c.class_code
             FROM students s
             JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id
            WHERE s.tenant_id = $1 AND s.user_id = $2 AND s.deleted_at IS NULL"#,
        tx.tenant_id().as_uuid(),
        user.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    let Some(row) = student else {
        return Ok(LoginDevices {
            password,
            last,
            student: None,
        });
    };
    let student = StudentId::from_uuid(row.id);
    let mut exam = login_exam(tx, student).await?;
    if let (Some(exam), Some(device)) = (&mut exam, device) {
        exam.request = latest_request(tx, exam.id, student, device).await?;
    }
    Ok(LoginDevices {
        password,
        last,
        student: Some(LoginStudent {
            id: student,
            name: row.name,
            class_name: row.class_code,
            exam,
        }),
    })
}

/// Ujian yang sedang dikerjakan `student`; bila tidak ada, ujian hari itu yang belum berakhir dan
/// paling awal (Q-157). "Hari itu" memakai zona waktu tenant. Siapa peserta sama dengan
/// `GET /student/exams` (Q-131).
pub(super) async fn login_exam(
    tx: &mut TenantTx<'_>,
    student: StudentId,
) -> Result<Option<LoginExam>, PortError> {
    let rows = sqlx::query!(
        r#"SELECT e.id, w.starts_at, w.ends_at, e.duration_minutes, e.late_cut,
                  exam_extension_minutes(e.tenant_id, e.id, s.session_slot_id, p.id)
                      AS "extension_minutes!",
                  p.id AS "participant_id?", COALESCE(p.status, 'terjadwal') AS "status!",
                  (w.starts_at AT TIME ZONE t.timezone)::date
                      <= (now() AT TIME ZONE t.timezone)::date AS "starts_by_today!",
                  now() AS "now!"
             FROM students s
             JOIN tenants t ON t.id = s.tenant_id
             JOIN exam_classes ec ON ec.tenant_id = s.tenant_id AND ec.class_id = s.class_id
             JOIN exams e ON e.tenant_id = ec.tenant_id AND e.id = ec.exam_id
             JOIN exam_session_windows w
               ON w.tenant_id = e.tenant_id AND w.exam_id = e.id
              AND w.session_slot_id = s.session_slot_id
             LEFT JOIN exam_participants p
               ON p.tenant_id = e.tenant_id AND p.exam_id = e.id AND p.student_id = s.id
            WHERE s.tenant_id = $1 AND s.id = $2 AND e.deleted_at IS NULL
              AND (e.religion_filter IS NULL OR e.religion_filter = s.religion)
              AND COALESCE(p.status, 'terjadwal') <> 'selesai'
            ORDER BY p.started_at DESC NULLS LAST, w.starts_at, e.id"#,
        tx.tenant_id().as_uuid(),
        student.as_uuid()
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let mut today = None;
    for row in rows {
        let time = ExamTime {
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            duration_minutes: row.duration_minutes,
            late_cut: row.late_cut,
            extension_minutes: u32::try_from(row.extension_minutes).map_err(port)?,
        };
        let status = ParticipantStatus::parse(&row.status).map_err(port)?;
        let in_progress = matches!(
            status,
            ParticipantStatus::Berlangsung | ParticipantStatus::Diblokir
        ) && time.accepts_submit(row.now);
        let exam = LoginExam {
            id: ExamId::from_uuid(row.id),
            participant: row.participant_id.map(ParticipantId::from_uuid),
            in_progress,
            request: None,
        };
        if in_progress {
            return Ok(Some(exam));
        }
        if row.starts_by_today
            && !time.is_over(row.now)
            && today
                .as_ref()
                .is_none_or(|(starts_at, _)| row.starts_at < *starts_at)
        {
            today = Some((row.starts_at, exam));
        }
    }
    Ok(today.map(|(_, exam)| exam))
}

async fn latest_request(
    tx: &mut TenantTx<'_>,
    exam: ExamId,
    student: StudentId,
    device: &str,
) -> Result<Option<DeviceRequest>, PortError> {
    let row = sqlx::query!(
        r#"SELECT id, status, COALESCE(expires_at <= now(), false) AS "expired!",
                  used_at IS NOT NULL AS "used!", reason
             FROM device_change_requests
            WHERE tenant_id = $1 AND exam_id = $2 AND student_id = $3 AND device_id = $4
            ORDER BY requested_at DESC
            LIMIT 1"#,
        tx.tenant_id().as_uuid(),
        exam.as_uuid(),
        student.as_uuid(),
        device
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    row.map(|row| {
        Ok(DeviceRequest {
            id: DeviceRequestId::from_uuid(row.id),
            status: DeviceRequestStatus::parse(&row.status).map_err(port)?,
            expired: row.expired,
            used: row.used,
            reason: row.reason,
        })
    })
    .transpose()
}

/// `clock_timestamp()`: urutan permintaan mengikuti kunci baris pengguna, bukan awal transaksi.
pub(super) async fn insert_request(
    tx: &mut TenantTx<'_>,
    request: &NewDeviceRequest,
) -> Result<(), PortError> {
    sqlx::query!(
        r#"INSERT INTO device_change_requests
               (tenant_id, id, exam_id, student_id, kind, device_id, device_label,
                previous_device_label, ip, requested_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::inet, clock_timestamp())"#,
        tx.tenant_id().as_uuid(),
        Uuid::now_v7(),
        request.exam.as_uuid(),
        request.student.as_uuid(),
        request.kind.as_str(),
        request.device_id,
        request.device_label,
        request.previous_device_label,
        request.ip.map(|ip| ip.to_string())
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    Ok(())
}

/// Menandai izin terpakai. Izin yang tidak lagi berlaku menggagalkan login.
pub(super) async fn use_request(
    tx: &mut TenantTx<'_>,
    id: DeviceRequestId,
) -> Result<(), PortError> {
    let used = sqlx::query!(
        r#"UPDATE device_change_requests SET used_at = clock_timestamp()
            WHERE tenant_id = $1 AND id = $2 AND status = 'approved' AND used_at IS NULL"#,
        tx.tenant_id().as_uuid(),
        id.as_uuid()
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    if used.rows_affected() == 1 {
        Ok(())
    } else {
        Err(PortError::new("izin perangkat sudah terpakai"))
    }
}

/// Melepas perangkat ujian `user` (AUTH-07): login berikutnya boleh dari perangkat mana pun.
pub(super) async fn release_device(tx: &mut TenantTx<'_>, user: UserId) -> Result<(), PortError> {
    sqlx::query!(
        r#"UPDATE sessions SET device_released_at = now()
            WHERE tenant_id = $1
              AND id = (SELECT id FROM sessions
                         WHERE tenant_id = $1 AND user_id = $2 AND device_id IS NOT NULL
                         ORDER BY created_at DESC LIMIT 1)"#,
        tx.tenant_id().as_uuid(),
        user.as_uuid()
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    Ok(())
}
