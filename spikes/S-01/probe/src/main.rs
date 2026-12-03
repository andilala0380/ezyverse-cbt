//! S-01: memeriksa kebocoran konteks `app.tenant_id` di bawah beban, lewat PgBouncer mode transaksi
//! atau langsung ke PostgreSQL. Satu baris JSON ringkasan ke stdout.
//!
//! Variabel: PROBE_URL, PROBE_SCENARIO, PROBE_WORKERS (50), PROBE_OPS (1000000),
//! PROBE_CACHE (`default` | `0`), PROBE_LOCAL (`true` | `false`; `false` = kontrol negatif),
//! PROBE_EXTRA_FLOAT_DIGITS (`default` = bawaan sqlx `2` | `none` = tidak dikirim saat startup),
//! PROBE_SET_CONFIG (`true` | `false` = transaksi baca tanpa set_config, hanya untuk mengukur biayanya),
//! PROBE_DROP (`false` | `true` = transaksi rollback/galat di-drop tanpa ROLLBACK eksplisit).

use std::collections::BTreeMap;
use std::str::FromStr;
use std::time::Instant;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Row};
use uuid::Uuid;

const TENANTS: [Uuid; 2] = [
    Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001),
    Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001),
];
const ROWS_PER_TENANT: i64 = 100;

#[derive(Default)]
struct Stats {
    ops: u64,
    read_tx: u64,
    rows_own: u64,
    rows_foreign: u64,
    rows_own_short: u64,
    noctx_checks: u64,
    noctx_setting_leaks: u64,
    noctx_row_leaks: u64,
    rollback_ops: u64,
    error_ops: u64,
    insert_denied: u64,
    insert_allowed: u64,
    errors: BTreeMap<String, u64>,
    latencies_us: Vec<u32>,
}

impl Stats {
    fn merge(&mut self, o: Stats) {
        self.ops += o.ops;
        self.read_tx += o.read_tx;
        self.rows_own += o.rows_own;
        self.rows_foreign += o.rows_foreign;
        self.rows_own_short += o.rows_own_short;
        self.noctx_checks += o.noctx_checks;
        self.noctx_setting_leaks += o.noctx_setting_leaks;
        self.noctx_row_leaks += o.noctx_row_leaks;
        self.rollback_ops += o.rollback_ops;
        self.error_ops += o.error_ops;
        self.insert_denied += o.insert_denied;
        self.insert_allowed += o.insert_allowed;
        for (k, v) in o.errors {
            *self.errors.entry(k).or_default() += v;
        }
        self.latencies_us.extend(o.latencies_us);
    }

    fn error(&mut self, e: &sqlx::Error) {
        let key = match e.as_database_error() {
            Some(d) => format!(
                "{}: {}",
                d.code().as_deref().unwrap_or("-"),
                // Nomor statement sqlx (sqlx_s_N) disamakan agar galat sejenis terkumpul.
                d.message()
                    .split(|c: char| c.is_ascii_digit())
                    .collect::<Vec<_>>()
                    .join("N")
            ),
            // Galat non-database (mis. decode kolom): angka disamakan agar sejenis terkumpul.
            None => format!("{e}")
                .split(|c: char| c.is_ascii_digit())
                .collect::<Vec<_>>()
                .join("N"),
        };
        *self.errors.entry(key).or_default() += 1;
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

#[tokio::main]
async fn main() {
    let url = std::env::var("PROBE_URL").expect("PROBE_URL wajib");
    let scenario = env("PROBE_SCENARIO", "-");
    let workers: u64 = env("PROBE_WORKERS", "50").parse().expect("PROBE_WORKERS");
    let ops: u64 = env("PROBE_OPS", "1000000").parse().expect("PROBE_OPS");
    let cache = env("PROBE_CACHE", "default");
    let local: bool = env("PROBE_LOCAL", "true").parse().expect("PROBE_LOCAL");
    let efd = env("PROBE_EXTRA_FLOAT_DIGITS", "default");
    let set_config: bool = env("PROBE_SET_CONFIG", "true").parse().expect("PROBE_SET_CONFIG");
    let drop_tx: bool = env("PROBE_DROP", "false").parse().expect("PROBE_DROP");
    let mode = Mode { local, set_config, drop_tx };

    let mut opts = PgConnectOptions::from_str(&url).expect("PROBE_URL tidak valid");
    if cache == "0" {
        opts = opts.statement_cache_capacity(0);
    }
    if efd == "none" {
        opts = opts.extra_float_digits(None);
    }
    let connect = PgPoolOptions::new()
        .max_connections(workers as u32)
        .min_connections(workers as u32)
        .connect_with(opts)
        .await;
    let pool = match connect {
        Ok(p) => p,
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({"scenario": scenario, "ok": false, "connect_error": e.to_string()})
            );
            return;
        }
    };
    let server_version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(&pool)
        .await
        .unwrap_or_else(|e| format!("galat: {e}"));

