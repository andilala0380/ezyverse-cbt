//! `SessionRegistry.claim` (BE §8.4) sebagai satu skrip Lua, uji atomik 3 node, dan kontrol negatif
//! non-atomik (baca lalu tulis dari Rust).

use std::time::Duration;

use fred::clients::Client;
use fred::interfaces::ClientLike;
use fred::interfaces::{HashesInterface, KeysInterface, ListInterface};
use serde_json::json;

use crate::common::{Res, Script, client, env, env_num, now_us, sleep_until_us};

/// KEYS[1] = `t:{tid}:session:{uid}` (hash `sid`, `device`), KEYS[2] = `t:{tid}:presence:{uid}`.
/// ARGV = new_sid, new_device, mode (login | approved_change | approved_reset), in_exam (0/1),
/// ttl_secs. Semua kunci dideklarasikan di KEYS: menurut dokumentasi Dragonfly, skrip secara bawaan
/// hanya boleh menyentuh kunci yang dideklarasikan (pelanggaran tidak diuji di spike ini).
pub const SCRIPT: &str = r#"
local cur_sid = redis.call('HGET', KEYS[1], 'sid')
local cur_dev = redis.call('HGET', KEYS[1], 'device')
if ARGV[3] == 'login' and cur_sid and cur_dev ~= ARGV[2]
   and redis.call('EXISTS', KEYS[2]) == 1 then
  if ARGV[4] == '1' then return {'DEVICE_APPROVAL_PENDING', ''} end
  return {'ACCOUNT_IN_USE', ''}
end
redis.call('HSET', KEYS[1], 'sid', ARGV[1], 'device', ARGV[2])
redis.call('EXPIRE', KEYS[1], ARGV[5])
return {'OK', cur_sid or ''}
"#;

const TTL_SECS: &str = "604800";

/// `claim` mode `login` untuk peserta yang tidak sedang ujian.
pub async fn claim(
    script: &Script,
    client: &Client,
    tid: &str,
    uid: &str,
    sid: &str,
    device: &str,
) -> Res<(String, String)> {
    let keys = vec![
        format!("t:{tid}:session:{uid}"),
        format!("t:{tid}:presence:{uid}"),
    ];
    let args = [sid, device, "login", "0", TTL_SECS].map(str::to_owned).to_vec();
    let reply: Vec<String> = script.call(client, keys, args).await?;
    match reply.as_slice() {
        [status, old] => Ok((status.clone(), old.clone())),
        _ => Err(format!("balasan skrip tidak dikenal: {reply:?}").into()),
    }
}

/// Versi non-atomik untuk kontrol negatif: keputusan yang sama dibuat di Rust dari hasil baca,
/// lalu ditulis. `gap` meniru jeda jaringan antara baca dan tulis.
async fn claim_non_atomic(
    client: &Client,
    tid: &str,
    uid: &str,
    sid: &str,
    device: &str,
    gap: Duration,
) -> Res<(String, String)> {
    let session = format!("t:{tid}:session:{uid}");
    let presence = format!("t:{tid}:presence:{uid}");
    let cur: (Option<String>, Option<String>) = client.hmget(&session, vec!["sid", "device"]).await?;
    let online: bool = client.exists(&presence).await?;
    tokio::time::sleep(gap).await;
    if let (Some(_), Some(cur_dev)) = &cur {
        if cur_dev != device && online {
            return Ok(("ACCOUNT_IN_USE".into(), String::new()));
        }
    }
    let _: () = client
        .hset(&session, vec![("sid", sid), ("device", device)])
        .await?;
    Ok(("OK".into(), cur.0.unwrap_or_default()))
}

fn uid(round: usize) -> String {
    format!("r{round}")
}

/// Perangkat node `node` di skenario: `present` = perangkat d0 sudah login dan online, node 0
/// login ulang dengan d0, node 1–2 dengan perangkat lain; `absent` = belum ada sesi, setiap node
/// memakai perangkatnya sendiri.
fn device(scenario: &str, node: usize) -> String {
    match scenario {
        "present" => format!("d{node}"),
        _ => format!("d{}", node + 1),
    }
}

/// `PROBE_MODE=claim-setup`: kosongkan data dan siapkan sesi awal skenario `present`.
pub async fn setup() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let client = client(&url).await?;
    let scenario = env("PROBE_SCENARIO", "absent");
    let rounds: usize = env_num("PROBE_ROUNDS", 10_000);
    let _: () = client.flushall(false).await?;
    if scenario == "present" {
        for r in 0..rounds {
            let _: () = client
                .hset(
                    format!("t:t0:session:{}", uid(r)),
                    vec![("sid", "sid0"), ("device", "d0")],
                )
                .await?;
            let _: () = client
                .set(format!("t:t0:presence:{}", uid(r)), "d0", None, None, false)
                .await?;
        }
    }
    println!("{}", json!({"mode": "claim-setup", "case": scenario, "rounds": rounds}));
    Ok(())
}

