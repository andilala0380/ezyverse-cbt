//! Adapter Dragonfly (protokol Redis) lewat `fred` (BE §3).
//!
//! Cache resolusi tenant, penghitung kegagalan login, kunci pencabutan sesi, `SessionRegistry`
//! (skrip Lua), penerbitan event dan subscriber per node (ADR-0007), serta tiket WebSocket.

mod authz_cache;
mod logins;
mod publisher;
mod registry;
mod report_rate;
mod script;
mod subscriber;
mod tickets;
mod token_attempts;

use std::collections::HashSet;
use std::time::Duration;

use application::ports::identity::RevocationCache;
use application::ports::tenancy::TenantHostCache;
use application::tenancy::TenantCtx;
use domain::identity::{LOGIN_FAILURE_WINDOW, LOGIN_LOCK, LOGIN_MAX_FAILURES, SessionId};
use domain::tenant::{TenantId, TenantStatus, TenantTimezone};
use fred::clients::Client;
use fred::interfaces::{ClientLike, KeysInterface};
use fred::types::config::{Config, Options, ReconnectPolicy};
use fred::types::{Builder, Expiration, SetOptions};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use authz_cache::{AUTHZ_CACHE_TTL_SECS, DragonflyGrantCache};
pub use fred::clients::Client as DragonflyClient;
pub use fred::error::Error as DragonflyError;
pub use logins::DragonflyLoginTracker;
pub use publisher::DragonflyPublisher;
pub use registry::DragonflySessionRegistry;
pub use report_rate::DragonflyReportRateLimiter;
pub use subscriber::{DragonflyMessages, DragonflySubscriber, subscriber};
pub use tickets::DragonflyWsTickets;
pub use token_attempts::DragonflyTokenAttempts;

/// Klien bersama. Tersambung ulang otomatis bila koneksi putus (kebijakan bawaan `fred`).
///
/// `command_timeout` = `DRAGONFLY_COMMAND_TIMEOUT_MS` (Q-035): koneksi setengah terbuka (jaringan
/// putus tanpa koneksi ditutup) tidak terdeteksi `fail_fast`, sehingga tanpa batas ini perintah
/// menunggu selamanya.
pub async fn connect(url: &str, command_timeout: Duration) -> Result<Client, DragonflyError> {
    let mut builder = Builder::from_config(Config::from_url(url)?);
    builder.set_policy(ReconnectPolicy::default());
    builder.with_performance_config(|performance| {
        performance.default_command_timeout = command_timeout;
    });
    let client = builder.build()?;
    client.init().await?;
    Ok(client)
}

/// Perintah cache gagal seketika saat koneksi tidak sehat, tanpa menunggu sambungan ulang, agar
/// request langsung jatuh ke database.
fn fail_fast() -> Options {
    Options {
        fail_fast: true,
        ..Options::default()
    }
}

/// Cache `host:{host}` → [`TenantCtx`] (BE §5.2 langkah 4, Q-032).
#[derive(Clone)]
pub struct DragonflyHostCache {
    client: Client,
    ttl_secs: i64,
}

impl DragonflyHostCache {
    /// `ttl_secs` = `TENANT_HOST_CACHE_TTL_SECS`.
    pub fn new(client: Client, ttl_secs: u64) -> Self {
        Self {
            client,
            ttl_secs: i64::try_from(ttl_secs).unwrap_or(i64::MAX),
        }
    }
}

fn key(host: &str) -> String {
    format!("host:{host}")
}

/// Bentuk nilai cache. Perubahan bentuk cukup ditoleransi: nilai yang tidak terbaca dianggap kosong.
#[derive(Serialize, Deserialize)]
struct Entry {
    tenant_id: String,
    status: String,
    timezone: String,
    settings_version: u64,
}

impl From<&TenantCtx> for Entry {
    fn from(ctx: &TenantCtx) -> Self {
        Self {
            tenant_id: ctx.tenant_id.to_string(),
            status: ctx.status.as_str().to_owned(),
            timezone: ctx.timezone.as_str().to_owned(),
            settings_version: ctx.settings_version,
        }
    }
}

fn decode(raw: &str) -> Option<TenantCtx> {
    let entry: Entry = serde_json::from_str(raw).ok()?;
    Some(TenantCtx {
        tenant_id: TenantId::from_uuid(Uuid::parse_str(&entry.tenant_id).ok()?),
        status: TenantStatus::parse(&entry.status).ok()?,
        timezone: TenantTimezone::parse(&entry.timezone).ok()?,
        settings_version: entry.settings_version,
    })
}

