//! Kriteria penerimaan F2-06.1 (PRD PRC-10, NTF-04; BE §12, §13.2; Q-171 opsi a) dengan PostgreSQL
//! 18 asli: tiga worker mengumpulkan setiap peserta tepat sekali, yang lewat ≤ 2 menit tidak
//! tersentuh, dan tenant yang setelannya mati tidak diproses. Data dan password sintetis.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use application::auto_submit::CollectExpired;
use application::ports::auto_submit::ExpiredExams as _;
use application::ports::jobs::{JobQueue, NewJob};
use application::ports::realtime::{Event, EventPublisher};
use domain::tenant::TenantId;
use infrastructure::postgres::{PgExpiredExams, PgJobQueue, connect_pool};
use serde_json::Value;
use sqlx::postgres::PgPool;
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use tokio::sync::watch;
use uuid::Uuid;
use worker::auto_submit::{AutoSubmitJob, KIND};
use worker::runner::{JobHandler, Runner, RunnerSettings};

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: Uuid = Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001);
const B: Uuid = Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001);

const fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x0193b000_0000_7000_8000_000000000000 + n)
}
const GURU: Uuid = id(1);
const SLOT: Uuid = id(41);
/// Durasi 90 menit, sesinya mulai 5 jam lalu.
const UJIAN: Uuid = id(51);
/// Durasi 90 menit dengan Potong Waktu Keterlambatan, sesinya mulai 100 menit lalu.
const DIPOTONG: Uuid = id(52);
/// Sama dengan `UJIAN`, tetapi sudah dihapus.
const TERHAPUS: Uuid = id(53);

/// Peserta `UJIAN` yang waktunya habis, bergantian `berlangsung` dan `diblokir`.
const RAMAI: u128 = 60;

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

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut self.su().await)
            .await
            .expect("sql");
    }

    /// Status peserta `n` di tenant `tenant`.
    async fn status(&self, tenant: Uuid, n: u128) -> String {
        sqlx::query_scalar("SELECT status FROM exam_participants WHERE tenant_id = $1 AND id = $2")
            .bind(tenant)
            .bind(participant(n))
            .fetch_one(&mut self.su().await)
            .await
            .expect("peserta")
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
    db.exec(BOOTSTRAP_SQL).await;
    db.exec(
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';
         ALTER ROLE ezcbt_worker PASSWORD 'uji-ezcbt_worker';",
    )
    .await;
    MIGRATOR
        .run(&db.pool("ezcbt_migrator").await)
        .await
        .expect("migrasi");
    db.exec(SEED_TENANTS).await;
    for tenant in [A, B] {
        db.exec(&exams(tenant)).await;
    }
    db
}

const fn participant(n: u128) -> Uuid {
    id(0x3000 + n)
}
const fn student_user(n: u128) -> Uuid {
    id(0x1000 + n)
}

fn exams(tenant: Uuid) -> String {
    let (subject, kind, package, class) = (id(2), id(3), id(4), id(31));
    let mut sql = format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ('{tenant}', '{GURU}', 'guru-1', NULL, 'guru');
         INSERT INTO subjects (tenant_id, id, code, name)
         VALUES ('{tenant}', '{subject}', 'MTK', 'Matematika');
         INSERT INTO exam_types (tenant_id, id, code, name) VALUES ('{tenant}', '{kind}', 'PAS', 'PAS');
         INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                        exam_type_id, owner_id)
         VALUES ('{tenant}', '{package}', 'MTK-X-PAS-001', 'Paket', '{subject}', 10, '{kind}', '{GURU}');
         INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ('{tenant}', '{class}', 'X-1', 10);
         INSERT INTO exam_session_slots (tenant_id, id, name) VALUES ('{tenant}', '{SLOT}', 'Sesi 1');"
    );
    for (exam, title, late_cut, started, deleted) in [
        (UJIAN, "PAS Matematika", false, 300, "NULL"),
        (DIPOTONG, "PAS Susulan", true, 100, "NULL"),
        (TERHAPUS, "PAS Batal", false, 300, "now()"),
    ] {
        sql.push_str(&format!(
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by, late_cut, deleted_at)
             VALUES ('{tenant}', '{exam}', '{title}', '{subject}', '{kind}', '{package}', 90, 75,
                     '123456', '{GURU}', {late_cut}, {deleted});
             INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
             VALUES ('{tenant}', '{exam}', '{SLOT}', now() - interval '{started} minutes',
                     now() + interval '1 hour');"
        ));
    }
    sql
}

