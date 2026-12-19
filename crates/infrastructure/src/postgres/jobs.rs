//! Antrean job lewat role `ezcbt_worker` (BE §5.1, §12). Setiap perintah berdiri sendiri atau
//! dalam satu transaksi pendek, sehingga aman dengan PgBouncer mode transaksi (ADR-0005).

use std::time::Duration;

use application::ports::jobs::{
    AbandonedJob, ClaimedJob, DueSchedule, ExpiredLeases, FailOutcome, FiredSchedule, JobQueue,
    JobQueueError, NewJob, PartitionMaintenance, SchedulePlanner,
};
use domain::tenant::TenantId;
use sqlx::PgPool;
use uuid::Uuid;

/// Implementasi [`JobQueue`]. Pool harus terhubung sebagai `ezcbt_worker`.
#[derive(Clone)]
pub struct PgJobQueue {
    pool: PgPool,
}

impl PgJobQueue {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn internal(err: impl std::error::Error + Send + Sync + 'static) -> JobQueueError {
    JobQueueError(Box::new(err))
}

impl JobQueue for PgJobQueue {
    async fn enqueue(&self, job: NewJob) -> Result<bool, JobQueueError> {
        let done = sqlx::query!(
            "INSERT INTO jobs (id, tenant_id, kind, payload, dedupe_key, run_at)
             VALUES ($1, $2, $3, $4, $5, coalesce($6::timestamptz, now()))
             ON CONFLICT (dedupe_key) DO NOTHING",
            job.id,
            job.tenant_id.map(|t| t.as_uuid()),
            job.kind,
            job.payload,
            job.dedupe_key,
            job.run_at,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(done.rows_affected() == 1)
    }

    async fn claim(
        &self,
        worker: &str,
        kinds: &[String],
        limit: u32,
        lease: Duration,
    ) -> Result<Vec<ClaimedJob>, JobQueueError> {
        let rows = sqlx::query!(
            "WITH picked AS (
                 SELECT id FROM jobs
                 WHERE status = 'queued' AND run_at <= now() AND kind = ANY($3::text[])
                 ORDER BY run_at
                 LIMIT $4
                 FOR UPDATE SKIP LOCKED
             )
             UPDATE jobs AS j
             SET status = 'running',
                 attempts = j.attempts + 1,
                 locked_by = $1,
                 locked_until = now() + make_interval(secs => $2::float8)
             FROM picked
             WHERE j.id = picked.id
             RETURNING j.id, j.tenant_id, j.kind, j.payload, j.attempts, j.max_attempts",
            worker,
            lease.as_secs_f64(),
            kinds,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        Ok(rows
            .into_iter()
            .map(|r| ClaimedJob {
                id: r.id,
                tenant_id: r.tenant_id.map(TenantId::from_uuid),
                kind: r.kind,
                payload: r.payload,
                attempts: r.attempts,
                max_attempts: r.max_attempts,
            })
            .collect())
    }

    async fn extend_lease(
        &self,
        id: Uuid,
        worker: &str,
        lease: Duration,
    ) -> Result<bool, JobQueueError> {
        let done = sqlx::query!(
            "UPDATE jobs SET locked_until = now() + make_interval(secs => $3::float8)
             WHERE id = $1 AND locked_by = $2 AND status = 'running'",
            id,
            worker,
            lease.as_secs_f64(),
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(done.rows_affected() == 1)
    }

    async fn complete(&self, id: Uuid, worker: &str) -> Result<bool, JobQueueError> {
        let done = sqlx::query!(
            "UPDATE jobs
             SET status = 'succeeded', locked_by = NULL, locked_until = NULL, last_error = NULL
             WHERE id = $1 AND locked_by = $2 AND status = 'running'",
            id,
            worker,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(done.rows_affected() == 1)
    }

    async fn fail(
        &self,
        id: Uuid,
        worker: &str,
        error: &str,
        retry_after: Duration,
    ) -> Result<FailOutcome, JobQueueError> {
        let row = sqlx::query!(
            "UPDATE jobs
             SET status = CASE WHEN attempts >= max_attempts THEN 'failed' ELSE 'queued' END,
                 run_at = CASE WHEN attempts >= max_attempts THEN run_at
                               ELSE now() + make_interval(secs => $4::float8) END,
                 locked_by = NULL,
                 locked_until = NULL,
                 last_error = $3
             WHERE id = $1 AND locked_by = $2 AND status = 'running'
             RETURNING status, run_at",
            id,
            worker,
            error,
            retry_after.as_secs_f64(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        Ok(match row {
            None => FailOutcome::LeaseLost,
            Some(r) if r.status == "failed" => FailOutcome::Failed,
            Some(r) => FailOutcome::Retrying { run_at: r.run_at },
        })
    }

    async fn requeue_expired(&self) -> Result<ExpiredLeases, JobQueueError> {
        let rows = sqlx::query!(
            "UPDATE jobs
             SET status = CASE WHEN attempts >= max_attempts THEN 'failed' ELSE 'queued' END,
                 locked_by = NULL,
                 locked_until = NULL,
                 last_error = 'lease habis sebelum job selesai'
             WHERE status = 'running' AND locked_until < now()
             RETURNING id, tenant_id, kind, status",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        let mut report = ExpiredLeases::default();
        for row in rows {
            if row.status == "failed" {
                report.failed.push(AbandonedJob {
                    id: row.id,
                    tenant_id: row.tenant_id.map(TenantId::from_uuid),
                    kind: row.kind,
                });
            } else {
                report.requeued += 1;
            }
        }
        Ok(report)
    }

    async fn fire_due_schedules(
        &self,
        planner: &SchedulePlanner,
    ) -> Result<Vec<FiredSchedule>, JobQueueError> {
        let mut tx = self.pool.begin().await.map_err(internal)?;
        let due = sqlx::query!(
            r#"SELECT kind, tenant_id, cron, next_run_at, now() AS "now!"
               FROM job_schedules
               WHERE enabled AND next_run_at <= now()
               ORDER BY next_run_at
               FOR UPDATE SKIP LOCKED"#,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(internal)?;

        let mut fired = Vec::new();
        for row in due {
            let schedule = DueSchedule {
                kind: row.kind,
                tenant_id: row.tenant_id.map(TenantId::from_uuid),
                cron: row.cron,
                due_at: row.next_run_at,
                now: row.now,
            };
            let Some(run) = planner(&schedule) else {
                continue;
            };
            let inserted = sqlx::query!(
                "INSERT INTO jobs (id, tenant_id, kind, dedupe_key, run_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (dedupe_key) DO NOTHING",
                Uuid::now_v7(),
                row.tenant_id,
                schedule.kind,
                run.dedupe_key,
                schedule.due_at,
            )
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
            sqlx::query!(
                "UPDATE job_schedules SET next_run_at = $3
                 WHERE kind = $1 AND tenant_id IS NOT DISTINCT FROM $2",
                schedule.kind,
                row.tenant_id,
                run.next_run_at,
            )
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
            fired.push(FiredSchedule {
                kind: schedule.kind,
                tenant_id: schedule.tenant_id,
                dedupe_key: run.dedupe_key,
                created: inserted.rows_affected() == 1,
            });
        }
        tx.commit().await.map_err(internal)?;
        Ok(fired)
    }

    async fn lag_seconds(&self) -> Result<Vec<(String, f64)>, JobQueueError> {
        let rows = sqlx::query!(
            r#"SELECT kind, EXTRACT(EPOCH FROM now() - min(run_at))::float8 AS "lag!"
               FROM jobs
               WHERE status = 'queued' AND run_at <= now()
               GROUP BY kind"#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        Ok(rows.into_iter().map(|r| (r.kind, r.lag)).collect())
    }
}

/// Implementasi [`PartitionMaintenance`] lewat fungsi `ensure_monthly_partitions` (migrasi 0004,
/// Q-045). Pool harus terhubung sebagai `ezcbt_worker`.
#[derive(Clone)]
pub struct PgPartitionMaintenance {
    pool: PgPool,
}

impl PgPartitionMaintenance {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("jumlah bulan {0} di luar jangkauan")]
struct MonthsOutOfRange(u32);

impl PartitionMaintenance for PgPartitionMaintenance {
    async fn ensure_monthly_partitions(&self, months_ahead: u32) -> Result<u32, JobQueueError> {
        let months =
            i32::try_from(months_ahead).map_err(|_| internal(MonthsOutOfRange(months_ahead)))?;
        let created = sqlx::query_scalar!(
            r#"SELECT ensure_monthly_partitions($1) AS "created!""#,
            months,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)?;
        // Fungsi tidak pernah mengembalikan nilai negatif.
        Ok(u32::try_from(created).unwrap_or(0))
    }
}
