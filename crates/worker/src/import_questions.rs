//! Job `import_questions` (PRD QB-09; Q-136 opsi a): memvalidasi ulang soal import dan menyimpannya
//! dalam satu transaksi dengan kunci paket, lalu melaporkan hasilnya. Dibuat API dengan
//! `max_attempts = 1`, jadi tidak diulang otomatis; bila worker mati di tengah, hook `abandoned`
//! menandai job `failed` dan menghapus berkasnya. Transaksi yang terputus tidak menyimpan apa pun.

use std::sync::Arc;

use application::ports::job_runs::TenantJobs;
use application::ports::jobs::{AbandonedJob, ClaimedJob};
use application::ports::questions::QuestionStore;
use application::ports::realtime::EventPublisher;
use application::ports::storage::ObjectStorage;
use application::question_bank::import::{JOB_KIND, RunQuestionImport};

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub struct ImportQuestionsJob<S, Q, J, P> {
    use_case: RunQuestionImport<S, Q, J, P>,
}

impl<S, Q, J, P> ImportQuestionsJob<S, Q, J, P> {
    pub fn new(use_case: RunQuestionImport<S, Q, J, P>) -> Self {
        Self { use_case }
    }
}

impl<S, Q, J, P> JobHandler for ImportQuestionsJob<S, Q, J, P>
where
    S: ObjectStorage + 'static,
    Q: QuestionStore + 'static,
    J: TenantJobs + 'static,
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
