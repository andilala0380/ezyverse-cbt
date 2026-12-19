//! Status job on-demand tenant (PRD 9 `GET /jobs/:id`; Q-115, Q-118, Q-120 opsi a). Hanya pembuat
//! job yang dapat membacanya; job milik pengguna lain, tenant lain, atau id yang bukan UUID dijawab
//! `404 not_found` yang sama, sehingga keberadaan job orang lain tidak terungkap.

use shared::error::AppError;
use uuid::Uuid;

use crate::ports::authz::Principal;
use crate::ports::job_runs::{JobRun, TenantJobs};

pub struct GetJobRun<J> {
    jobs: J,
}

impl<J: TenantJobs> GetJobRun<J> {
    pub fn new(jobs: J) -> Self {
        Self { jobs }
    }

    pub async fn execute(&self, who: &Principal, id: &str) -> Result<JobRun, AppError> {
        let not_found = || AppError::not_found("job");
        let id = Uuid::parse_str(id).map_err(|_| not_found())?;
        match self.jobs.get(who.tenant, id).await? {
            Some(run) if run.created_by == who.user => Ok(run),
            _ => Err(not_found()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use domain::identity::{SessionId, UserId};
    use domain::tenant::TenantId;
    use serde_json::Value;
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::job_runs::{
        IdempotentRequest, JobCounts, JobRowError, JobRunError, JobStatus, NewJobRun, Replay,
        StartOutcome,
    };

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const JOB: Uuid = Uuid::from_u128(10);
    const OWNER: UserId = UserId::from_uuid(Uuid::from_u128(20));

    /// Satu job milik [`OWNER`] di [`TENANT`].
    struct Jobs;

    fn unused() -> JobRunError {
        JobRunError::new("tidak dipakai")
    }

    impl TenantJobs for Jobs {
        async fn replay(&self, _: TenantId, _: &IdempotentRequest) -> Result<Replay, JobRunError> {
            Err(unused())
        }

        async fn start(
            &self,
            _: TenantId,
            _: &IdempotentRequest,
            _: &NewJobRun,
            _: &Value,
        ) -> Result<StartOutcome, JobRunError> {
            Err(unused())
        }

        async fn begin(&self, _: TenantId, _: Uuid) -> Result<Option<JobRun>, JobRunError> {
            Err(unused())
        }

        async fn record(
            &self,
            _: TenantId,
            _: Uuid,
            _: JobStatus,
            _: JobCounts,
            _: &[JobRowError],
        ) -> Result<(), JobRunError> {
            Err(unused())
        }

        async fn abandon(&self, _: TenantId, _: Uuid) -> Result<Option<JobRun>, JobRunError> {
            Err(unused())
        }

        async fn get(&self, tenant: TenantId, id: Uuid) -> Result<Option<JobRun>, JobRunError> {
            Ok((tenant == TENANT && id == JOB).then(|| JobRun {
                id,
                kind: "import_students".into(),
                created_by: OWNER,
                status: JobStatus::Running,
                total: 3,
                counts: JobCounts::default(),
                errors: Vec::new(),
                created_at: OffsetDateTime::UNIX_EPOCH,
                updated_at: OffsetDateTime::UNIX_EPOCH,
            }))
        }
    }

    fn who(tenant: TenantId, user: UserId) -> Principal {
        Principal {
            tenant,
            user,
            session: SessionId::from_uuid(Uuid::from_u128(30)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn is_not_found(result: Result<JobRun, AppError>) -> bool {
        matches!(result, Err(AppError::NotFound { entity: "job" }))
    }

    #[tokio::test]
    async fn hanya_pembuat_yang_melihat_job() {
        let get = GetJobRun::new(Jobs);
        let run = get
            .execute(&who(TENANT, OWNER), &JOB.to_string())
            .await
            .expect("pembuat");
        assert_eq!((run.id, run.total), (JOB, 3));

        let other = UserId::from_uuid(Uuid::from_u128(21));
        assert!(is_not_found(
            get.execute(&who(TENANT, other), &JOB.to_string()).await
        ));
        let tenant_b = TenantId::from_uuid(Uuid::from_u128(2));
        assert!(is_not_found(
            get.execute(&who(tenant_b, OWNER), &JOB.to_string()).await
        ));
        assert!(is_not_found(
            get.execute(&who(TENANT, OWNER), "bukan-uuid").await
        ));
        let unknown = Uuid::from_u128(11).to_string();
        assert!(is_not_found(
            get.execute(&who(TENANT, OWNER), &unknown).await
        ));
    }
}
