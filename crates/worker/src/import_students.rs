//! Job `import_students` (Q-115, Q-118): menyimpan baris berkas import siswa satu per satu dan
//! melaporkan progresnya. Dibuat API dengan `max_attempts = 1`, jadi tidak diulang otomatis; bila
//! worker mati di tengah, hook `abandoned` menandai job `failed` dan menghapus berkasnya.

use std::sync::Arc;

use application::ports::job_runs::TenantJobs;
use application::ports::jobs::{AbandonedJob, ClaimedJob};
use application::ports::realtime::EventPublisher;
use application::ports::sheets::SheetReader;
use application::ports::storage::ObjectStorage;
use application::ports::students::{CardCredentials, StudentStore};
use application::student_import::{JOB_KIND, RunStudentImport};
use domain::student_import::Column;

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub struct ImportStudentsJob<S, R, J, T, C, P> {
    use_case: RunStudentImport<S, R, J, T, C, P>,
}

impl<S, R, J, T, C, P> ImportStudentsJob<S, R, J, T, C, P> {
    pub fn new(use_case: RunStudentImport<S, R, J, T, C, P>) -> Self {
        Self { use_case }
    }
}

impl<S, R, J, T, C, P> JobHandler for ImportStudentsJob<S, R, J, T, C, P>
where
    S: ObjectStorage + 'static,
    R: SheetReader<Column> + 'static,
    J: TenantJobs + 'static,
    T: StudentStore + 'static,
    C: CardCredentials + 'static,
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