impl TenantHostCache for DragonflyHostCache {
    async fn get(&self, host: &str) -> Option<TenantCtx> {
        let raw: Option<String> = match self.client.with_options(&fail_fast()).get(key(host)).await
        {
            Ok(raw) => raw,
            Err(error) => {
                tracing::warn!(%error, "cache host Dragonfly gagal dibaca; resolusi lewat database");
                return None;
            }
        };
        let raw = raw?;
        let ctx = decode(&raw);
        if ctx.is_none() {
            tracing::warn!("nilai cache host Dragonfly tidak terbaca; resolusi lewat database");
        }
        ctx
    }

    async fn put(&self, host: &str, ctx: &TenantCtx) {
        let value = match serde_json::to_string(&Entry::from(ctx)) {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "nilai cache host gagal disusun");
                return;
            }
        };
        let result: Result<(), DragonflyError> = self
            .client
            .with_options(&fail_fast())
            .set(
                key(host),
                value,
                Some(Expiration::EX(self.ttl_secs)),
                None,
                false,
            )
            .await;
        if let Err(error) = result {
            tracing::warn!(%error, "cache host Dragonfly gagal ditulis");
        }
    }

    async fn evict(&self, host: &str) {
        let result: Result<i64, DragonflyError> =
            self.client.with_options(&fail_fast()).del(key(host)).await;
        if let Err(error) = result {
            tracing::warn!(%error, "cache host Dragonfly gagal dihapus; berakhir saat TTL habis");
        }
    }
}

/// Penghitung kegagalan login `t:{tid}:rl:login:{username}` (BE §8.5, Q-038).
///
/// Nilai kunci = jumlah kegagalan. Kunci dibuat dengan TTL jendela hitung, lalu `INCR` (yang
/// mempertahankan TTL); kegagalan ke-[`LOGIN_MAX_FAILURES`] memperpanjang TTL menjadi lama kunci.
#[derive(Clone)]
pub struct DragonflyLoginCounter {
    client: Client,
}

/// Kunci per `MGET`, agar satu perintah tidak melewati batas waktunya (Q-035).
const READ_CHUNK: usize = 1000;

/// Hitungan kegagalan yang mengunci.
fn is_lock(failures: Option<i64>) -> bool {
    failures.is_some_and(|n| n >= i64::from(LOGIN_MAX_FAILURES))
}

impl DragonflyLoginCounter {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    fn key(tenant: TenantId, username: &str) -> String {
        format!("t:{tenant}:rl:login:{username}")
    }

    pub async fn is_locked(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> Result<bool, DragonflyError> {
        let failures: Option<i64> = self
            .client
            .with_options(&fail_fast())
            .get(Self::key(tenant, username))
            .await?;
        Ok(is_lock(failures))
    }

    pub async fn record_failure(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> Result<(), DragonflyError> {
        count_failure(
            &self.client,
            &Self::key(tenant, username),
            LOGIN_FAILURE_WINDOW,
            LOGIN_MAX_FAILURES,
            LOGIN_LOCK,
        )
        .await
    }

    pub async fn clear(&self, tenant: TenantId, username: &str) -> Result<(), DragonflyError> {
        let _: i64 = self
            .client
            .with_options(&fail_fast())
            .del(Self::key(tenant, username))
            .await?;
        Ok(())
    }

    /// Username yang terkunci di antara `usernames`.
    pub async fn locked(
        &self,
        tenant: TenantId,
        usernames: &[String],
    ) -> Result<HashSet<String>, DragonflyError> {
        let client = self.client.with_options(&fail_fast());
        let mut locked = HashSet::new();
        for usernames in usernames.chunks(READ_CHUNK) {
            let keys: Vec<_> = usernames
                .iter()
                .map(|username| Self::key(tenant, username))
                .collect();
            let failures: Vec<Option<i64>> = client.mget(keys).await?;
            locked.extend(
                usernames
                    .iter()
                    .zip(failures)
                    .filter(|(_, failures)| is_lock(*failures))
                    .map(|(username, _)| username.clone()),
            );
        }
        Ok(locked)
    }

    /// Menghapus hitungan semua `usernames`, yang tidak boleh kosong.
    pub async fn clear_all(
        &self,
        tenant: TenantId,
        usernames: &[String],
    ) -> Result<(), DragonflyError> {
        let keys: Vec<_> = usernames
            .iter()
            .map(|username| Self::key(tenant, username))
            .collect();
        let _: i64 = self.client.with_options(&fail_fast()).del(keys).await?;
        Ok(())
    }
}

fn seconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_secs()).unwrap_or(i64::MAX).max(1)
}

