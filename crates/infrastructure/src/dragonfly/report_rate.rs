//! Rate limit laporan anti-cheat per peserta `t:{tid}:rl:violation:{participant}` (PRD AC-06;
//! BE §8.5; Q-134). Laporan pertama membuka jendela [`REPORT_RATE_WINDOW`]; laporan sesudah
//! ke-[`REPORT_RATE_LIMIT`] dalam jendela itu ditolak sampai jendela habis. Galat Dragonfly
//! diteruskan; pemanggil yang memutuskan melewatinya (gagal terbuka).

use std::time::Duration;

use application::ports::identity::PortError;
use application::ports::student_exams::ReportRateLimiter;
use domain::anticheat::{REPORT_RATE_LIMIT, REPORT_RATE_WINDOW};
use domain::participant::ParticipantId;
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::{ClientLike, KeysInterface};
use fred::types::{Expiration, SetOptions};

use super::{fail_fast, seconds};

#[derive(Clone)]
pub struct DragonflyReportRateLimiter {
    client: Client,
}

impl DragonflyReportRateLimiter {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    fn key(tenant: TenantId, participant: ParticipantId) -> String {
        format!("t:{tenant}:rl:violation:{participant}")
    }
}

impl ReportRateLimiter for DragonflyReportRateLimiter {
    async fn hit(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> Result<Option<Duration>, PortError> {
        let key = Self::key(tenant, participant);
        let client = self.client.with_options(&fail_fast());
        // Kunci dibuat dengan TTL jendela; `INCR` mempertahankan TTL itu.
        let () = client
            .set(
                &key,
                0,
                Some(Expiration::EX(seconds(REPORT_RATE_WINDOW))),
                Some(SetOptions::NX),
                false,
            )
            .await
            .map_err(PortError::new)?;
        let hits: i64 = client.incr(&key).await.map_err(PortError::new)?;
        if hits <= i64::from(REPORT_RATE_LIMIT) {
            return Ok(None);
        }
        // -2: jendela baru saja habis; -1: tanpa TTL (tidak dibuat adapter ini).
        let left: i64 = client.pttl(&key).await.map_err(PortError::new)?;
        Ok(match left {
            -2 => None,
            ms if ms > 0 => Some(Duration::from_millis(ms.unsigned_abs())),
            _ => Some(REPORT_RATE_WINDOW),
        })
    }
}
