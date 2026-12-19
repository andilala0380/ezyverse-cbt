//! F0-20: antrean job (BE §12, Q-048), penjadwal (Q-049), dan partisi bulanan (BE §10.4, Q-045)
//! dengan PostgreSQL 18 asli lewat testcontainers. Data dan password sintetis.

use std::time::Duration;

use application::ports::jobs::{
    DueSchedule, FailOutcome, JobQueue, NewJob, PartitionMaintenance, ScheduledRun,
};
use domain::tenant::TenantId;
use infrastructure::postgres::{PgJobQueue, PgPartitionMaintenance, connect_pool};
use sqlx::postgres::PgPool;
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const LEASE: Duration = Duration::from_secs(60);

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

    async fn queue(&self) -> PgJobQueue {
        PgJobQueue::new(self.pool("ezcbt_worker").await)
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
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';
         ALTER ROLE ezcbt_worker PASSWORD 'uji-ezcbt_worker';",
    )
    .execute(&mut su)
    .await
    .expect("password");
    let migrator = connect_pool(&db.url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    sqlx::raw_sql(SEED_TENANTS)
        .execute(&mut su)
        .await
        .expect("seed tenant");
    // Jadwal bawaan migrasi dinonaktifkan agar tes antrean tidak terganggu job terjadwal.
    sqlx::raw_sql("UPDATE job_schedules SET enabled = false")
        .execute(&mut su)
        .await
        .expect("nonaktifkan jadwal");
    db
}

fn job(kind: &str, dedupe_key: Option<&str>) -> NewJob {
    NewJob {
        id: Uuid::now_v7(),
        tenant_id: Some(A),
        kind: kind.into(),
        payload: serde_json::json!({ "n": 1 }),
        dedupe_key: dedupe_key.map(Into::into),
        run_at: None,
    }
}

fn kinds(names: &[&str]) -> Vec<String> {
    names.iter().map(|k| (*k).to_owned()).collect()
}

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned())
}

#[derive(Debug)]
struct Row {
    status: String,
    attempts: i32,
    locked_by: Option<String>,
    last_error: Option<String>,
    run_in_secs: f64,
}

async fn row(su: &mut PgConnection, id: Uuid) -> Row {
    let (status, attempts, locked_by, last_error, run_in_secs) = sqlx::query_as(
        "SELECT status, attempts, locked_by, last_error,
                EXTRACT(EPOCH FROM run_at - now())::float8 AS run_in_secs
         FROM jobs WHERE id = $1",
    )
    .bind(id)
    .fetch_one(su)
    .await
    .expect("baris job");
    Row {
        status,
        attempts,
        locked_by,
        last_error,
        run_in_secs,
    }
}

#[tokio::test]
async fn dedupe_key_sama_hanya_satu_job() {
    let db = setup().await;
    let queue = db.queue().await;
    assert!(
        queue
            .enqueue(job("uji", Some("uji:1")))
            .await
            .expect("pertama")
    );
    assert!(
        !queue
            .enqueue(job("uji", Some("uji:1")))
            .await
            .expect("kedua")
    );
    // Tanpa dedupe_key tidak ada batas.
    assert!(queue.enqueue(job("uji", None)).await.expect("tanpa kunci"));
    assert!(queue.enqueue(job("uji", None)).await.expect("tanpa kunci"));
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs")
        .fetch_one(&mut db.su().await)
        .await
        .expect("hitung");
    assert_eq!(total, 3);
}

#[tokio::test]
async fn claim_hanya_job_siap_dengan_kind_dikenal() {
    let db = setup().await;
    let queue = db.queue().await;
    let siap = job("uji", None);
    let siap_id = siap.id;
    queue.enqueue(siap).await.expect("siap");
    let nanti = NewJob {
        run_at: Some(time::OffsetDateTime::now_utc() + time::Duration::hours(1)),
        ..job("uji", None)
    };
    queue.enqueue(nanti).await.expect("nanti");
    queue.enqueue(job("lain", None)).await.expect("kind lain");

    let claimed = queue
        .claim("w1", &kinds(&["uji"]), 10, LEASE)
        .await
        .expect("claim");
    assert_eq!(claimed.len(), 1);
    let c = &claimed[0];
    assert_eq!(c.id, siap_id);
    assert_eq!(c.tenant_id, Some(A));
    assert_eq!(c.payload, serde_json::json!({ "n": 1 }));
    assert_eq!((c.attempts, c.max_attempts), (1, 5));

    let r = row(&mut db.su().await, siap_id).await;
    assert_eq!(
        (r.status.as_str(), r.locked_by.as_deref()),
        ("running", Some("w1"))
    );
    // Job yang sudah running tidak diambil lagi.
    assert!(
        queue
            .claim("w2", &kinds(&["uji", "lain"]), 10, LEASE)
            .await
            .expect("claim kedua")
            .iter()
            .all(|j| j.kind == "lain")
    );
}

