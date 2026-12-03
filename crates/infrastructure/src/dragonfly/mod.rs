//! Adapter Dragonfly (protokol Redis) lewat `fred` (BE §3).
//!
//! F0-06 hanya memakai `GET`/`SET EX` untuk cache resolusi tenant. Pub/sub, skrip Lua, dan fan-out
//! WebSocket menunggu ADR-S02.

use std::time::Duration;

use application::ports::tenancy::TenantHostCache;
use application::tenancy::TenantCtx;
use domain::tenant::{TenantId, TenantStatus, TenantTimezone};
use fred::clients::Client;
use fred::interfaces::{ClientLike, KeysInterface};
use fred::types::config::{Config, Options, ReconnectPolicy};
use fred::types::{Builder, Expiration};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use fred::error::Error as DragonflyError;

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
