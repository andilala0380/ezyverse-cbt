//! Job `assignment_expiry` (BE §12, Q-047): tiap 5 menit, menaikkan `authz_epoch` tenant yang punya
//! penugasan mulai atau berakhir, lalu mem-publish `authz_changed`.

use std::sync::Arc;

use application::authz::ExpireAssignments;
use application::ports::authz::AuthzEpochs;
use application::ports::jobs::ClaimedJob;
use application::ports::realtime::EventPublisher;
use time::OffsetDateTime;

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub const KIND: &str = "assignment_expiry";

pub struct AssignmentExpiryJob<S, P> {
    use_case: ExpireAssignments<S, P>,
}

impl<S: AuthzEpochs, P: EventPublisher> AssignmentExpiryJob<S, P> {
    pub fn new(store: S, publisher: P) -> Self {
        Self {
            use_case: ExpireAssignments::new(store, publisher),
        }
    }
}

impl<S, P> JobHandler for AssignmentExpiryJob<S, P>
where
    S: AuthzEpochs + 'static,
    P: EventPublisher + 'static,
{
    fn kind(&self) -> &'static str {
        KIND
    }

    fn run(self: Arc<Self>, _job: ClaimedJob) -> HandlerFuture {
        Box::pin(async move {
            let bumped = self
                .use_case
                .execute(OffsetDateTime::now_utc())
                .await
                .map_err(|error| error_chain(&error))?;
            tracing::info!(bumped, "penugasan kedaluwarsa diperiksa");
            Ok(())
        })
    }
}
