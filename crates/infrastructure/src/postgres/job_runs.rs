//! Kunci idempoten dan progres job on-demand tenant (`idempotency_keys`, `job_runs`; Q-115, Q-118)
//! lewat [`TenantTx`]. Baris `jobs` dibuat fungsi `enqueue_tenant_job` (SECURITY DEFINER) yang
//! mengambil tenant dari konteks transaksi, sehingga `ezcbt_app` tidak memegang hak atas `jobs`.

use application::ports::job_runs::{
    IdempotentRequest, JobCounts, JobRowError, JobRun, JobRunError, JobStatus, NewJobRun, Replay,
    StartOutcome, TenantJobs,
};
use domain::identity::UserId;
use domain::tenant::TenantId;
use serde_json::{Map, Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{PgTenantUnitOfWork, TenantTx};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> JobRunError {
    JobRunError::new(err)
}

fn to_i32(value: u32) -> Result<i32, JobRunError> {
    i32::try_from(value).map_err(port)
}

fn to_u32(value: i32) -> Result<u32, JobRunError> {
    u32::try_from(value).map_err(port)
}

fn error_json(error: &JobRowError) -> Value {
    let mut entry = Map::new();
    entry.insert("row".into(), json!(error.row));
    entry.insert("field".into(), json!(error.field));
    entry.insert("code".into(), json!(error.code));
    if let Some(constraint) = &error.constraint {
        entry.insert("constraint".into(), json!(constraint));
    }
    Value::Object(entry)
}

fn parse_error(entry: &Value) -> Result<JobRowError, JobRunError> {
    let text = |key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| port(format!("entri errors tanpa {key}")))
    };
    let row = entry
        .get("row")
        .and_then(Value::as_u64)
        .and_then(|row| u32::try_from(row).ok())
        .ok_or_else(|| port("entri errors tanpa row"))?;
    Ok(JobRowError {
        row,
        field: text("field")?,
        code: text("code")?,
        constraint: entry
            .get("constraint")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

struct JobRunRow {
    id: Uuid,
    kind: String,
    created_by: Uuid,
    status: String,
    total: i32,
    processed: i32,
    created: i32,
    updated: i32,
    failed: i32,
    errors: Value,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TryFrom<JobRunRow> for JobRun {
    type Error = JobRunError;

    fn try_from(row: JobRunRow) -> Result<Self, Self::Error> {
        let errors = match &row.errors {
            Value::Array(entries) => entries.iter().map(parse_error).collect::<Result<_, _>>()?,
            _ => return Err(port("job_runs.errors bukan array")),
        };
        Ok(Self {
            id: row.id,
            kind: row.kind,
            created_by: UserId::from_uuid(row.created_by),
            status: JobStatus::parse(&row.status)
                .ok_or_else(|| port(format!("status job tidak dikenal: {}", row.status)))?,
            total: to_u32(row.total)?,
            counts: JobCounts {
                processed: to_u32(row.processed)?,
                created: to_u32(row.created)?,
                updated: to_u32(row.updated)?,
                failed: to_u32(row.failed)?,
            },
            errors,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// Keadaan kunci yang belum kedaluwarsa dibandingkan dengan request ini.
async fn replay_in(
    tx: &mut TenantTx<'_>,
    request: &IdempotentRequest,
) -> Result<Replay, sqlx::Error> {
    let stored = sqlx::query!(
        "SELECT user_id, route, request_hash, response FROM idempotency_keys
          WHERE tenant_id = $1 AND key = $2 AND created_at > now() - interval '24 hours'",
        tx.tenant_id().as_uuid(),
        request.key
    )
    .fetch_optional(tx.conn())
    .await?;
    Ok(match stored {
        None => Replay::Fresh,
        Some(row)
            if row.user_id == request.user.as_uuid()
                && row.route == request.route
                && row.request_hash == request.request_hash =>
        {
            Replay::Same(row.response)
        }
        Some(_) => Replay::Conflict,
    })
}

#[derive(Clone)]
pub struct PgTenantJobs {
    uow: PgTenantUnitOfWork,
}

impl PgTenantJobs {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl TenantJobs for PgTenantJobs {
    async fn replay(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
    ) -> Result<Replay, JobRunError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let replay = replay_in(&mut tx, request).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(replay)
    }

    async fn start(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
        job: &NewJobRun,
        response: &Value,
    ) -> Result<StartOutcome, JobRunError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // Kunci yang sudah lewat 24 jam boleh dipakai lagi.
        sqlx::query!(
            "DELETE FROM idempotency_keys
              WHERE tenant_id = $1 AND key = $2 AND created_at <= now() - interval '24 hours'",
            tenant.as_uuid(),
            request.key
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        // Request kembar yang berjalan bersamaan menunggu di sini hingga yang pertama selesai.
        let inserted = sqlx::query_scalar!(
            "INSERT INTO idempotency_keys (tenant_id, key, user_id, route, request_hash, response)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (tenant_id, key) DO NOTHING
             RETURNING key",
            tenant.as_uuid(),
            request.key,
            request.user.as_uuid(),
            request.route,
            &request.request_hash[..],
            response
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        if inserted.is_none() {
            let replay = replay_in(&mut tx, request).await.map_err(port)?;
            tx.commit().await.map_err(port)?;
            return Ok(StartOutcome::Replayed(replay));
        }
        sqlx::query!(
            "INSERT INTO job_runs (tenant_id, id, kind, created_by, total)
             VALUES ($1, $2, $3, $4, $5)",
            tenant.as_uuid(),
            job.id,
            job.kind,
            job.created_by.as_uuid(),
            to_i32(job.total)?
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        sqlx::query_scalar!(
            r#"SELECT 1 AS "enqueued!" FROM enqueue_tenant_job($1, $2, $3)"#,
            job.id,
            job.kind,
            job.payload
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(StartOutcome::Started)
    }

    async fn begin(&self, tenant: TenantId, id: Uuid) -> Result<Option<JobRun>, JobRunError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query_as!(
            JobRunRow,
            "UPDATE job_runs SET status = 'running', updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND status = 'queued'
             RETURNING id, kind, created_by, status, total, processed, created, updated, failed,
                       errors, created_at, updated_at",
            tenant.as_uuid(),
            id
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        row.map(JobRun::try_from).transpose()
    }

    async fn record(
        &self,
        tenant: TenantId,
        id: Uuid,
        status: JobStatus,
        counts: JobCounts,
        new_errors: &[JobRowError],
    ) -> Result<(), JobRunError> {
        let errors = Value::Array(new_errors.iter().map(error_json).collect());
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        sqlx::query!(
            "UPDATE job_runs
                SET status = $3, processed = $4, created = $5, updated = $6, failed = $7,
                    errors = errors || $8::jsonb, updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND status IN ('queued', 'running')",
            tenant.as_uuid(),
            id,
            status.as_str(),
            to_i32(counts.processed)?,
            to_i32(counts.created)?,
            to_i32(counts.updated)?,
            to_i32(counts.failed)?,
            errors
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)
    }

    async fn get(&self, tenant: TenantId, id: Uuid) -> Result<Option<JobRun>, JobRunError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query_as!(
            JobRunRow,
            "SELECT id, kind, created_by, status, total, processed, created, updated, failed,
                    errors, created_at, updated_at
               FROM job_runs WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            id
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        row.map(JobRun::try_from).transpose()
    }

    async fn abandon(&self, tenant: TenantId, id: Uuid) -> Result<Option<JobRun>, JobRunError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query_as!(
            JobRunRow,
            "UPDATE job_runs SET status = 'failed', updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND status IN ('queued', 'running')
             RETURNING id, kind, created_by, status, total, processed, created, updated, failed,
                       errors, created_at, updated_at",
            tenant.as_uuid(),
            id
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        row.map(JobRun::try_from).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entri_galat_bolak_balik_json() {
        let errors = [
            JobRowError {
                row: 3,
                field: "kelas".into(),
                code: "invalid".into(),
                constraint: None,
            },
            JobRowError {
                row: 4,
                field: "username".into(),
                code: "constraint_violation".into(),
                constraint: Some("ssd_student_staff".into()),
            },
        ];
        let json: Vec<Value> = errors.iter().map(error_json).collect();
        assert_eq!(
            json[0],
            json!({"row": 3, "field": "kelas", "code": "invalid"})
        );
        let back: Vec<JobRowError> = json.iter().map(|e| parse_error(e).unwrap()).collect();
        assert_eq!(back, errors);
    }
}
