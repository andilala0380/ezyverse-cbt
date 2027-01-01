//! Permintaan perangkat di sisi pengawas (PRD PRC-09, AUTH-04..07; Q-158 opsi a, ADR-0022) lewat
//! [`TenantTx`](super::TenantTx). Pembuatan dan pemakaiannya saat login ada di `devices.rs`.

use std::collections::{BTreeSet, HashMap};

use application::ports::audit::AuditEntry;
use application::ports::authz::UserExamRef;
use application::ports::devices::{
    DecideOutcome, Decided, Decision, DevicePortError, DeviceRequestQuery, DeviceRequestRow,
    DeviceRequestStore, StudentAccount,
};
use application::ports::job_runs::{IdempotentRequest, Replay};
use domain::authz::exam_coverage::ExamCoverage;
use domain::device::{
    APPROVAL_VALIDITY, DecisionSkip, DeviceRequestId, DeviceRequestKind, DeviceRequestStatus,
    decidable, is_stale,
};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::master::ClassId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::devices::login_exam;
use super::{PgTenantUnitOfWork, idempotency};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> DevicePortError {
    DevicePortError::new(err)
}

/// `device_change_requests` dan akun siswa bagi pengawas.
#[derive(Clone)]
pub struct PgDeviceRequests {
    uow: PgTenantUnitOfWork,
}

impl PgDeviceRequests {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

/// Hasil keputusan untuk `idempotency_keys.response`.
fn decided_json(decided: &Decided) -> Value {
    json!({
        "processed": decided.processed.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "skipped": decided
            .skipped
            .iter()
            .map(|(id, reason)| json!({ "id": id.to_string(), "reason": reason.as_str() }))
            .collect::<Vec<_>>(),
    })
}

fn stored_decided(response: &Value) -> Result<Decided, DevicePortError> {
    let broken = || port("jawaban idempoten keputusan perangkat rusak");
    let id = |value: &Value| {
        value
            .as_str()
            .and_then(|text| Uuid::parse_str(text).ok())
            .map(DeviceRequestId::from_uuid)
            .ok_or_else(broken)
    };
    let list = |key: &str| response[key].as_array().ok_or_else(broken);
    Ok(Decided {
        processed: list("processed")?
            .iter()
            .map(id)
            .collect::<Result<_, _>>()?,
        skipped: list("skipped")?
            .iter()
            .map(|entry| {
                let reason = entry["reason"].as_str().ok_or_else(broken)?;
                Ok((
                    id(&entry["id"])?,
                    DecisionSkip::parse(reason).map_err(port)?,
                ))
            })
            .collect::<Result<_, DevicePortError>>()?,
    })
}

impl DeviceRequestStore for PgDeviceRequests {
    async fn list(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        query: &DeviceRequestQuery,
    ) -> Result<Vec<DeviceRequestRow>, DevicePortError> {
        let after = query.after;
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            r#"SELECT r.id, r.kind, r.status, r.student_id, s.name AS student_name, s.nisn,
                      c.class_code, r.device_label, r.previous_device_label,
                      host(r.ip) AS ip, r.requested_at, r.decided_at,
                      (SELECT COALESCE(p.name, u.username)
                         FROM users u
                         LEFT JOIN staff_profiles p
                           ON p.tenant_id = u.tenant_id AND p.user_id = u.id
                        WHERE u.tenant_id = r.tenant_id AND u.id = r.decided_by) AS decided_by_name,
                      r.reason, r.expires_at, r.used_at, now() AS "now!"
                 FROM device_change_requests r
                 JOIN students s ON s.tenant_id = r.tenant_id AND s.id = r.student_id
                 JOIN classes c ON c.tenant_id = s.tenant_id AND c.id = s.class_id
                WHERE r.tenant_id = $1 AND r.exam_id = $2
                  AND ($3::boolean IS NULL
                       OR (r.status <> 'pending', r.requested_at, r.id)
                          > ($3, $4::timestamptz, $5::uuid))
                  AND ($7 OR s.session_slot_id = ANY($8) OR s.room_id = ANY($9))
                ORDER BY r.status <> 'pending', r.requested_at, r.id
                LIMIT $6"#,
            tenant.as_uuid(),
            exam.as_uuid(),
            after.map(|key| key.decided),
            after.map(|key| key.requested_at),
            after.map(|key| key.id.as_uuid()),
            i64::from(query.fetch),
            coverage.is_whole(),
            &coverage.session_slots(),
            &coverage.rooms()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter()
            .map(|row| {
                let status = DeviceRequestStatus::parse(&row.status).map_err(port)?;
                Ok(DeviceRequestRow {
                    id: DeviceRequestId::from_uuid(row.id),
                    kind: DeviceRequestKind::parse(&row.kind).map_err(port)?,
                    status,
                    student: StudentId::from_uuid(row.student_id),
                    student_name: row.student_name,
                    nisn: row.nisn,
                    class_name: row.class_code,
                    device_label: row.device_label,
                    previous_device_label: row.previous_device_label,
                    ip: row.ip,
                    requested_at: row.requested_at,
                    stale: is_stale(status, row.requested_at, row.now),
                    decided_at: row.decided_at,
                    decided_by_name: row.decided_by_name,
                    reason: row.reason,
                    expires_at: row.expires_at,
                    used_at: row.used_at,
                })
            })
            .collect()
    }