    let start = Instant::now();
    let mut handles = Vec::new();
    for w in 0..workers {
        let pool = pool.clone();
        let quota = ops / workers + u64::from(w < ops % workers);
        handles.push(tokio::spawn(worker(pool, w, quota, mode)));
    }
    let mut total = Stats::default();
    // Worker yang panic (mis. di dalam sqlx) dihitung; statistiknya hilang, worker lain berlanjut.
    let mut worker_panics = 0u64;
    for h in handles {
        match h.await {
            Ok(s) => total.merge(s),
            Err(_) => worker_panics += 1,
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    total.latencies_us.sort_unstable();
    let pct = |p: f64| -> u32 {
        let l = &total.latencies_us;
        if l.is_empty() {
            0
        } else {
            l[((l.len() - 1) as f64 * p).round() as usize]
        }
    };
    let leaks = total.rows_foreign + total.noctx_setting_leaks + total.noctx_row_leaks + total.insert_allowed;
    println!(
        "{}",
        serde_json::json!({
            "scenario": scenario,
            "ok": true,
            "server_version": server_version,
            "workers": workers,
            "cache": cache,
            "local": local,
            "extra_float_digits": efd,
            "set_config": set_config,
            "drop_tx": drop_tx,
            "ops": total.ops,
            "read_tx": total.read_tx,
            "rows_own": total.rows_own,
            "rows_foreign": total.rows_foreign,
            "rows_own_short": total.rows_own_short,
            "noctx_checks": total.noctx_checks,
            "noctx_setting_leaks": total.noctx_setting_leaks,
            "noctx_row_leaks": total.noctx_row_leaks,
            "rollback_ops": total.rollback_ops,
            "error_ops": total.error_ops,
            "insert_denied": total.insert_denied,
            "insert_allowed": total.insert_allowed,
            "leaks": leaks,
            "worker_panics": worker_panics,
            "errors": total.errors,
            "elapsed_s": (elapsed * 100.0).round() / 100.0,
            "ops_per_s": (total.ops as f64 / elapsed).round(),
            "p50_us": pct(0.50),
            "p95_us": pct(0.95),
            "p99_us": pct(0.99),
            "max_us": total.latencies_us.last().copied().unwrap_or(0),
        })
    );
}

#[derive(Clone, Copy)]
struct Mode {
    local: bool,
    set_config: bool,
    drop_tx: bool,
}

async fn worker(pool: PgPool, w: u64, quota: u64, mode: Mode) -> Stats {
    let mut s = Stats {
        latencies_us: Vec::with_capacity(quota as usize),
        ..Stats::default()
    };
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (w + 1).wrapping_mul(0xBF58_476D_1CE9_E4B9));
    let set_sql = if mode.local {
        "SELECT set_config('app.tenant_id', $1, true)"
    } else {
        "SELECT set_config('app.tenant_id', $1, false)"
    };
    for _ in 0..quota {
        let r = rng.next();
        let tenant = TENANTS[(r >> 32) as usize % 2];
        let kind = r % 100;
        let t0 = Instant::now();
        let result = match kind {
            0..85 => read_tx(&pool, set_sql, mode, tenant, &mut s).await,
            85..90 => no_context(&pool, &mut s).await,
            90..95 => rollback_tx(&pool, set_sql, mode, tenant, &mut s).await,
            95..98 => error_tx(&pool, set_sql, mode, tenant, &mut s).await,
            _ => cross_insert(&pool, set_sql, tenant, &mut s).await,
        };
        s.latencies_us.push(t0.elapsed().as_micros().min(u32::MAX as u128) as u32);
        s.ops += 1;
        if let Err(e) = result {
            s.error(&e);
        }
    }
    s
}

/// Transaksi biasa: konteks diisi, lalu SELECT tanpa filter tenant_id (hanya RLS yang menyaring).
async fn read_tx(pool: &PgPool, set_sql: &'static str, mode: Mode, tenant: Uuid, s: &mut Stats) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    if mode.set_config {
        sqlx::query(set_sql).bind(tenant.to_string()).execute(&mut *tx).await?;
    }
    let rows = sqlx::query("SELECT tenant_id, count(*) AS n FROM spike_rows GROUP BY tenant_id")
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    s.read_tx += 1;
    let mut own = 0;
    for row in rows {
        let t: Uuid = row.try_get("tenant_id")?;
        let n: i64 = row.try_get("n")?;
        if t == tenant {
            own += n;
        } else {
            s.rows_foreign += n as u64;
        }
    }
    s.rows_own += own as u64;
    if own != ROWS_PER_TENANT {
        s.rows_own_short += 1;
    }
    Ok(())
}

