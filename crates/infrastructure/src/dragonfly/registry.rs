//! `SessionRegistry` (BE §8.4, ADR-0007): satu perangkat aktif per siswa.

use std::time::Duration;

use application::ports::identity::{ClaimMode, Claimed, PortError, SessionRegistry};
use application::ports::monitoring::PresenceReader;
use domain::identity::{PRESENCE_TTL, SessionId, UserId};
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::{ClientLike, KeysInterface};
use fred::types::{Expiration, SetOptions};

use super::script::LuaScript;
use super::{DragonflyError, fail_fast, seconds};

/// KEYS[1] = `t:{tid}:session:{uid}` (hash `sid`, `device_id`), KEYS[2] = `t:{tid}:presence:{uid}`.
/// ARGV = sid baru, perangkat baru, mode (`login` | `approved_change` | `approved_reset`),
/// TTL kunci `session` (detik). Pola yang diuji di spike S-02. Perangkat aktif = perangkat di kunci
/// `session`, atau isi `presence` bila kunci itu hilang (ADR-0008). Kunci perangkat ujian tidak
/// diperiksa di sini (ADR-0021).
const CLAIM: &str = r"
local cur_dev
if redis.call('EXISTS', KEYS[1]) == 1 then
  cur_dev = redis.call('HGET', KEYS[1], 'device_id')
else
  cur_dev = redis.call('GET', KEYS[2])
end
if ARGV[3] == 'login' and cur_dev and cur_dev ~= ARGV[2]
   and redis.call('EXISTS', KEYS[2]) == 1 then
  return 'ACCOUNT_IN_USE'
end
redis.call('HSET', KEYS[1], 'sid', ARGV[1], 'device_id', ARGV[2])
redis.call('EXPIRE', KEYS[1], ARGV[4])
return 'OK'
";

/// KEYS sama dengan `CLAIM`; ARGV[1] = sid yang logout.
const RELEASE_IF: &str = r"
if redis.call('HGET', KEYS[1], 'sid') == ARGV[1] then
  local dev = redis.call('HGET', KEYS[1], 'device_id')
  redis.call('DEL', KEYS[1])
  if redis.call('GET', KEYS[2]) == dev then redis.call('DEL', KEYS[2]) end
end
return 0
";

/// KEYS[1] = kunci `session`; ARGV = sid yang di-refresh, TTL baru (detik). Kunci yang tidak ada tidak
/// dibuat (ADR-0008).
const EXTEND: &str = r"
if redis.call('HGET', KEYS[1], 'sid') == ARGV[1] then
  redis.call('EXPIRE', KEYS[1], ARGV[2])
  return 1
end
return 0
";

/// Jarak antar pemberitahuan `account_in_use` satu siswa (Q-157, sama dengan v1.6).
const IN_USE_NOTICE_INTERVAL: Duration = Duration::from_secs(60);

static CLAIM_SCRIPT: LuaScript = LuaScript::new(CLAIM);
static RELEASE_IF_SCRIPT: LuaScript = LuaScript::new(RELEASE_IF);
static EXTEND_SCRIPT: LuaScript = LuaScript::new(EXTEND);

#[derive(Clone)]
pub struct DragonflySessionRegistry {
    client: Client,
    /// Umur kunci `session` = umur refresh token (BE §8.4).
    session_ttl: Duration,
}

impl DragonflySessionRegistry {
    pub fn new(client: Client, session_ttl: Duration) -> Self {
        Self {
            client,
            session_ttl,
        }
    }

    fn session_key(tenant: TenantId, user: UserId) -> String {
        format!("t:{tenant}:session:{user}")
    }

    pub(super) fn presence_key(tenant: TenantId, user: UserId) -> String {
        format!("t:{tenant}:presence:{user}")
    }

    /// `t:{tid}:session:{uid}`, `t:{tid}:presence:{uid}`.
    fn keys(tenant: TenantId, user: UserId) -> Vec<String> {
        vec![
            Self::session_key(tenant, user),
            Self::presence_key(tenant, user),
        ]
    }
}

/// Kunci per `MGET`: ribuan perintah satu per satu melewati batas waktu perintah (Q-035).
const PRESENCE_CHUNK: usize = 1000;