    async fn decide(
        &self,
        tenant: TenantId,
        decision: &Decision,
        coverage: &ExamCoverage,
        request: &IdempotentRequest,
        audit: &AuditEntry,
    ) -> Result<DecideOutcome, DevicePortError> {
        let ids: Vec<Uuid> = decision
            .requests
            .iter()
            .map(DeviceRequestId::as_uuid)
            .collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // Keputusan lain atas permintaan yang sama menunggu di sini. Urut ID agar dua aksi massal
        // tidak saling mengunci.
        let locked = sqlx::query!(
            r#"SELECT r.id, r.student_id, r.status, r.requested_at, clock_timestamp() AS "now!"
                 FROM device_change_requests r
                 JOIN students s ON s.tenant_id = r.tenant_id AND s.id = r.student_id
                WHERE r.tenant_id = $1 AND r.exam_id = $2 AND r.id = ANY($3)
                  AND ($4 OR s.session_slot_id = ANY($5) OR s.room_id = ANY($6))
                ORDER BY r.id
                  FOR UPDATE OF r"#,
            tenant.as_uuid(),
            decision.exam.as_uuid(),
            &ids,
            coverage.is_whole(),
            &coverage.session_slots(),
            &coverage.rooms()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        // Dibaca sesudah penguncian: kiriman kembar yang bersamaan melihat jawaban yang pertama.
        match idempotency::replay(&mut tx, request).await.map_err(port)? {
            Replay::Same(response) => {
                return Ok(DecideOutcome::Replayed(stored_decided(&response)?));
            }
            Replay::Conflict => return Ok(DecideOutcome::KeyConflict),
            Replay::Fresh => {}
        }

        let alone = decision.requests.len() == 1;
        let mut verdicts = HashMap::with_capacity(locked.len());
        let mut students = BTreeSet::new();
        for row in locked {
            let status = DeviceRequestStatus::parse(&row.status).map_err(port)?;
            let verdict = decidable(status, row.requested_at, row.now, decision.approve, alone);
            if verdict.is_ok() {
                students.insert(row.student_id);
            }
            verdicts.insert(row.id, verdict);
        }
        let mut decided = Decided::default();
        for id in &decision.requests {
            match verdicts.get(&id.as_uuid()) {
                Some(Ok(())) => decided.processed.push(*id),
                Some(Err(reason)) => decided.skipped.push((*id, *reason)),
                None => decided.skipped.push((*id, DecisionSkip::NotFound)),
            }
        }

        if !decided.processed.is_empty() {
            let processed: Vec<Uuid> = decided
                .processed
                .iter()
                .map(DeviceRequestId::as_uuid)
                .collect();
            let status = if decision.approve {
                DeviceRequestStatus::Approved
            } else {
                DeviceRequestStatus::Rejected
            };
            let valid_secs = decision.approve.then(|| APPROVAL_VALIDITY.as_seconds_f64());
            let updated = sqlx::query!(
                r#"UPDATE device_change_requests r
                      SET status = $3, decided_by = $4, decided_at = t.at, reason = $5,
                          expires_at = t.at + make_interval(secs => $6)
                     FROM (SELECT clock_timestamp() AS at) t
                    WHERE r.tenant_id = $1 AND r.id = ANY($2)"#,
                tenant.as_uuid(),
                &processed,
                status.as_str(),
                request.user.as_uuid(),
                decision.reason.as_deref(),
                valid_secs
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
            if usize::try_from(updated.rows_affected()).ok() != Some(processed.len()) {
                return Err(port("permintaan perangkat berubah selama dikunci"));
            }
            let mut entry = audit.clone();
            let ids: Vec<String> = processed.iter().map(Uuid::to_string).collect();
            entry.details.insert("request_ids".to_owned(), json!(ids));
            insert_audit_entry(&mut tx, &entry).await.map_err(port)?;
        }

        if !idempotency::claim(&mut tx, request, &decided_json(&decided))
            .await
            .map_err(port)?
        {
            // Kunci yang sama baru saja dipakai kiriman lain; transaksi ini dibatalkan.
            return match idempotency::replay(&mut tx, request).await.map_err(port)? {
                Replay::Same(response) => Ok(DecideOutcome::Replayed(stored_decided(&response)?)),
                Replay::Conflict | Replay::Fresh => Ok(DecideOutcome::KeyConflict),
            };
        }
        tx.commit().await.map_err(port)?;
        Ok(DecideOutcome::Decided {
            decided,
            students: students.into_iter().map(StudentId::from_uuid).collect(),
        })
    }

    async fn student_account(
        &self,
        tenant: TenantId,
        student: StudentId,
    ) -> Result<Option<StudentAccount>, DevicePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query!(
            "SELECT user_id, class_id, session_slot_id, room_id FROM students
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            tenant.as_uuid(),
            student.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let exam = login_exam(&mut tx, student).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(Some(StudentAccount {
            user: UserId::from_uuid(row.user_id),
            class: ClassId::from_uuid(row.class_id),
            exam: exam.map(|exam| UserExamRef {
                id: exam.id.as_uuid(),
                session_slot_id: row.session_slot_id,
                room_id: row.room_id,
            }),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jawaban_idempoten_terbaca_kembali() {
        let id = |n| DeviceRequestId::from_uuid(Uuid::from_u128(n));
        let decided = Decided {
            processed: vec![id(1), id(2)],
            skipped: vec![
                (id(3), DecisionSkip::Stale),
                (id(4), DecisionSkip::NotFound),
            ],
        };
        assert_eq!(
            stored_decided(&decided_json(&decided)).expect("terbaca"),
            decided
        );
        assert!(stored_decided(&json!({ "processed": [] })).is_err());
    }
}
