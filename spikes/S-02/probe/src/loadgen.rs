//! `PROBE_MODE=loadgen`: membuka koneksi WebSocket ke 3 node, memulai jendela run, lalu mengukur
//! latensi event (terima − `at`) dan keutuhan `seq` per kanal per koneksi.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use fred::interfaces::KeysInterface;
use fred::types::Expiration;
use futures_util::StreamExt;
use hdrhistogram::Histogram;
use serde_json::json;
use tokio::sync::{Semaphore, mpsc, watch};
use tokio_tungstenite::tungstenite::Message;

use crate::common::{
    Envelope, RUN_KEY, Res, RunWindow, STAFF, STUDENTS, client, env, env_num, max_clock_jump_us,
    now_us, sleep_until_us, topics_of_connection,
};

/// Selisih `seq` mundur yang lebih besar dari ini dianggap `seq` direset (data Dragonfly hilang),
/// bukan urutan terbalik.
const REORDER_WINDOW: i64 = 1_000;

#[derive(Default)]
struct SeqTrack {
    /// `seq` pertama yang diterima (diatur ulang saat reset).
    first: Option<i64>,
    highest: Option<i64>,
    /// `seq` yang terlewat → waktu celahnya terlihat (µs).
    missing: BTreeMap<i64, u64>,
    reordered: u64,
    /// Lama setiap celah terbuka sampai event yang terlambat tiba (µs).
    fill_us: Vec<u32>,
    duplicates: u64,
    /// Event yang diterbitkan sebelum event pertama koneksi tetapi tiba sesudahnya (urutan
    /// berbalik saat bergabung); bukan duplikat.
    before_first: u64,
    resets: u64,
}

impl SeqTrack {
    fn see(&mut self, seq: i64, now: u64) {
        let Some(highest) = self.highest else {
            self.first = Some(seq);
            self.highest = Some(seq);
            return;
        };
        if seq > highest {
            // Lompatan besar setelah reset tidak dihitung satu per satu.
            if seq - highest <= REORDER_WINDOW {
                self.missing.extend((highest + 1..seq).map(|s| (s, now)));
            }
            self.highest = Some(seq);
        } else if let Some(opened) = self.missing.remove(&seq) {
            self.reordered += 1;
            self.fill_us.push((now - opened).min(u64::from(u32::MAX)) as u32);
        } else if highest - seq > REORDER_WINDOW {
            self.resets += 1;
            self.missing.clear();
            self.first = Some(seq);
            self.highest = Some(seq);
        } else if self.first.is_some_and(|first| seq < first) {
            self.before_first += 1;
        } else {
            self.duplicates += 1;
        }
    }
}

/// Kelas event menurut kanal.
fn class(topic: &str) -> usize {
    if topic.ends_with(":staff") && topic.starts_with("exam:") {
        0
    } else if topic.ends_with(":students") {
        1
    } else {
        2
    }
}
const CLASSES: [&str; 3] = ["exam_staff", "exam_students", "user"];

#[derive(Default)]
struct ConnResult {
    connected: bool,
    samples: [Vec<u32>; 3],
    seq: Vec<(String, SeqTrack)>,
    closed_4008: u64,
    closed_other: u64,
    errors: u64,
    max_gap_us: u64,
}

