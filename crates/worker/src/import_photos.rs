//! Job `import_photos_zip` (PRD MST-03; Q-121): memasang foto siswa dari ZIP yang diunggah API dan
//! melaporkan progresnya. Dibuat dengan `max_attempts = 1`, jadi tidak diulang otomatis; bila worker
//! mati di tengah, hook `abandoned` menandai job `failed` dan menghapus ZIP-nya.

use std::sync::Arc;

use application::photo_import::{JOB_KIND, RunPhotoImport};
use application::ports::archive::ArchiveReader;
use application::ports::job_runs::TenantJobs;
use application::ports::jobs::{AbandonedJob, ClaimedJob};
use application::ports::realtime::EventPublisher;
use application::ports::storage::ObjectStorage;
use application::ports::students::StudentPhotos;

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub struct ImportPhotosJob<S, Z, J, T, P> {
    use_case: RunPhotoImport<S, Z, J, T, P>,
}

impl<S, Z, J, T, P> ImportPhotosJob<S, Z, J, T, P> {
    pub fn new(use_case: RunPhotoImport<S, Z, J, T, P>) -> Self {
        Self { use_case }
    }
}

impl<S, Z, J, T, P> JobHandler for ImportPhotosJob<S, Z, J, T, P>
where
    S: ObjectStorage + 'static,
    Z: ArchiveReader + 'static,
    Z::Archive: 'static,
    J: TenantJobs + 'static,
    T: StudentPhotos + 'static,
    P: EventPublisher + 'static,
{
    fn kind(&self) -> &'static str {
        JOB_KIND
    }

    fn run(self: Arc<Self>, job: ClaimedJob) -> HandlerFuture {
        Box::pin(async move {
            self.use_case
                .run(job.tenant_id, job.id)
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
