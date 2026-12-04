//! s02probe — prototipe spike S-02 (ADR-S02). Mode dipilih lewat `PROBE_MODE`:
//!
//! - `node`: node API tiruan (WebSocket + subscriber + publisher)
//! - `loadgen`: 5.000 koneksi WebSocket, ukur latensi dan `seq`
//! - `claim-setup`, `claim`, `claim-verify`: uji atomik skrip Lua `SessionRegistry.claim`
//! - `seq`, `seq-verify`: `INCR` serentak dari beberapa node

mod claim;
mod common;
mod loadgen;
mod node;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fred::interfaces::{EventInterface, KeysInterface, PubsubInterface, SetsInterface};
use serde_json::json;

use common::{Res, client, env, env_num, now_us, sleep_until_us, subscriber};

const SEQ_KEY: &str = "t:t0:seq:exam:0:staff";
const SEQ_SEEN: &str = "s02:seq:seen";

/// `PROBE_MODE=seq`: `PROBE_COUNT` kali `INCR` dengan `PROBE_INFLIGHT` perintah bersamaan; setiap
/// nilai yang diterima dicatat ke set.
async fn seq() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let client = client(&url).await?;
    let node: usize = env_num("PROBE_NODE", 0);
    let count: usize = env_num("PROBE_COUNT", 100_000);
    let inflight: usize = env_num("PROBE_INFLIGHT", 32);
    sleep_until_us(env_num("PROBE_START_US", now_us())).await;
    let begun = now_us();
    let mut values = Vec::with_capacity(count);
    for chunk in (0..count).collect::<Vec<_>>().chunks(inflight) {
        let calls = chunk.iter().map(|_| client.incr::<i64, _>(SEQ_KEY));
        for v in futures_util::future::join_all(calls).await {
            values.push(v?);
        }
    }
    let secs = (now_us() - begun) as f64 / 1e6;
    for batch in values.chunks(10_000) {
        let _: () = client.sadd(SEQ_SEEN, batch.to_vec()).await?;
    }
    println!(
        "{}",
        json!({"mode": "seq", "node": node, "count": count, "secs": secs,
               "incr_per_sec": (count as f64 / secs).round()})
    );
    Ok(())
}

async fn seq_verify() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let client = client(&url).await?;
    let expected: i64 = env_num("PROBE_EXPECTED", 300_000);
    let last: i64 = client.get(SEQ_KEY).await?;
    let distinct: i64 = client.scard(SEQ_SEEN).await?;
    println!(
        "{}",
        json!({"mode": "seq-verify", "expected": expected, "final_value": last,
               "distinct_values": distinct, "ok": last == expected && distinct == expected})
    );
    Ok(())
}

async fn seq_reset() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let client = client(&url).await?;
    let _: i64 = client.del(vec![SEQ_KEY, SEQ_SEEN]).await?;
    Ok(())
}

/// `PROBE_MODE=ping`: perilaku sambung ulang. Klien biasa `INCR` tiap 250 ms dan subscriber yang
/// menerima `PUBLISH`-nya; dicatat rentang waktu gagal dan event reconnect, relatif terhadap awal.
async fn ping() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let client = client(&url).await?;
    let sub = subscriber(&url).await?;
    let label = env("PROBE_LABEL", "ping");
    let channel = format!("s02:ping:{label}");
    sub.subscribe(channel.as_str()).await?;
    let begun = now_us();
    let secs = move |t: u64| (t.saturating_sub(begun) as f64 / 1e5).round() / 10.0;
    let events = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    for (name, mut rx) in [("client", client.reconnect_rx()), ("subscriber", sub.reconnect_rx())] {
        let (events, sub) = (Arc::clone(&events), sub.clone());
        tokio::spawn(async move {
            while rx.recv().await.is_ok() {
                let at = now_us();
                if name == "subscriber" {
                    let _ = sub.resubscribe_all().await;
                }
                if let Ok(mut e) = events.lock() {
                    e.push(format!("{} {name} reconnect", secs(at)));
                }
            }
        });
    }
    let received = Arc::new(AtomicU64::new(0));
    {
        let (received, mut rx) = (Arc::clone(&received), sub.message_rx());
        tokio::spawn(async move {
            while rx.recv().await.is_ok() {
                received.fetch_add(1, Ordering::Relaxed);
            }
        });
    }
    let until = begun + env_num::<u64>("PROBE_DURATION_SECS", 40) * 1_000_000;
    let (mut ok, mut failed, mut published) = (0u64, 0u64, 0u64);
    let mut down_since: Option<u64> = None;
    let mut outages = Vec::new();
    while now_us() < until {
        let at = now_us();
        let result: Res<i64> = async {
            let n: i64 = client.incr("s02:ping").await?;
            let _: i64 = client.publish(channel.as_str(), n).await?;
            Ok(n)
        }
        .await;
        match result {
            Ok(_) => {
                ok += 1;
                published += 1;
                if let Some(from) = down_since.take() {
                    outages.push(json!({"from_s": secs(from), "to_s": secs(now_us())}));
                }
            }
            Err(_) => {
                failed += 1;
                down_since.get_or_insert(at);
            }
        }
        sleep_until_us(at + 250_000).await;
    }
    if let Some(from) = down_since {
        outages.push(json!({"from_s": secs(from), "to_s": null}));
    }
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let events = events.lock().map(|e| e.clone()).unwrap_or_default();
    println!(
        "{}",
        json!({"mode": "ping", "label": label,
               "unresponsive_ms": env_num("PROBE_UNRESPONSIVE_MS", 0u64),
               "ok": ok, "failed": failed, "outages": outages,
               "published": published, "received": received.load(Ordering::Relaxed),
               "reconnect_events": events})
    );
    Ok(())
}

#[tokio::main]
async fn main() {
    let mode = env("PROBE_MODE", "node");
    let result = match mode.as_str() {
        "node" => node::run().await,
        "loadgen" => loadgen::run().await,
        "claim-setup" => claim::setup().await,
        "claim" => claim::run().await,
        "claim-verify" => claim::verify().await,
        "seq-reset" => seq_reset().await,
        "seq" => seq().await,
        "seq-verify" => seq_verify().await,
        "ping" => ping().await,
        other => Err(format!("PROBE_MODE tidak dikenal: {other}").into()),
    };
    if let Err(e) = result {
        println!("{}", json!({"mode": mode, "ok": false, "error": e.to_string()}));
        std::process::exit(1);
    }
}