/// Satu koneksi: tersambung (dibatasi `gate`), lapor ke `ready`, lalu membaca sampai `stop`.
async fn connection(
    url: String,
    gate: Arc<Semaphore>,
    ready: mpsc::Sender<bool>,
    mut stop: watch::Receiver<bool>,
) -> ConnResult {
    let mut result = ConnResult::default();
    let permit = gate.acquire_owned().await;
    let connected = tokio_tungstenite::connect_async(&url).await;
    drop(permit);
    let ws = match connected {
        Ok((ws, _)) => ws,
        Err(e) => {
            eprintln!("koneksi gagal: {e}");
            let _ = ready.send(false).await;
            return result;
        }
    };
    result.connected = true;
    let _ = ready.send(true).await;
    let (_sink, mut stream) = ws.split();
    let mut last = 0u64;
    loop {
        let next = tokio::select! {
            next = stream.next() => next,
            _ = stop.changed() => break,
        };
        match next {
            Some(Ok(Message::Text(text))) => {
                let received = now_us();
                let Ok(env) = serde_json::from_str::<Envelope>(&text) else {
                    result.errors += 1;
                    continue;
                };
                let class = class(&env.topic);
                if last > 0 && class == 0 {
                    result.max_gap_us = result.max_gap_us.max(received - last);
                }
                if class == 0 {
                    last = received;
                }
                let latency = received.saturating_sub(env.at).min(u64::from(u32::MAX)) as u32;
                result.samples[class].push(latency);
                match result.seq.iter_mut().find(|(t, _)| *t == env.topic) {
                    Some((_, track)) => track.see(env.seq, received),
                    None => {
                        let mut track = SeqTrack::default();
                        track.see(env.seq, received);
                        result.seq.push((env.topic, track));
                    }
                }
            }
            Some(Ok(Message::Close(frame))) => {
                match frame.map(|f| u16::from(f.code)) {
                    Some(4008) => result.closed_4008 += 1,
                    _ => result.closed_other += 1,
                }
                break;
            }
            Some(Ok(_)) => {}
            Some(Err(_)) => {
                result.errors += 1;
                break;
            }
            None => {
                result.closed_other += 1;
                break;
            }
        }
    }
    result
}

async fn slow_connection(url: String, deadline_us: u64) -> serde_json::Value {
    let Ok((ws, _)) = tokio_tungstenite::connect_async(&url).await else {
        return json!({"connected": false});
    };
    sleep_until_us(deadline_us).await;
    let (_sink, mut stream) = ws.split();
    let mut drained = 0u64;
    let mut code = None;
    while let Ok(Some(Ok(msg))) =
        tokio::time::timeout(Duration::from_secs(5), stream.next()).await
    {
        match msg {
            Message::Close(frame) => {
                code = frame.map(|f| u16::from(f.code));
                break;
            }
            _ => drained += 1,
        }
    }
    json!({"connected": true, "drained_before_close": drained, "close_code": code})
}

fn percentiles(samples: &[Vec<u32>]) -> serde_json::Value {
    let mut h = Histogram::<u64>::new_with_bounds(1, 600_000_000, 3).expect("histogram");
    for s in samples.iter().flatten() {
        let _ = h.record(u64::from(*s).max(1));
    }
    let ms = |v: u64| (v as f64 / 1000.0 * 100.0).round() / 100.0;
    json!({
        "count": h.len(),
        "p50_ms": ms(h.value_at_quantile(0.50)),
        "p95_ms": ms(h.value_at_quantile(0.95)),
        "p99_ms": ms(h.value_at_quantile(0.99)),
        "max_ms": ms(h.max()),
    })
}


