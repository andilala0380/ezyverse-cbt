//! Job `auto_submit_expired` (PRD PRC-10; BE §12; Q-171): tiap menit, satu job untuk semua tenant.

use std::sync::Arc;

use application::auto_submit::CollectExpired;
use application::ports::auto_submit::ExpiredExams;
use application::ports::jobs::ClaimedJob;
use application::ports::notifications::NotificationLog;
use application::ports::realtime::EventPublisher;

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub const KIND: &str = "auto_submit_expired";

pub struct AutoSubmitJob<S, P> {
    use_case: CollectExpired<S, P>,
}

impl<S: ExpiredExams + NotificationLog, P: EventPublisher> AutoSubmitJob<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self {
            use_case: CollectExpired::new(store, publisher),
        }
    }
}

impl<S, P> JobHandler for AutoSubmitJob<S, P>
where
    S: ExpiredExams + NotificationLog + 'static,
    P: EventPublisher + 'static,
{
    fn kind(&self) -> &'static str {
        KIND
    }

    fn run(self: Arc<Self>, _job: ClaimedJob) -> HandlerFuture {
        Box::pin(async move {
            let collected = self
                .use_case
                .execute()
                .await
                .map_err(|error| error_chain(&error))?;
            if collected > 0 {
                tracing::info!(collected, "ujian yang waktunya habis dikumpulkan otomatis");
            }
            Ok(())
        })
    }
}
