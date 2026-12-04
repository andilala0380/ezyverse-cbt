//! Konfigurasi, koneksi Dragonfly, dan tata letak kanal yang dipakai semua mode.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fred::clients::{Client, SubscriberClient};
use fred::interfaces::{ClientLike, LuaInterface};
use fred::types::{Builder, FromValue};
use fred::types::config::{Config, ReconnectPolicy, UnresponsiveConfig};
use serde::{Deserialize, Serialize};

pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

pub fn env_num<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Mikrodetik Unix. Semua kontainer berjalan di satu host, jadi jamnya sama.
pub fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as u64)
}

/// Tidur sampai jam dinding mencapai `at`. Tidur dipecah paling lama 1 detik: jam monotonik VM
/// Docker berhenti saat host suspend, sedangkan jam dinding terus berjalan.
pub async fn sleep_until_us(at: u64) {
    loop {
        let now = now_us();
        if at <= now {
            return;
        }
        tokio::time::sleep(Duration::from_micros((at - now).min(1_000_000))).await;
    }
}

/// Lompatan jam dinding terbesar (µs) di antara detak 1 detik sampai `until`. Nilai jauh di atas
/// 1 detik berarti host suspend atau proses tertahan: hasil run itu tidak sah.
pub async fn max_clock_jump_us(until: u64) -> u64 {
    let (mut last, mut worst) = (now_us(), 0);
    while last < until {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let now = now_us();
        worst = worst.max(now.saturating_sub(last));
        last = now;
    }
    worst
}

fn builder(url: &str) -> Res<Builder> {
    let mut builder = Builder::from_config(Config::from_url(url)?);
    // Sama dengan `infrastructure::dragonfly::connect` (F0-06, Q-035).
    builder.set_policy(ReconnectPolicy::default());
    let timeout = Duration::from_millis(env_num("PROBE_COMMAND_TIMEOUT_MS", 500));
    let capacity = env_num("PROBE_BROADCAST_CAPACITY", 32usize);
    builder.with_performance_config(|perf| {
        perf.default_command_timeout = timeout;
        perf.broadcast_channel_capacity = capacity;
    });
    // 0 = bawaan fred (tidak ada pemeriksaan koneksi tak responsif).
    let unresponsive_ms: u64 = env_num("PROBE_UNRESPONSIVE_MS", 0);
    if unresponsive_ms > 0 {
        builder.with_connection_config(|conn| {
            conn.unresponsive = UnresponsiveConfig {
                max_timeout: Some(Duration::from_millis(unresponsive_ms)),
                interval: Duration::from_millis((unresponsive_ms / 4).max(100)),
            };
        });
    }
    Ok(builder)
}

pub async fn client(url: &str) -> Res<Client> {
    let client = builder(url)?.build()?;
    client.init().await?;
    Ok(client)
}

pub async fn subscriber(url: &str) -> Res<SubscriberClient> {
    let client = builder(url)?.build_subscriber_client()?;
    client.init().await?;
    Ok(client)
}

/// Skrip Lua lewat `EVALSHA`, dimuat ulang saat Dragonfly menjawab `NOSCRIPT` (misalnya setelah
/// Dragonfly restart dan cache skrip hilang). Semua kunci yang disentuh skrip wajib ada di `keys`:
/// menurut dokumentasi Dragonfly, skrip secara bawaan hanya boleh menyentuh kunci yang dideklarasikan.
pub struct Script {
    body: &'static str,
    sha: tokio::sync::RwLock<String>,
    pub reloads: AtomicU64,
}

impl Script {
    pub async fn load(client: &Client, body: &'static str) -> Res<Self> {
        let sha: String = client.script_load(body).await?;
        Ok(Self {
            body,
            sha: tokio::sync::RwLock::new(sha),
            reloads: AtomicU64::new(0),
        })
    }

    pub async fn call<R: FromValue>(
        &self,
        client: &Client,
        keys: Vec<String>,
        args: Vec<String>,
    ) -> Res<R> {
        let sha = self.sha.read().await.clone();
        match client.evalsha(&sha, keys.clone(), args.clone()).await {
            Err(e) if e.to_string().contains("NOSCRIPT") => {
                self.reloads.fetch_add(1, Ordering::Relaxed);
                let new: String = client.script_load(self.body).await?;
                *self.sha.write().await = new.clone();
                Ok(client.evalsha(&new, keys, args).await?)
            }
            other => Ok(other?),
        }
    }
}

/// Profil beban (desain uji S-02, bukan angka produk).
pub const TENANTS: usize = 2;
pub const EXAMS: usize = 10;
pub const STUDENTS_PER_EXAM: usize = 490;
pub const STAFF_PER_EXAM: usize = 10;
pub const STUDENTS: usize = EXAMS * STUDENTS_PER_EXAM;
pub const STAFF: usize = EXAMS * STAFF_PER_EXAM;

pub fn tenant_of_exam(exam: usize) -> String {
    format!("t{}", exam * TENANTS / EXAMS)
}

/// Kanal BE §11.3.
pub fn exam_staff(exam: usize) -> (String, String) {
    (tenant_of_exam(exam), format!("exam:{exam}:staff"))
}
pub fn exam_students(exam: usize) -> (String, String) {
    (tenant_of_exam(exam), format!("exam:{exam}:students"))
}
pub fn user(student: usize) -> (String, String) {
    (
        tenant_of_exam(student / STUDENTS_PER_EXAM),
        format!("user:s{student}"),
    )
}
pub fn channel((tid, topic): &(String, String)) -> String {
    format!("t:{tid}:{topic}")
}

/// Kanal yang diikuti koneksi ke-`i` (0..STUDENTS siswa, lalu staf).
pub fn topics_of_connection(i: usize) -> Vec<String> {
    if i < STUDENTS {
        let exam = i / STUDENTS_PER_EXAM;
        vec![channel(&user(i)), channel(&exam_students(exam))]
    } else {
        let exam = (i - STUDENTS) % EXAMS;
        let tid = tenant_of_exam(exam);
        vec![format!("t:{tid}:staff"), channel(&exam_staff(exam))]
    }
}

/// Amplop event PRD §7.3 / BE §11.4. `at` di sini mikrodetik Unix saat event dibuat (produk
/// memakai RFC 3339); latensi = waktu terima − `at`.
#[derive(Serialize, Deserialize)]
pub struct Envelope {
    #[serde(rename = "type")]
    pub kind: String,
    pub tenant_id: String,
    pub topic: String,
    pub seq: i64,
    pub at: u64,
    pub data: serde_json::Value,
}

/// Kunci yang memberi tahu node kapan menerbitkan event: `{start_us, until_us}`.
pub const RUN_KEY: &str = "s02:run";

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct RunWindow {
    pub start_us: u64,
    pub until_us: u64,
}