/// Tanpa transaksi dan tanpa konteks: harus 0 baris dan setting kosong.
async fn no_context(pool: &PgPool, s: &mut Stats) -> Result<(), sqlx::Error> {
    let row = sqlx::query(
        "SELECT coalesce(current_setting('app.tenant_id', true), '') AS ctx, \
         (SELECT count(*) FROM spike_rows) AS n",
    )
    .fetch_one(pool)
    .await?;
    s.noctx_checks += 1;
    let ctx: String = row.try_get("ctx")?;
    let n: i64 = row.try_get("n")?;
    if !ctx.is_empty() {
        s.noctx_setting_leaks += 1;
    }
    if n != 0 {
        s.noctx_row_leaks += 1;
    }
    Ok(())
}

/// Konteks diisi lalu dibatalkan.
async fn rollback_tx(pool: &PgPool, set_sql: &'static str, mode: Mode, tenant: Uuid, s: &mut Stats) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(set_sql).bind(tenant.to_string()).execute(&mut *tx).await?;
    sqlx::query("SELECT count(*) FROM spike_rows").execute(&mut *tx).await?;
    // Drop tanpa ROLLBACK: sqlx mengirim ROLLBACK sebelum koneksi dipakai lagi.
    if mode.drop_tx {
        drop(tx);
    } else {
        tx.rollback().await?;
    }
    s.rollback_ops += 1;
    Ok(())
}

/// Galat di tengah transaksi (pembagian nol), lalu rollback.
async fn error_tx(pool: &PgPool, set_sql: &'static str, mode: Mode, tenant: Uuid, s: &mut Stats) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(set_sql).bind(tenant.to_string()).execute(&mut *tx).await?;
    let failed = sqlx::query("SELECT 1 / (count(*) - count(*)) FROM spike_rows")
        .execute(&mut *tx)
        .await;
    if mode.drop_tx {
        drop(tx);
    } else {
        tx.rollback().await?;
    }
    match failed {
        Err(e) if e.as_database_error().and_then(|d| d.code()).as_deref() == Some("22012") => {
            s.error_ops += 1;
            Ok(())
        }
        Err(e) => Err(e),
        Ok(_) => Err(sqlx::Error::Protocol("pembagian nol tidak gagal".into())),
    }
}

/// INSERT dengan tenant_id tenant lain: WITH CHECK harus menolak (42501).
async fn cross_insert(pool: &PgPool, set_sql: &'static str, tenant: Uuid, s: &mut Stats) -> Result<(), sqlx::Error> {
    let other = if tenant == TENANTS[0] { TENANTS[1] } else { TENANTS[0] };
    let mut tx = pool.begin().await?;
    sqlx::query(set_sql).bind(tenant.to_string()).execute(&mut *tx).await?;
    let inserted = sqlx::query("INSERT INTO spike_rows (tenant_id, id, payload) VALUES ($1, gen_random_uuid(), 'lintas')")
        .bind(other)
        .execute(&mut *tx)
        .await;
    tx.rollback().await?;
    match inserted {
        Err(e) if e.as_database_error().and_then(|d| d.code()).as_deref() == Some("42501") => {
            s.insert_denied += 1;
            Ok(())
        }
        Err(e) => Err(e),
        Ok(_) => {
            s.insert_allowed += 1;
            Ok(())
        }
    }
}