pub async fn run() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let nodes: Vec<String> = env("PROBE_NODE_URLS", "ws://node1:8080,ws://node2:8080,ws://node3:8080")
        .split(',')
        .map(str::to_owned)
        .collect();
    let total: usize = env_num("PROBE_CONNECTIONS", STUDENTS + STAFF);
    let duration = Duration::from_secs(env_num("PROBE_DURATION_SECS", 600));
    let slow = env("PROBE_SLOW", "false") == "true";
    let client = client(&url).await?;

    let (ready_tx, mut ready_rx) = mpsc::channel(total + 1);
    let (stop_tx, stop_rx) = watch::channel(false);
    let gate = Arc::new(Semaphore::new(200));
    let begun = now_us();
    let tasks: Vec<_> = (0..total)
        .map(|i| {
            let node = &nodes[i % nodes.len()];
            let ws_url = format!("{node}/ws?topics={}", topics_of_connection(i).join(","));
            tokio::spawn(connection(
                ws_url,
                Arc::clone(&gate),
                ready_tx.clone(),
                stop_rx.clone(),
            ))
        })
        .collect();
    drop(ready_tx);
    let (mut connected, mut failed) = (0usize, 0usize);
    // Setiap tugas memegang pengirim sampai selesai: hitung laporan, bukan menunggu kanal tertutup.
    while connected + failed < total {
        match ready_rx.recv().await {
            Some(true) => connected += 1,
            Some(false) => failed += 1,
            None => break,
        }
    }
    let connect_secs = (now_us() - begun) as f64 / 1e6;
    eprintln!("{connected} tersambung, {failed} gagal, {connect_secs:.1} s");

    // Node berlangganan saat koneksi tiba; beri waktu SUBSCRIBE selesai sebelum event pertama.
    let start_us = now_us() + 5_000_000;
    let window = RunWindow {
        start_us,
        until_us: start_us + duration.as_micros() as u64,
    };
    let _: () = client
        .set(
            RUN_KEY,
            serde_json::to_string(&window)?,
            Some(Expiration::EX(3_600)),
            None,
            false,
        )
        .await?;
    let slow_task = slow.then(|| {
        let url = format!(
            "{}/ws?topics={}",
            nodes[0],
            topics_of_connection(STUDENTS).join(",")
        );
        tokio::spawn(slow_connection(url, window.until_us))
    });

    let clock = tokio::spawn(max_clock_jump_us(window.until_us + 3_000_000));
    sleep_until_us(window.until_us + 3_000_000).await;
    let _ = stop_tx.send(true);
    let mut samples: [Vec<Vec<u32>>; 3] = Default::default();
    let mut seq = SeqTrack::default();
    let mut fills: Vec<Vec<u32>> = Vec::new();
    let (mut lost, mut channels) = (0u64, 0u64);
    let (mut closed_4008, mut closed_other, mut errors) = (0u64, 0u64, 0u64);
    let mut max_gap_us = 0u64;
    for task in tasks {
        let Ok(r) = task.await else { continue };
        for (c, s) in r.samples.into_iter().enumerate() {
            samples[c].push(s);
        }
        for (_, track) in r.seq {
            channels += 1;
            lost += track.missing.len() as u64;
            seq.reordered += track.reordered;
            seq.duplicates += track.duplicates;
            seq.before_first += track.before_first;
            seq.resets += track.resets;
            fills.push(track.fill_us);
        }
        closed_4008 += r.closed_4008;
        closed_other += r.closed_other;
        errors += r.errors;
        max_gap_us = max_gap_us.max(r.max_gap_us);
    }
    let latency: serde_json::Map<String, serde_json::Value> = CLASSES
        .iter()
        .zip(samples.iter())
        .map(|(name, s)| ((*name).to_owned(), percentiles(s)))
        .collect();
    let all: Vec<Vec<u32>> = samples.into_iter().flatten().collect();
    let slow_result = match slow_task {
        Some(task) => task.await.unwrap_or(serde_json::Value::Null),
        None => serde_json::Value::Null,
    };
    println!(
        "{}",
        json!({
            "mode": "loadgen", "connections": total, "connected": connected,
            "connect_failed": failed, "connect_secs": connect_secs,
            "duration_secs": duration.as_secs(),
            "latency_all": percentiles(&all), "latency": latency,
            "seq": {"channel_views": channels, "lost": lost, "reordered": seq.reordered,
                    "duplicates": seq.duplicates, "before_first": seq.before_first,
                    "resets": seq.resets, "gap_fill": percentiles(&fills)},
            "closed_4008": closed_4008, "closed_other": closed_other, "errors": errors,
            "max_gap_exam_staff_ms": max_gap_us / 1000,
            "slow_consumer": slow_result,
            "max_clock_jump_ms": clock.await.unwrap_or(u64::MAX) / 1000,
        })
    );
    Ok(())
}