/// Peserta `n` di `exam` yang mulai `started_secs` detik lalu.
fn add(tenant: Uuid, n: u128, exam: Uuid, status: &str, started_secs: u32) -> String {
    let (user, student, participant) = (student_user(n), id(0x2000 + n), participant(n));
    let finished = if status == "selesai" { "now()" } else { "NULL" };
    format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ('{tenant}', '{user}', 'siswa-{n}', NULL, 'siswa');
         INSERT INTO students (tenant_id, id, user_id, name, class_id, session_slot_id,
                               card_password_enc)
         VALUES ('{tenant}', '{student}', '{user}', 'Siswa {n}', '{class}', '{SLOT}',
                 decode(repeat('00', 60), 'hex'));
         INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status, started_at,
                                        finished_at)
         VALUES ('{tenant}', '{participant}', '{exam}', '{student}', '{status}',
                 now() - interval '{started_secs} seconds', {finished});",
        class = id(31),
    )
}

const fn minutes(n: u32) -> u32 {
    n * 60
}

/// Event yang diterbitkan: tenant, jenis dan topiknya, dan datanya.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<(TenantId, String, Value)>>>);

impl EventPublisher for Recorder {
    async fn publish(&self, tenant: TenantId, event: &Event) {
        let to = format!("{}@{}", event.kind(), event.topic());
        self.0
            .lock()
            .expect("kunci")
            .push((tenant, to, event.data()));
    }
}

impl Recorder {
    fn take(&self) -> Vec<(TenantId, String, Value)> {
        std::mem::take(&mut *self.0.lock().expect("kunci"))
    }
}