#[tokio::test]
async fn claim_bersamaan_tidak_pernah_mengambil_job_yang_sama() {
    let db = setup().await;
    let queue = db.queue().await;
    for _ in 0..60 {
        queue.enqueue(job("uji", None)).await.expect("enqueue");
    }
    let mut tasks = Vec::new();
    for w in 0..3 {
        let q = db.queue().await;
        tasks.push(tokio::spawn(async move {
            let mut ids = Vec::new();
            loop {
                let batch = q
                    .claim(&format!("w{w}"), &kinds(&["uji"]), 7, LEASE)
                    .await
                    .expect("claim");
                if batch.is_empty() {
                    break ids;
                }
                ids.extend(batch.into_iter().map(|j| j.id));
            }
        }));
    }
    let mut all = Vec::new();
    for t in tasks {
        all.extend(t.await.expect("task"));
    }
    let total = all.len();
    all.sort();
    all.dedup();
    assert_eq!((total, all.len()), (60, 60));
}

#[tokio::test]
async fn selesai_dan_gagal_hanya_oleh_pemilik_lease() {
    let db = setup().await;
    let queue = db.queue().await;
    let mut su = db.su().await;
    queue.enqueue(job("uji", None)).await.expect("enqueue");
    let id = queue
        .claim("w1", &kinds(&["uji"]), 1, LEASE)
        .await
        .expect("claim")[0]
        .id;

    assert!(!queue.complete(id, "w2").await.expect("bukan pemilik"));
    assert_eq!(
        queue
            .fail(id, "w2", "x", Duration::from_secs(30))
            .await
            .expect("bukan pemilik"),
        FailOutcome::LeaseLost
    );
    assert!(
        queue
            .extend_lease(id, "w1", LEASE)
            .await
            .expect("perpanjang")
    );
    assert!(
        !queue
            .extend_lease(id, "w2", LEASE)
            .await
            .expect("perpanjang")
    );
    assert!(queue.complete(id, "w1").await.expect("pemilik"));

    let r = row(&mut su, id).await;
    assert_eq!((r.status.as_str(), r.locked_by), ("succeeded", None));
    assert!(!queue.complete(id, "w1").await.expect("sudah selesai"));
}

