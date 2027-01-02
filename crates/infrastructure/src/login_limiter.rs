//! Rate limit login (BE §8.5, Q-038): Dragonfly lebih dulu; bila perintah Dragonfly gagal, jatuh
//! ke tabel `login_attempts` di PostgreSQL (lebih lambat tetapi tetap menegakkan).

use std::collections::HashSet;

use application::ports::accounts::LoginLocks;
use application::ports::identity::{LoginRateLimiter, PortError};
use domain::tenant::TenantId;

use crate::dragonfly::{DragonflyError, DragonflyLoginCounter};
use crate::postgres::identity::PgLoginAttempts;

#[derive(Clone)]
pub struct LoginLimiter {
    dragonfly: DragonflyLoginCounter,
    postgres: PgLoginAttempts,
}

impl LoginLimiter {
    pub fn new(dragonfly: DragonflyLoginCounter, postgres: PgLoginAttempts) -> Self {
        Self {
            dragonfly,
            postgres,
        }
    }
}

fn fallback(error: &DragonflyError) {
    tracing::warn!(%error, "rate limit login Dragonfly gagal; memakai login_attempts");
}

impl LoginRateLimiter for LoginLimiter {
    async fn is_locked(&self, tenant: TenantId, username: &str) -> Result<bool, PortError> {
        match self.dragonfly.is_locked(tenant, username).await {
            Ok(locked) => Ok(locked),
            Err(error) => {
                fallback(&error);
                self.postgres.is_locked(tenant, username).await
            }
        }
    }

    async fn record_failure(&self, tenant: TenantId, username: &str) -> Result<(), PortError> {
        match self.dragonfly.record_failure(tenant, username).await {
            Ok(()) => Ok(()),
            Err(error) => {
                fallback(&error);
                self.postgres.record_failure(tenant, username).await
            }
        }
    }

    async fn clear(&self, tenant: TenantId, username: &str) -> Result<(), PortError> {
        match self.dragonfly.clear(tenant, username).await {
            Ok(()) => Ok(()),
            Err(error) => {
                fallback(&error);
                self.postgres.clear(tenant, username).await
            }
        }
    }
}

impl LoginLocks for LoginLimiter {
    async fn locked(
        &self,
        tenant: TenantId,
        usernames: &[String],
    ) -> Result<HashSet<String>, PortError> {
        match self.dragonfly.locked(tenant, usernames).await {
            Ok(locked) => Ok(locked),
            Err(error) => {
                fallback(&error);
                self.postgres.locked(tenant, usernames).await
            }
        }
    }

    async fn all_locked(&self, tenant: TenantId) -> Result<HashSet<String>, PortError> {
        // Kunci Dragonfly hanya dapat dicari per username, jadi semua username tenant diperiksa.
        let usernames = self.postgres.usernames(tenant).await?;
        self.locked(tenant, &usernames).await
    }
}