/// `PROBE_MODE=claim`: satu node. Putaran `r` dimulai serentak di semua node pada
/// `PROBE_START_US + r × PROBE_SLOT_US`.
pub async fn run() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let client = client(&url).await?;
    let node: usize = env_num("PROBE_NODE", 0);
    let scenario = env("PROBE_SCENARIO", "absent");
    let atomic = env("PROBE_ATOMIC", "true") == "true";
    let rounds: usize = env_num("PROBE_ROUNDS", 10_000);
    let start: u64 = env_num("PROBE_START_US", now_us() + 2_000_000);
    let slot: u64 = env_num("PROBE_SLOT_US", 5_000);
    let gap = Duration::from_micros(env_num("PROBE_GAP_US", 200));
    let script = Script::load(&client, SCRIPT).await?;
    let dev = device(&scenario, node);
    let (mut ok, mut in_use, mut errors) = (0u64, 0u64, 0u64);
    let mut worst_us = 0u64;
    for r in 0..rounds {
        sleep_until_us(start + r as u64 * slot).await;
        let sid = format!("n{node}-{r}");
        let begun = now_us();
        let result = if atomic {
            claim(&script, &client, "t0", &uid(r), &sid, &dev).await
        } else {
            claim_non_atomic(&client, "t0", &uid(r), &sid, &dev, gap).await
        };
        worst_us = worst_us.max(now_us() - begun);
        match result {
            Ok((status, old)) => {
                if status == "OK" {
                    ok += 1;
                } else {
                    in_use += 1;
                }
                let _: () = client
                    .rpush(format!("s02:claim:{r}"), format!("{sid}|{status}|{old}"))
                    .await?;
            }
            Err(e) => {
                errors += 1;
                eprintln!("putaran {r}: {e}");
            }
        }
    }
    println!(
        "{}",
        json!({"mode": "claim", "node": node, "case": scenario, "atomic": atomic,
               "rounds": rounds, "ok": ok, "rejected": in_use, "errors": errors,
               "worst_call_us": worst_us})
    );
    Ok(())
}

/// `PROBE_MODE=claim-verify`: periksa setiap putaran dari kunci sesi akhir dan hasil 3 node.
///
/// Setiap sesi yang diterbitkan (status OK) harus berakhir di salah satu dari dua keadaan:
/// sesi aktif di kunci `session`, atau dikembalikan tepat sekali sebagai `old_sid` (lalu dicabut
/// dan dikirimi `force_logout`). Sesi di luar keduanya = sesi yatim: perangkat kedua yang tetap
/// berlaku tanpa pernah dicabut.
pub async fn verify() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let client = client(&url).await?;
    let scenario = env("PROBE_SCENARIO", "absent");
    let rounds: usize = env_num("PROBE_ROUNDS", 10_000);
    let nodes: usize = env_num("PROBE_NODES", 3);
    let (mut complete, mut orphan_rounds, mut orphans, mut double_revoke) = (0, 0, 0, 0);
    let mut ok_hist = [0u64; 4];
    let mut wrong_present = 0;
    for r in 0..rounds {
        let rows: Vec<String> = client.lrange(format!("s02:claim:{r}"), 0, -1).await?;
        if rows.len() != nodes {
            continue;
        }
        complete += 1;
        let active: Option<String> = client.hget(format!("t:t0:session:{}", uid(r)), "sid").await?;
        let mut issued = Vec::new();
        let mut returned: Vec<String> = Vec::new();
        for row in &rows {
            let parts: Vec<&str> = row.split('|').collect();
            if let [sid, status, old] = parts.as_slice() {
                if *status == "OK" {
                    issued.push((*sid).to_owned());
                }
                if !old.is_empty() {
                    returned.push((*old).to_owned());
                }
            }
        }
        ok_hist[issued.len().min(3)] += 1;
        let mut round_orphans = 0;
        for sid in &issued {
            let is_active = active.as_deref() == Some(sid.as_str());
            let revoked = returned.iter().filter(|o| *o == sid).count();
            if revoked > 1 {
                double_revoke += 1;
            }
            if !is_active && revoked == 0 {
                round_orphans += 1;
            }
        }
        if scenario == "present" {
            // Hanya login ulang perangkat d0 (node 0) yang boleh berhasil, mencabut sid0.
            let expected = issued.len() == 1
                && issued[0].starts_with("n0-")
                && returned == ["sid0"];
            if !expected {
                wrong_present += 1;
            }
        }
        if round_orphans > 0 {
            orphan_rounds += 1;
            orphans += round_orphans;
        }
    }
    println!(
        "{}",
        json!({"mode": "claim-verify", "case": scenario, "rounds": rounds,
               "complete_rounds": complete, "ok_per_round": ok_hist,
               "orphan_rounds": orphan_rounds, "orphan_sessions": orphans,
               "double_revoke": double_revoke, "present_violations": wrong_present})
    );
    Ok(())
}