#[tokio::test]
async fn gagal_dicoba_lagi_dengan_backoff_lalu_failed_setelah_max_attempts() {
    let db = setup().await;
    let queue = db.queue().await;
    let mut su = db.su().await;
    let new = job("uji", None);
    let id = new.id;
    queue.enqueue(new).await.expect("enqueue");
    sqlx::query("UPDATE jobs SET max_attempts = 2 WHERE id = $1")
        .bind(id)
        .execute(&mut su)
        .await
        .expect("max_attempts");

    queue
        .claim("w1", &kinds(&["uji"]), 1, LEASE)
        .await
        .expect("claim 1");
    let outcome = queue
        .fail(id, "w1", "galat pertama", Duration::from_secs(30))
        .await
        .expect("gagal 1");
    assert!(
        matches!(outcome, FailOutcome::Retrying { .. }),
        "{outcome:?}"
    );
    let r = row(&mut su, id).await;
    assert_eq!((r.status.as_str(), r.attempts), ("queued", 1));
    assert_eq!(r.last_error.as_deref(), Some("galat pertama"));
    assert!((29.0..=31.0).contains(&r.run_in_secs), "{r:?}");
    // Belum jatuh tempo: tidak diambil.
    assert!(
        queue
            .claim("w1", &kinds(&["uji"]), 1, LEASE)
            .await
            .expect("claim")
            .is_empty()
    );

    sqlx::query("UPDATE jobs SET run_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut su)
        .await
        .expect("majukan");
    queue
        .claim("w1", &kinds(&["uji"]), 1, LEASE)
        .await
        .expect("claim 2");
    assert_eq!(
        queue
            .fail(id, "w1", "galat kedua", Duration::from_secs(60))
            .await
            .expect("gagal 2"),
        FailOutcome::Failed
    );
    let r = row(&mut su, id).await;
    assert_eq!((r.status.as_str(), r.attempts), ("failed", 2));
    assert_eq!(r.last_error.as_deref(), Some("galat kedua"));
}

#[tokio::test]
async fn lease_habis_kembali_ke_antrean_atau_failed() {
    let db = setup().await;
    let queue = db.queue().await;
    let mut su = db.su().await;
    let a = job("uji", None);
    let b = job("akhir", None);
    let (a_id, b_id) = (a.id, b.id);
    queue.enqueue(a).await.expect("a");
    queue.enqueue(b).await.expect("b");
    sqlx::query("UPDATE jobs SET max_attempts = 1 WHERE id = $1")
        .bind(b_id)
        .execute(&mut su)
        .await
        .expect("max_attempts");
    queue
        .claim(
            "mati",
            &kinds(&["uji", "akhir"]),
            10,
            Duration::from_millis(1),
        )
        .await
        .expect("claim");
    tokio::time::sleep(Duration::from_millis(20)).await;

    let report = queue.requeue_expired().await.expect("requeue");
    assert_eq!(report.requeued, 1);
    let failed: Vec<&str> = report.failed.iter().map(|j| j.kind.as_str()).collect();
    assert_eq!(failed, ["akhir"]);
    let r = row(&mut su, a_id).await;
    assert_eq!(
        (r.status.as_str(), r.attempts, r.locked_by),
        ("queued", 1, None)
    );
    assert_eq!(row(&mut su, b_id).await.status, "failed");
    // Worker mati tidak bisa lagi menyelesaikan job yang lease-nya habis.
    assert!(!queue.complete(a_id, "mati").await.expect("complete"));
    let again = queue
        .claim("w2", &kinds(&["uji"]), 1, LEASE)
        .await
        .expect("claim ulang");
    assert_eq!((again[0].id, again[0].attempts), (a_id, 2));
}

#[tokio::test]
async fn jadwal_jatuh_tempo_menjadi_tepat_satu_job_dan_maju() {
    let db = setup().await;
    let mut su = db.su().await;
    sqlx::raw_sql(
        "INSERT INTO job_schedules (kind, tenant_id, cron, next_run_at)
         VALUES ('uji_jadwal', NULL, '*/5 * * * *', now() - interval '1 minute'),
                ('uji_mati', NULL, '*/5 * * * *', now() - interval '1 minute')",
    )
    .execute(&mut su)
    .await
    .expect("jadwal");
    sqlx::raw_sql("UPDATE job_schedules SET enabled = false WHERE kind = 'uji_mati'")
        .execute(&mut su)
        .await
        .expect("nonaktif");

    fn planner(s: &DueSchedule) -> Option<ScheduledRun> {
        Some(ScheduledRun {
            dedupe_key: format!("{}:{}", s.kind, s.due_at.unix_timestamp()),
            next_run_at: s.now + time::Duration::minutes(5),
        })
    }
    let mut tasks = Vec::new();
    for _ in 0..3 {
        let q = db.queue().await;
        tasks.push(tokio::spawn(async move {
            q.fire_due_schedules(&planner).await.expect("jadwal")
        }));
    }
    let mut fired = Vec::new();
    for t in tasks {
        fired.extend(t.await.expect("task"));
    }
    assert_eq!(fired.iter().filter(|f| f.created).count(), 1, "{fired:?}");
    assert!(fired.iter().all(|f| f.kind == "uji_jadwal"));

    let (jobs, advanced): (i64, bool) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM jobs WHERE kind = 'uji_jadwal'),
                (SELECT next_run_at > now() FROM job_schedules WHERE kind = 'uji_jadwal')",
    )
    .fetch_one(&mut su)
    .await
    .expect("periksa");
    assert_eq!((jobs, advanced), (1, true));
    // Tidak jatuh tempo lagi.
    assert!(
        db.queue()
            .await
            .fire_due_schedules(&planner)
            .await
            .expect("ulang")
            .is_empty()
    );
}

#[tokio::test]
async fn lag_per_kind_dari_job_tertua_yang_jatuh_tempo() {
    let db = setup().await;
    let queue = db.queue().await;
    let lama = NewJob {
        run_at: Some(time::OffsetDateTime::now_utc() - time::Duration::seconds(90)),
        ..job("uji", None)
    };
    queue.enqueue(lama).await.expect("lama");
    queue.enqueue(job("uji", None)).await.expect("baru");
    let lags = queue.lag_seconds().await.expect("lag");
    assert_eq!(lags.len(), 1);
    assert_eq!(lags[0].0, "uji");
    assert!((89.0..=100.0).contains(&lags[0].1), "{lags:?}");
}

