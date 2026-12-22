//! Penghitung token salah per peserta `t:{tid}:rl:token:{participant}` (PRD EXM-04; BE §8.5;
//! Q-131). Gagal pertama membuka jendela [`TOKEN_LOCK`]; gagal ke-[`TOKEN_MAX_FAILURES`]
//! memblokir selama [`TOKEN_LOCK`]. Tanpa cadangan PostgreSQL: galat Dragonfly diteruskan dan
//! mulai ujian ditolak (gagal tertutup).

use std::time::Duration;

use application::ports::identity::PortError;
use application::ports::student_exams::TokenAttempts;
use domain::exam::{TOKEN_LOCK, TOKEN_MAX_FAILURES};
use domain::participant::ParticipantId;
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::{ClientLike, KeysInterface};

use super::{count_failure, fail_fast};

#[derive(Clone)]
pub struct DragonflyTokenAttempts {
    client: Client,
}

impl DragonflyTokenAttempts {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    fn key(tenant: TenantId, participant: ParticipantId) -> String {
        format!("t:{tenant}:rl:token:{participant}")
    }
}

impl TokenAttempts for DragonflyTokenAttempts {
    async fn locked_for(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> Result<Option<Duration>, PortError> {
        let key = Self::key(tenant, participant);
        let client = self.client.with_options(&fail_fast());
        let failures: Option<i64> = client.get(&key).await.map_err(PortError::new)?;
        if failures.is_none_or(|n| n < i64::from(TOKEN_MAX_FAILURES)) {
            return Ok(None);
        }
        // -2: kunci baru saja kedaluwarsa; -1: tanpa TTL (tidak dibuat adapter ini).
        let left: i64 = client.pttl(&key).await.map_err(PortError::new)?;
        Ok(match left {
            -2 => None,
            ms if ms > 0 => Some(Duration::from_millis(ms.unsigned_abs())),
            _ => Some(TOKEN_LOCK),
        })
    }

    async fn record_failure(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> Result<(), PortError> {
        count_failure(
            &self.client,
            &Self::key(tenant, participant),
            TOKEN_LOCK,
            TOKEN_MAX_FAILURES,
            TOKEN_LOCK,
        )
        .await
        .map_err(PortError::new)
    }

    async fn clear(&self, tenant: TenantId, participant: ParticipantId) -> Result<(), PortError> {
        let _: i64 = self
            .client
            .with_options(&fail_fast())
            .del(Self::key(tenant, participant))
            .await
            .map_err(PortError::new)?;
        Ok(())
    }
}
