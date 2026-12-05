//! Kriteria penerimaan F0-20: 3 worker paralel tidak menjalankan job yang sama dua kali, dan
//! jadwal bawaan `partition_maintenance` membentuk partisi 3 bulan ke depan. PostgreSQL 18 asli
//! lewat testcontainers; data dan password sintetis.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use application::ports::jobs::{ClaimedJob, JobQueue, NewJob};
use infrastructure::postgres::{PgJobQueue, PgPartitionMaintenance, connect_pool};
use sqlx::postgres::PgPool;
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use tokio::sync::watch;
use uuid::Uuid;
use worker::partition::PartitionMaintenanceJob;
use worker::runner::{HandlerFuture, JobHandler, Runner, RunnerSettings};

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

struct Db {
    _container: ContainerAsync<GenericImage>,
    base: String,
}

impl Db {
    fn url(&self, user: &str) -> String {
        format!("postgres://{user}:uji-{user}@{}/ezcbt", self.base)
    }

    async fn pool(&self, user: &str) -> PgPool {
        connect_pool(&self.url(user), 4, 0).await.expect("pool")
    }

    async fn su(&self) -> PgConnection {
        PgConnection::connect(&self.url("postgres"))
            .await
            .expect("superuser")
    }
}

async fn setup() -> Db {
    let container = GenericImage::new("postgres", "18.7")
        .with_exposed_port(5432.tcp())
        .with_wait_for(WaitFor::message_on_stderr(
            "database system is ready to accept connections",
        ))
        .with_wait_for(WaitFor::message_on_stdout(
            "database system is ready to accept connections",
        ))
        .with_env_var("POSTGRES_PASSWORD", "uji-postgres")
        .with_env_var("POSTGRES_DB", "ezcbt")
        .start()
        .await
        .expect("kontainer postgres");
    let host = container.get_host().await.expect("host");
    let port = container.get_host_port_ipv4(5432).await.expect("port");
    let db = Db {
        _container: container,
        base: format!("{host}:{port}"),
    };
    let mut su = db.su().await;
    sqlx::raw_sql(BOOTSTRAP_SQL)
        .execute(&mut su)
        .await
        .expect("bootstrap");
    sqlx::raw_sql(
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_worker PASSWORD 'uji-ezcbt_worker';",
    )
    .execute(&mut su)
    .await
    .expect("password");
    let migrator = db.pool("ezcbt_migrator").await;
    MIGRATOR.run(&migrator).await.expect("migrasi");
    // Tabel berpartisi uji: belum ada tabel berpartisi asli di migrasi F0.
    sqlx::raw_sql(
        "CREATE TABLE uji_log (
             id          uuid NOT NULL,
             created_at  timestamptz NOT NULL,
             PRIMARY KEY (id, created_at)
         ) PARTITION BY RANGE (created_at)",
    )
    .execute(&migrator)
    .await
    .expect("tabel uji");
    db
}

/// Mencatat berapa kali setiap job dijalankan; job dengan `payload.gagal_sekali` gagal pada
/// percobaan pertama.
#[derive(Default)]
struct Counter {
    runs: Mutex<HashMap<Uuid, u32>>,
}

impl JobHandler for Counter {
    fn kind(&self) -> &'static str {
        "uji_hitung"
    }

    fn run(self: Arc<Self>, job: ClaimedJob) -> HandlerFuture {
        Box::pin(async move {
            if let Ok(mut runs) = self.runs.lock() {
                *runs.entry(job.id).or_default() += 1;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
            if job.payload["gagal_sekali"] == true && job.attempts == 1 {
                return Err("gagal pertama yang disengaja".into());
            }
            Ok(())
        })
    }
}

fn settings() -> RunnerSettings {
    RunnerSettings {
        poll_interval: Duration::from_millis(50),
        batch_size: 4,
        lease: Duration::from_secs(5),
    }
}