/// Jumlah peserta di `system_notice` per topik.
fn announced(events: &[(TenantId, String, Value)]) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    for (_, to, data) in events {
        if let Some(topic) = to.strip_prefix("system_notice@") {
            assert_eq!(data["kind"], "auto_submit");
            *counts.entry(topic.to_owned()).or_default() += data["count"].as_u64().expect("count");
        }
    }
    counts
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
async fn tiga_worker_mengumpulkan_setiap_peserta_tepat_sekali() {
    let db = setup().await;
    db.exec(&format!(
        "UPDATE tenant_settings SET auto_submit_expired = true WHERE tenant_id = '{A}'"
    ))
    .await;
    let mut seed = String::new();
    for n in 0..RAMAI {
        let status = if n % 2 == 0 {
            "berlangsung"
        } else {
            "diblokir"
        };
        seed.push_str(&add(A, n, UJIAN, status, minutes(95)));
    }
    db.exec(&seed).await;

    // Jadwal migrasi membuat satu job; dua lagi memaksa putaran yang bersamaan, seperti putaran
    // yang lebih lama dari satu menit.
    let queue = PgJobQueue::new(db.pool("ezcbt_worker").await);
    for _ in 0..2 {
        let job = NewJob {
            id: Uuid::now_v7(),
            tenant_id: None,
            kind: KIND.into(),
            payload: serde_json::json!({}),
            dedupe_key: None,
            run_at: None,
        };
        assert!(queue.enqueue(job).await.expect("enqueue"));
    }
    let events = Recorder::default();
    let (stop, stopped) = watch::channel(false);
    let mut runners = Vec::new();
    for w in 0..3 {
        let handler: Arc<dyn JobHandler> = Arc::new(AutoSubmitJob::new(
            PgExpiredExams::new(db.pool("ezcbt_app").await),
            events.clone(),
        ));
        let runner = Runner::new(
            Arc::new(PgJobQueue::new(db.pool("ezcbt_worker").await)),
            format!("uji-worker-{w}"),
            RunnerSettings {
                poll_interval: Duration::from_millis(50),
                batch_size: 1,
                lease: Duration::from_secs(5),
            },
            vec![handler],
        );
        let mut stopped = stopped.clone();
        runners.push(tokio::spawn(runner.run(async move {
            let _ = stopped.wait_for(|s| *s).await;
        })));
    }
    let mut su = db.su().await;
    wait_until(
        &mut su,
        "SELECT count(*) >= 3 AND bool_and(status = 'succeeded') FROM jobs
         WHERE kind = 'auto_submit_expired'",
    )
    .await;
    stop.send(true).expect("hentikan");
    for runner in runners {
        tokio::time::timeout(Duration::from_secs(10), runner)
            .await
            .expect("runner berhenti")
            .expect("runner tidak panik");
    }

    // Jejak pelaku sistem beserta status sebelumnya, satu per peserta.
    let recorded: Vec<(String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT f.previous_status, f.actor_type, f.reason, count(*)
           FROM exam_force_submits f
           JOIN exam_participants p ON p.tenant_id = f.tenant_id AND p.id = f.participant_id
          WHERE p.status = 'selesai' AND p.finished_at IS NOT NULL AND p.final_score = 0
            AND f.actor_id IS NULL
          GROUP BY 1, 2, 3 ORDER BY 1",
    )
    .fetch_all(&mut su)
    .await
    .expect("catatan");
    let half = i64::try_from(RAMAI / 2).expect("jumlah");
    let by_system = |status: &str| {
        let reason = Some("time_over".to_owned());
        (status.to_owned(), "system".to_owned(), reason, half)
    };
    assert_eq!(recorded, [by_system("berlangsung"), by_system("diblokir")]);
    let (participants, history): (i64, i64) = sqlx::query_as(
        "SELECT count(DISTINCT participant_id), count(*) FROM participant_status_history
          WHERE event = 'auto_submit' AND actor_type = 'system' AND to_status = 'selesai'",
    )
    .fetch_one(&mut su)
    .await
    .expect("jejak");
    assert_eq!((participants, history), (2 * half, 2 * half));
    let noted: i64 = sqlx::query_scalar(
        "SELECT sum((data->>'count')::bigint)::bigint FROM notifications
          WHERE kind = 'system_notice' AND data->>'kind' = 'auto_submit' AND exam_id IS NOT NULL",
    )
    .fetch_one(&mut su)
    .await
    .expect("notifikasi");
    assert_eq!(noted, 2 * half, "tersimpan untuk lonceng staf");

    let events = events.take();
    let mut told: Vec<&str> = events
        .iter()
        .filter_map(|(_, to, data)| {
            let user = to.strip_prefix("force_submitted@user:")?;
            assert_eq!(data["reason"], "time_over");
            Some(user)
        })
        .collect();
    told.sort_unstable();
    let expected: Vec<String> = (0..RAMAI).map(|n| student_user(n).to_string()).collect();
    assert_eq!(told, expected);
    let total = u64::try_from(RAMAI).expect("jumlah");
    let topics = [
        (format!("exam:{UJIAN}:staff"), total),
        ("staff".into(), total),
    ];
    assert_eq!(announced(&events), BTreeMap::from(topics));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hanya_yang_lewat_dua_menit_di_tenant_yang_menyalakannya() {
    let db = setup().await;
    let mut seed = String::new();
    let cases = [
        // Tenggat 90 menit sesudah mulai: lewat 2 menit 10 detik, dan 1 menit 30 detik.
        (1, UJIAN, "berlangsung", minutes(92) + 10, "selesai"),
        (2, UJIAN, "berlangsung", minutes(91) + 30, "berlangsung"),
        // Mendapat tambahan waktu 10 menit di bawah.
        (3, UJIAN, "berlangsung", minutes(95), "berlangsung"),
        // Terlambat 50 menit: tenggatnya 10 menit lalu.
        (4, DIPOTONG, "berlangsung", minutes(50), "selesai"),
        // Sudah dikeluarkan atau mengumpulkan sendiri.
        (5, UJIAN, "terjadwal", minutes(95), "terjadwal"),
        (6, UJIAN, "selesai", minutes(95), "selesai"),
        (7, TERHAPUS, "berlangsung", minutes(95), "berlangsung"),
    ];
    for (n, exam, status, started, _) in cases {
        seed.push_str(&add(A, n, exam, status, started));
    }
    seed.push_str(&add(B, 1, UJIAN, "berlangsung", minutes(95)));
    seed.push_str(&format!(
        "INSERT INTO exam_time_extensions (tenant_id, id, exam_id, participant_id, minutes, created_by)
         VALUES ('{A}', '{}', '{UJIAN}', '{}', 10, '{GURU}');",
        id(61),
        participant(3),
    ));
    db.exec(&seed).await;

    let events = Recorder::default();
    let store = PgExpiredExams::new(db.pool("ezcbt_app").await);
    let round = CollectExpired::new(store.clone(), events.clone());
    // Bawaan tenant: mati.
    assert_eq!(round.execute().await.expect("putaran"), 0);
    assert_eq!(db.status(A, 1).await, "berlangsung");

    // Pratinjau sebelum dinyalakan menyebut persis yang dikumpulkan putaran pertama (PRC-11).
    let preview = store
        .preview(TenantId::from_uuid(A))
        .await
        .expect("pratinjau");
    let previewed: Vec<(&str, Vec<Uuid>)> = preview
        .iter()
        .map(|exam| {
            let who = exam.participants.iter();
            let who = who.map(|one| one.participant.as_uuid()).collect();
            (exam.title.as_str(), who)
        })
        .collect();
    assert_eq!(
        previewed,
        [
            ("PAS Matematika", vec![participant(1)]),
            ("PAS Susulan", vec![participant(4)]),
        ]
    );

    let turn_on = |tenant: Uuid| {
        format!(
            "UPDATE tenant_settings SET auto_submit_expired = true WHERE tenant_id = '{tenant}'"
        )
    };
    db.exec(&turn_on(A)).await;
    assert_eq!(round.execute().await.expect("putaran"), 2);
    for (n, _, _, _, after) in cases {
        assert_eq!(db.status(A, n).await, after, "peserta {n}");
    }
    assert_eq!(db.status(B, 1).await, "berlangsung");
    let sent = events.take();
    assert!(sent.iter().all(|(tenant, ..)| tenant.as_uuid() == A));
    let expected = [
        (format!("exam:{UJIAN}:staff"), 1),
        (format!("exam:{DIPOTONG}:staff"), 1),
        ("staff".to_owned(), 2),
    ];
    assert_eq!(announced(&sent), BTreeMap::from(expected));
    let titles: Vec<&Value> = sent
        .iter()
        .filter(|(_, to, _)| to == "system_notice@staff")
        .map(|(_, _, data)| &data["exam_title"])
        .collect();
    assert_eq!(titles, ["PAS Matematika", "PAS Susulan"]);

    // Putaran berikutnya tidak menemukan apa pun, jadi tidak ada pemberitahuan.
    assert_eq!(round.execute().await.expect("putaran"), 0);
    assert!(events.take().is_empty());

    // Tenant yang ditangguhkan tetap diproses: ujian yang berjalan tidak diputus (PRD 4.4).
    db.exec(&turn_on(B)).await;
    db.exec(&format!(
        "UPDATE tenants SET status = 'suspended' WHERE id = '{B}'"
    ))
    .await;
    assert_eq!(round.execute().await.expect("putaran"), 1);
    assert_eq!(db.status(B, 1).await, "selesai");
}