impl PresenceReader for DragonflySessionRegistry {
    async fn online(&self, tenant: TenantId, users: &[UserId]) -> Result<Vec<bool>, PortError> {
        let mut online = Vec::with_capacity(users.len());
        for users in users.chunks(PRESENCE_CHUNK) {
            let keys: Vec<_> = users
                .iter()
                .map(|user| Self::presence_key(tenant, *user))
                .collect();
            let devices: Vec<Option<String>> = self
                .client
                .with_options(&fail_fast())
                .mget(keys)
                .await
                .map_err(port)?;
            online.extend(devices.iter().map(Option::is_some));
        }
        Ok(online)
    }
}

fn port(error: DragonflyError) -> PortError {
    PortError::new(error)
}

impl SessionRegistry for DragonflySessionRegistry {
    async fn claim(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
        device: &str,
        mode: ClaimMode,
    ) -> Result<Claimed, PortError> {
        let mode = match mode {
            ClaimMode::Login => "login",
            ClaimMode::ApprovedChange => "approved_change",
            ClaimMode::ApprovedReset => "approved_reset",
        };
        let args = vec![
            session.to_string(),
            device.to_owned(),
            mode.to_owned(),
            seconds(self.session_ttl).to_string(),
        ];
        let status: String = CLAIM_SCRIPT
            .call(&self.client, Self::keys(tenant, user), args)
            .await
            .map_err(port)?;
        match status.as_str() {
            "OK" => Ok(Claimed::Ok),
            "ACCOUNT_IN_USE" => Ok(Claimed::AccountInUse),
            other => Err(PortError::new(format!(
                "jawaban skrip claim tidak dikenal: {other}"
            ))),
        }
    }

    async fn extend(&self, tenant: TenantId, user: UserId, session: SessionId) {
        let result: Result<i64, DragonflyError> = EXTEND_SCRIPT
            .call(
                &self.client,
                vec![Self::session_key(tenant, user)],
                vec![session.to_string(), seconds(self.session_ttl).to_string()],
            )
            .await;
        if let Err(error) = result {
            tracing::warn!(%error, "TTL kunci SessionRegistry gagal diperpanjang saat refresh; claim memakai presence bila kunci itu kedaluwarsa");
        }
    }

    async fn touch_presence(
        &self,
        tenant: TenantId,
        user: UserId,
        device: &str,
    ) -> Result<(), PortError> {
        self.client
            .with_options(&fail_fast())
            .set::<(), _, _>(
                Self::presence_key(tenant, user),
                device,
                Some(Expiration::EX(seconds(PRESENCE_TTL))),
                None,
                false,
            )
            .await
            .map_err(port)
    }

    async fn in_use_notice_due(&self, tenant: TenantId, user: UserId) -> bool {
        let first: Result<Option<String>, _> = self
            .client
            .with_options(&fail_fast())
            .set(
                format!("t:{tenant}:notice:in_use:{user}"),
                1,
                Some(Expiration::EX(seconds(IN_USE_NOTICE_INTERVAL))),
                Some(SetOptions::NX),
                false,
            )
            .await;
        first
            .inspect_err(|error| {
                tracing::warn!(%error, "pembatas pemberitahuan account_in_use gagal; staf tidak diberi tahu");
            })
            .is_ok_and(|set| set.is_some())
    }

    async fn release(&self, tenant: TenantId, user: UserId) -> Result<(), PortError> {
        self.client
            .with_options(&fail_fast())
            .del::<i64, _>(Self::keys(tenant, user))
            .await
            .map(drop)
            .map_err(port)
    }

    async fn release_if(&self, tenant: TenantId, user: UserId, session: SessionId) {
        let result: Result<i64, DragonflyError> = RELEASE_IF_SCRIPT
            .call(
                &self.client,
                Self::keys(tenant, user),
                vec![session.to_string()],
            )
            .await;
        if let Err(error) = result {
            tracing::warn!(%error, "kunci SessionRegistry gagal dilepas saat logout; login perangkat lain menunggu presence kedaluwarsa");
        }
    }
}