#[tokio::test]
async fn hak_akses_antrean_dan_fungsi_partisi() {
    let db = setup().await;
    let app = db.pool("ezcbt_app").await;
    let worker = db.pool("ezcbt_worker").await;

    let err = sqlx::query("SELECT count(*) FROM jobs")
        .execute(&app)
        .await
        .expect_err("app tidak boleh membaca jobs");
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"));
    let err = sqlx::query("SELECT ensure_monthly_partitions(3)")
        .execute(&app)
        .await
        .expect_err("app tidak boleh memanggil fungsi partisi");
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"));
    let err = sqlx::query("SELECT count(*) FROM users")
        .execute(&worker)
        .await
        .expect_err("worker tidak boleh membaca tabel tenant");
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"));
    let err = sqlx::query("CREATE TABLE uji_ddl (id int)")
        .execute(&worker)
        .await
        .expect_err("worker tidak boleh DDL");
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"));

    let (owner, definer): (String, bool) = sqlx::query_as(
        "SELECT pg_get_userbyid(proowner)::text, prosecdef FROM pg_proc
         WHERE proname = 'ensure_monthly_partitions'",
    )
    .fetch_one(&mut db.su().await)
    .await
    .expect("pg_proc");
    assert_eq!((owner.as_str(), definer), ("ezcbt_owner", true));
}

#[tokio::test]
async fn partisi_bulan_berjalan_dan_tiga_bulan_berikutnya() {
    let db = setup().await;
    let migrator = db.pool("ezcbt_migrator").await;
    sqlx::raw_sql(
        "CREATE TABLE uji_log (
             tenant_id   uuid NOT NULL,
             id          uuid NOT NULL,
             created_at  timestamptz NOT NULL,
             PRIMARY KEY (tenant_id, id, created_at)
         ) PARTITION BY RANGE (created_at);
         CREATE TABLE uji_kunci_lain (
             id    uuid NOT NULL,
             mulai timestamptz NOT NULL
         ) PARTITION BY RANGE (mulai);
         GRANT SELECT, INSERT ON uji_log TO ezcbt_app;",
    )
    .execute(&migrator)
    .await
    .expect("tabel uji");

    let partitions = PgPartitionMaintenance::new(db.pool("ezcbt_worker").await);
    assert_eq!(
        partitions
            .ensure_monthly_partitions(3)
            .await
            .expect("pertama"),
        4
    );
    assert_eq!(
        partitions
            .ensure_monthly_partitions(3)
            .await
            .expect("kedua"),
        0
    );

    let mut su = db.su().await;
    let (actual, expected): (Vec<String>, Vec<String>) = sqlx::query_as(
        "SELECT
             ARRAY(SELECT c.relname::text FROM pg_inherits i JOIN pg_class c ON c.oid = i.inhrelid
                   WHERE i.inhparent = 'uji_log'::regclass ORDER BY c.relname),
             ARRAY(SELECT 'uji_log_p' || to_char(date_trunc('month', now() AT TIME ZONE 'UTC')
                                                 + make_interval(months => m), 'YYYYMM')
                   FROM generate_series(0, 3) AS m ORDER BY 1)",
    )
    .fetch_one(&mut su)
    .await
    .expect("partisi");
    assert_eq!(actual, expected);

    let (owners, others): (Vec<String>, i64) = sqlx::query_as(
        "SELECT
             ARRAY(SELECT DISTINCT pg_get_userbyid(c.relowner)::text FROM pg_inherits i
                   JOIN pg_class c ON c.oid = i.inhrelid WHERE i.inhparent = 'uji_log'::regclass),
             (SELECT count(*) FROM pg_inherits WHERE inhparent = 'uji_kunci_lain'::regclass)",
    )
    .fetch_one(&mut su)
    .await
    .expect("pemilik");
    assert_eq!((owners, others), (vec!["ezcbt_owner".to_owned()], 0));

    // Insert lewat tabel induk masuk ke partisi bulan berjalan.
    let app = db.pool("ezcbt_app").await;
    sqlx::query("INSERT INTO uji_log (tenant_id, id, created_at) VALUES ($1, $2, now())")
        .bind(A.as_uuid())
        .bind(Uuid::now_v7())
        .execute(&app)
        .await
        .expect("insert lewat induk");
}