async fn wait_until(su: &mut PgConnection, sql: &str) {
    for _ in 0..600 {
        let done: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&mut *su)
            .await
            .expect("periksa");
        if done {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("tidak tercapai dalam 60 detik: {sql}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tiga_worker_paralel_menjalankan_setiap_job_tepat_sekali() {
    let db = setup().await;
    let mut su = db.su().await;
    let queue = PgJobQueue::new(db.pool("ezcbt_worker").await);
    let mut ids = Vec::new();
    for n in 0..200 {
        let id = Uuid::now_v7();
        ids.push(id);
        queue
            .enqueue(NewJob {
                id,
                tenant_id: None,
                kind: "uji_hitung".into(),
                payload: serde_json::json!({ "n": n, "gagal_sekali": n % 50 == 0 }),
                dedupe_key: None,
                run_at: None,
            })
            .await
            .expect("enqueue");
    }

    let counter = Arc::new(Counter::default());
    let (stop, stopped) = watch::channel(false);
    let mut runners = Vec::new();
    for w in 0..3 {
        let pool = db.pool("ezcbt_worker").await;
        let handlers: Vec<Arc<dyn JobHandler>> = vec![
            counter.clone() as Arc<dyn JobHandler>,
            Arc::new(PartitionMaintenanceJob::new(PgPartitionMaintenance::new(
                pool.clone(),
            ))),
        ];
        let runner = Runner::new(
            Arc::new(PgJobQueue::new(pool)),
            format!("uji-worker-{w}"),
            settings(),
            handlers,
        );
        let mut stopped = stopped.clone();
        runners.push(tokio::spawn(runner.run(async move {
            let _ = stopped.wait_for(|s| *s).await;
        })));
    }

    // 196 job selesai pada percobaan pertama; 4 job gagal sekali dan menunggu backoff 30 detik.
    wait_until(
        &mut su,
        "SELECT count(*) FILTER (WHERE status = 'succeeded') = 196
            AND count(*) FILTER (WHERE status = 'queued' AND attempts = 1
                                   AND last_error = 'gagal pertama yang disengaja') = 4
         FROM jobs WHERE kind = 'uji_hitung'",
    )
    .await;
    // Backoff dimajukan agar percobaan kedua berjalan sekarang.
    sqlx::raw_sql("UPDATE jobs SET run_at = now() WHERE kind = 'uji_hitung' AND status = 'queued'")
        .execute(&mut su)
        .await
        .expect("majukan backoff");
    wait_until(
        &mut su,
        "SELECT count(*) FILTER (WHERE status = 'succeeded') = 200 FROM jobs
         WHERE kind = 'uji_hitung'",
    )
    .await;
    // Jadwal bawaan migrasi (next_run_at = saat migrasi) sudah jatuh tempo sejak awal.
    wait_until(
        &mut su,
        "SELECT count(*) FILTER (WHERE status = 'succeeded') = 1 FROM jobs
         WHERE kind = 'partition_maintenance'",
    )
    .await;

    stop.send(true).expect("hentikan");
    for r in runners {
        tokio::time::timeout(Duration::from_secs(10), r)
            .await
            .expect("runner berhenti")
            .expect("runner tidak panik");
    }

    let runs = counter.runs.lock().expect("kunci").clone();
    assert_eq!(runs.len(), 200);
    for (n, id) in ids.iter().enumerate() {
        let expected = if n % 50 == 0 { 2 } else { 1 };
        assert_eq!(runs.get(id), Some(&expected), "job ke-{n}");
    }

    let (attempts_ok, by_workers): (bool, i64) = sqlx::query_as(
        "SELECT bool_and(attempts = CASE WHEN (payload->>'gagal_sekali')::bool THEN 2 ELSE 1 END),
                (SELECT count(*) FROM jobs WHERE status = 'running')
         FROM jobs WHERE kind = 'uji_hitung'",
    )
    .fetch_one(&mut su)
    .await
    .expect("percobaan");
    assert_eq!((attempts_ok, by_workers), (true, 0));

    // Satu job partition_maintenance walau 3 worker memeriksa jadwal yang sama.
    let (maintenance_jobs, partitions, next_hour): (i64, Vec<String>, f64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM jobs WHERE kind = 'partition_maintenance'),
                ARRAY(SELECT c.relname::text FROM pg_inherits i
                      JOIN pg_class c ON c.oid = i.inhrelid
                      WHERE i.inhparent = 'uji_log'::regclass ORDER BY c.relname),
                (SELECT EXTRACT(HOUR FROM next_run_at AT TIME ZONE 'UTC')::float8
                 FROM job_schedules WHERE kind = 'partition_maintenance')",
    )
    .fetch_one(&mut su)
    .await
    .expect("partisi");
    assert_eq!(maintenance_jobs, 1);
    assert_eq!(partitions.len(), 4, "{partitions:?}");
    assert_eq!(next_hour, 18.0);
}
