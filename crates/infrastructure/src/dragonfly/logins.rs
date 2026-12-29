//! Siswa yang terakhir diumumkan *Sudah Masuk* per ujian dan giliran putaran pemeriksaannya
//! (BE §11.7, ADR-0024).

use std::time::Duration;

use application::ports::identity::PortError;
use application::ports::logins::{LoginTracker, WaitingStudent};
use domain::exam::ExamId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::{ClientLike, KeysInterface};
use fred::types::{Expiration, SetOptions};
use uuid::Uuid;

use super::registry::DragonflySessionRegistry;
use super::script::LuaScript;
use super::{fail_fast, seconds};

/// KEYS[1] = set `t:{tid}:exam:{eid}:logged_in`, KEYS[i] = `t:{tid}:presence:{uid}` siswa ARGV[i].
/// ARGV[1] = TTL set (detik). Balasan: ID siswa yang berubah, berawalan `+` (masuk) atau `-`.
/// Siswa di set yang tidak lagi menunggu dilupakan tanpa diumumkan.
const CHANGES: &str = r"
local waiting, changed = {}, {}
for i = 2, #KEYS do
  local id = ARGV[i]
  waiting[id] = true
  if redis.call('EXISTS', KEYS[i]) == 1 then
    if redis.call('SADD', KEYS[1], id) == 1 then changed[#changed + 1] = '+' .. id end
  elseif redis.call('SREM', KEYS[1], id) == 1 then
    changed[#changed + 1] = '-' .. id
  end
end
for _, id in ipairs(redis.call('SMEMBERS', KEYS[1])) do
  if not waiting[id] then redis.call('SREM', KEYS[1], id) end
end
redis.call('EXPIRE', KEYS[1], ARGV[1])
return changed
";

static CHANGES_SCRIPT: LuaScript = LuaScript::new(CHANGES);

/// Lebih lama dari jeda antar sesi satu hari, agar siswa yang keluar di jeda itu tetap diumumkan.
const LOGGED_IN_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// Cukup untuk selisih jam antar worker di putaran yang sama.
const ROUND_TTL: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct DragonflyLoginTracker {
    client: Client,
}

impl DragonflyLoginTracker {
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

fn parse(change: &str) -> Result<(StudentId, bool), PortError> {
    let (online, id) = match (change.strip_prefix('+'), change.strip_prefix('-')) {
        (Some(id), _) => (true, id),
        (_, Some(id)) => (false, id),
        _ => return Err(PortError::new(format!("perubahan tidak dikenal: {change}"))),
    };
    let id = Uuid::parse_str(id).map_err(PortError::new)?;
    Ok((StudentId::from_uuid(id), online))
}

impl LoginTracker for DragonflyLoginTracker {
    async fn claim_round(&self, tenant: TenantId, round: i64) -> Result<bool, PortError> {
        let first: Option<String> = self
            .client
            .with_options(&fail_fast())
            .set(
                format!("t:{tenant}:presence_sweep:{round}"),
                1,
                Some(Expiration::EX(seconds(ROUND_TTL))),
                Some(SetOptions::NX),
                false,
            )
            .await
            .map_err(PortError::new)?;
        Ok(first.is_some())
    }

    async fn changes(
        &self,
        tenant: TenantId,
        exam: ExamId,
        waiting: &[WaitingStudent],
    ) -> Result<Vec<(StudentId, bool)>, PortError> {
        let mut keys = vec![format!("t:{tenant}:exam:{exam}:logged_in")];
        let mut args = vec![seconds(LOGGED_IN_TTL).to_string()];
        for w in waiting {
            keys.push(DragonflySessionRegistry::presence_key(tenant, w.user));
            args.push(w.student.to_string());
        }
        let changed: Vec<String> = CHANGES_SCRIPT
            .call(&self.client, keys, args)
            .await
            .map_err(PortError::new)?;
        changed.iter().map(|change| parse(change)).collect()
    }
}
