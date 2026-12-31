//! Job `retention_purge` (BE §12; Q-046, Q-173): tiap hari menghapus data yang lewat masa
//! simpannya. Baru notifikasi staf (ADR-0032); tabel lain menunggu tugasnya sendiri.

use std::sync::Arc;

use application::notifications::PurgeNotifications;
use application::ports::jobs::ClaimedJob;
use application::ports::notifications::NotificationRetention;

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub const KIND: &str = "retention_purge";

pub struct RetentionPurgeJob<N> {
    notifications: PurgeNotifications<N>,
}

impl<N: NotificationRetention> RetentionPurgeJob<N> {
    pub fn new(notifications: N) -> Self {
        Self {
            notifications: PurgeNotifications::new(notifications),
        }
    }
}

impl<N: NotificationRetention + 'static> JobHandler for RetentionPurgeJob<N> {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn run(self: Arc<Self>, _job: ClaimedJob) -> HandlerFuture {
        Box::pin(async move {
            let notifications = self
                .notifications
                .execute()
                .await
                .map_err(|error| error_chain(&error))?;
            tracing::info!(notifications, "data yang lewat masa simpan dihapus");
            Ok(())
        })
    }
}