/// Satu kegagalan pada penghitung `key`: kunci dibuat dengan TTL `window`, lalu `INCR` (yang
/// mempertahankan TTL); kegagalan ke-`max` memperpanjang TTL menjadi `lock`.
async fn count_failure(
    client: &Client,
    key: &str,
    window: Duration,
    max: u32,
    lock: Duration,
) -> Result<(), DragonflyError> {
    let client = client.with_options(&fail_fast());
    let () = client
        .set(
            key,
            0,
            Some(Expiration::EX(seconds(window))),
            Some(SetOptions::NX),
            false,
        )
        .await?;
    let failures: i64 = client.incr(key).await?;
    if failures == i64::from(max) {
        let _: i64 = client.expire(key, seconds(lock), None).await?;
    }
    Ok(())
}

/// Kunci pencabutan sesi `t:{tid}:revoked:{sid}` (BE §8.3) dan kelonggaran simpan jawaban
/// `t:{tid}:last_answers:{sid}` (ADR-0016).
#[derive(Clone)]
pub struct DragonflyRevocations {
    client: Client,
}

impl DragonflyRevocations {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    fn key(tenant: TenantId, session: SessionId) -> String {
        format!("t:{tenant}:revoked:{session}")
    }

    fn answers_key(tenant: TenantId, session: SessionId) -> String {
        format!("t:{tenant}:last_answers:{session}")
    }
}

impl RevocationCache for DragonflyRevocations {
    async fn mark(&self, tenant: TenantId, session: SessionId, ttl: Duration) {
        let result: Result<(), DragonflyError> = self
            .client
            .with_options(&fail_fast())
            .set(
                Self::key(tenant, session),
                1,
                Some(Expiration::EX(seconds(ttl))),
                None,
                false,
            )
            .await;
        if let Err(error) = result {
            tracing::error!(%error, "kunci pencabutan sesi gagal ditulis; pemeriksaan sesi bergantung pada cache yang tidak tahu pencabutan ini sampai access token kedaluwarsa");
        }
    }

    async fn is_marked(&self, tenant: TenantId, session: SessionId) -> Option<bool> {
        let found: Result<i64, DragonflyError> = self
            .client
            .with_options(&fail_fast())
            .exists(Self::key(tenant, session))
            .await;
        match found {
            Ok(count) => Some(count > 0),
            Err(error) => {
                tracing::warn!(%error, "kunci pencabutan sesi gagal dibaca; pemeriksaan lewat database");
                None
            }
        }
    }

    async fn allow_answers(&self, tenant: TenantId, session: SessionId, window: Duration) {
        let result: Result<(), DragonflyError> = self
            .client
            .with_options(&fail_fast())
            .set(
                Self::answers_key(tenant, session),
                1,
                Some(Expiration::EX(seconds(window))),
                None,
                false,
            )
            .await;
        if let Err(error) = result {
            tracing::warn!(%error, "kelonggaran simpan jawaban gagal ditulis; jawaban terakhir perangkat lama ditolak");
        }
    }

    async fn answers_allowed(&self, tenant: TenantId, session: SessionId) -> bool {
        let found: Result<i64, DragonflyError> = self
            .client
            .with_options(&fail_fast())
            .exists(Self::answers_key(tenant, session))
            .await;
        match found {
            Ok(count) => count > 0,
            Err(error) => {
                tracing::warn!(%error, "kelonggaran simpan jawaban gagal dibaca");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nilai_cache_bolak_balik_dan_nilai_rusak_dianggap_kosong() {
        let ctx = TenantCtx {
            tenant_id: TenantId::from_uuid(Uuid::from_u128(0xa)),
            status: TenantStatus::Suspended,
            timezone: TenantTimezone::Wita,
            settings_version: 9,
        };
        let raw = serde_json::to_string(&Entry::from(&ctx)).expect("json");
        assert_eq!(decode(&raw), Some(ctx));
        assert_eq!(decode("bukan json"), None);
        assert_eq!(
            decode(
                r#"{"tenant_id":"00000000-0000-0000-0000-00000000000a","status":"x","timezone":"Asia/Jakarta","settings_version":1}"#
            ),
            None
        );
        assert_eq!(key("a.goschool.id"), "host:a.goschool.id");
    }
}
