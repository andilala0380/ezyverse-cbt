//! Job `import_staff` (Q-118, Q-143): menyimpan baris berkas import guru dan staf satu per satu dan
//! melaporkan progresnya. Dibuat API dengan `max_attempts = 1`, jadi tidak diulang otomatis; bila
//! worker mati di tengah, hook `abandoned` menandai job `failed` dan menghapus berkasnya.

use std::sync::Arc;

use application::ports::identity::RevocationCache;
use application::ports::job_runs::TenantJobs;
use application::ports::jobs::{AbandonedJob, ClaimedJob};
use application::ports::platform::Passwords;
use application::ports::realtime::EventPublisher;
use application::ports::sheets::SheetReader;
use application::ports::staff::StaffStore;
use application::ports::storage::ObjectStorage;
use application::staff_import::{JOB_KIND, RunStaffImport};
use domain::staff_import::Column;

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub struct ImportStaffJob<S, R, J, T, H, V, P> {
    use_case: RunStaffImport<S, R, J, T, H, V, P>,
}

impl<S, R, J, T, H, V, P> ImportStaffJob<S, R, J, T, H, V, P> {
    pub fn new(use_case: RunStaffImport<S, R, J, T, H, V, P>) -> Self {
        Self { use_case }
    }
}

impl<S, R, J, T, H, V, P> JobHandler for ImportStaffJob<S, R, J, T, H, V, P>
where
    S: ObjectStorage + 'static,
    R: SheetReader<Column> + 'static,
    J: TenantJobs + 'static,
    T: StaffStore + 'static,
    H: Passwords + 'static,
    V: RevocationCache + 'static,
    P: EventPublisher + 'static,
{
    fn kind(&self) -> &'static str {
        JOB_KIND
    }

    fn run(self: Arc<Self>, job: ClaimedJob) -> HandlerFuture {
        Box::pin(async move {
            self.use_case
                .run(job.tenant_id, job.id, &job.payload)
                .await
                .map_err(|error| error_chain(&error))
        })
    }

    fn abandoned(self: Arc<Self>, job: AbandonedJob) -> HandlerFuture {
        Box::pin(async move {
            self.use_case
                .abandon(job.tenant_id, job.id)
                .await
                .map_err(|error| error_chain(&error))
        })
    }
}
