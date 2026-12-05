//! Job `partition_maintenance` (BE §10.4, §12; Q-045, Q-046): membuat partisi bulan berjalan dan
//! 3 bulan berikutnya. Retensi tidak dikerjakan di sini (`retention_purge`, Q-046).

use std::sync::Arc;

use application::ports::jobs::{ClaimedJob, PartitionMaintenance};

use crate::runner::{HandlerFuture, JobHandler, error_chain};

pub const KIND: &str = "partition_maintenance";

/// "Partisi 3 bulan ke depan" (BE §10.4).
pub const MONTHS_AHEAD: u32 = 3;

pub struct PartitionMaintenanceJob<P> {
    partitions: P,
}

impl<P> PartitionMaintenanceJob<P> {
    pub fn new(partitions: P) -> Self {
        Self { partitions }
    }
}

impl<P: PartitionMaintenance + 'static> JobHandler for PartitionMaintenanceJob<P> {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn run(self: Arc<Self>, _job: ClaimedJob) -> HandlerFuture {
        Box::pin(async move {
            let created = self
                .partitions
                .ensure_monthly_partitions(MONTHS_AHEAD)
                .await
                .map_err(|error| error_chain(&error))?;
            tracing::info!(created, "partisi bulanan diperiksa");
            Ok(())
        })
    }
}
