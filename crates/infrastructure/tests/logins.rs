//! Pemeriksaan *Sudah Masuk* (PRD PRC-01, 7.4; BE §11.7, §12; Q-160 opsi a, ADR-0024) dengan
//! PostgreSQL dan Dragonfly asli: ujian aktif tepat di tepi jendelanya, siapa yang diperiksa,
//! isolasi tenant, tiga worker bersamaan tanpa event ganda, heartbeat tanpa event, serta mulai,
//! dikeluarkan, dan masuk lagi. Data sintetis.

use std::time::Duration;

use application::logins::SweepLogins;
use application::ports::identity::SessionRegistry;
use application::ports::logins::{ActiveExam, LoginRosters, LoginTracker, WaitingStudent};
use application::ports::participants::{ParticipantStore, StartOutcome, TransitionOutcome};
use application::ports::realtime::{BusEvent, BusReceiver, TopicBus};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::participant::{ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use infrastructure::dragonfly::{
    self, DragonflyClient, DragonflyLoginTracker, DragonflyPublisher, DragonflySessionRegistry,
};
use infrastructure::postgres::{PgLoginRosters, PgParticipants, PgPool, connect_pool};
use serde_json::Value;
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use time::OffsetDateTime;
use time::macros::datetime;
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001));

const fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x0193b000_0000_7000_8000_000000000000 + n)
}
const GURU: Uuid = id(1);
const fn user(n: u128) -> UserId {
    UserId::from_uuid(id(10 + n))
}
const fn student(n: u128) -> StudentId {
    StudentId::from_uuid(id(20 + n))
}
/// Dua sesi: 08.00–10.00 dan 13.00–15.00 UTC, 2026-12-29.
const UJIAN: ExamId = ExamId::from_uuid(id(51));
/// Sama dengan `UJIAN`, tetapi sudah dihapus.
const TERHAPUS: ExamId = ExamId::from_uuid(id(52));

async fn postgres() -> (ContainerAsync<GenericImage>, String, PgPool) {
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
    let url = |role: &str| format!("postgres://{role}:uji-{role}@{host}:{port}/ezcbt");
    let su = url("postgres");
    exec(&su, BOOTSTRAP_SQL).await;
    exec(
        &su,
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
    )
    .await;
    let migrator = connect_pool(&url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    exec(&su, SEED_TENANTS).await;
    exec(&su, &seed()).await;
    let app = connect_pool(&url("ezcbt_app"), 6, 0).await.expect("pool");
    (container, su, app)
}

async fn exec(su: &str, sql: &str) {
    let mut conn = PgConnection::connect(su).await.expect("koneksi");
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&mut conn)
        .await
        .expect("sql");
}

/// Siswa 1–2 kelas ujian di sesi 1, siswa 3 di sesi 2; siswa 4 beda agama, siswa 5 nonaktif,
/// siswa 6 tanpa sesi: ketiganya bukan peserta.
fn seed() -> String {
    let a = A.as_uuid();
    let (s, t, p, k) = (id(2), id(3), id(4), id(31));
    let (s1, s2) = (id(41), id(42));
    let mut sql = format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ('{a}', '{GURU}', 'guru-1', NULL, 'guru');
         INSERT INTO subjects (tenant_id, id, code, name) VALUES ('{a}', '{s}', 'MTK', 'Matematika');
         INSERT INTO exam_types (tenant_id, id, code, name) VALUES ('{a}', '{t}', 'PAS', 'PAS');
         INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                        exam_type_id, owner_id)
         VALUES ('{a}', '{p}', 'MTK-X-PAS-001', 'Paket', '{s}', 10, '{t}', '{GURU}');
         INSERT INTO classes (tenant_id, id, class_code, grade_level) VALUES ('{a}', '{k}', 'X-1', 10);
         INSERT INTO exam_session_slots (tenant_id, id, name)
         VALUES ('{a}', '{s1}', 'Sesi 1'), ('{a}', '{s2}', 'Sesi 2');"
    );
    for (exam, deleted) in [(UJIAN, "NULL"), (TERHAPUS, "now()")] {
        sql.push_str(&format!(
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by, religion_filter, deleted_at)
             VALUES ('{a}', '{exam}', 'PAS', '{s}', '{t}', '{p}', 90, 75, '123456', '{GURU}',
                     'Islam', {deleted});
             INSERT INTO exam_classes (tenant_id, exam_id, class_id) VALUES ('{a}', '{exam}', '{k}');
             INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
             VALUES ('{a}', '{exam}', '{s1}', '2026-12-29 08:00Z', '2026-12-29 10:00Z'),
                    ('{a}', '{exam}', '{s2}', '2026-12-29 13:00Z', '2026-12-29 15:00Z');"
        ));
    }
    let slot = |id: Uuid| format!("'{id}'");
    for (n, religion, slot, status) in [
        (1, "Islam", slot(s1), "active"),
        (2, "Islam", slot(s1), "active"),
        (3, "Islam", slot(s2), "active"),
        (4, "Kristen", slot(s1), "active"),
        (5, "Islam", slot(s1), "inactive"),
        (6, "Islam", "NULL".to_owned(), "active"),
    ] {
        let (uid, sid) = (user(n), student(n));
        sql.push_str(&format!(
            "INSERT INTO users (tenant_id, id, username, password_hash, role, status)
             VALUES ('{a}', '{uid}', 'siswa-{n}', NULL, 'siswa', '{status}');
             INSERT INTO students (tenant_id, id, user_id, name, class_id, religion, session_slot_id,
                                   card_password_enc)
             VALUES ('{a}', '{sid}', '{uid}', 'Siswa {n}', '{k}', '{religion}', {slot},
                     decode(repeat('00', 60), 'hex'));"
        ));
    }
    sql
}

async fn redis() -> (ContainerAsync<GenericImage>, String) {
    let container = GenericImage::new("docker.dragonflydb.io/dragonflydb/dragonfly", "v2.1.0")
        .with_exposed_port(6379.tcp())
        .with_wait_for(WaitFor::message_on_stderr("AcceptServer - listening on"))
        // Sama dengan dev/compose.yaml (ADR-0007).
        .with_cmd(["--proactor_threads=4", "--maxmemory=2gb"])
        .start()
        .await
        .expect("kontainer dragonfly");
    let host = container.get_host().await.expect("host");
    let port = container.get_host_port_ipv4(6379).await.expect("port");
    (container, format!("redis://{host}:{port}"))
}

async fn connect(url: &str) -> DragonflyClient {
    dragonfly::connect(url, Duration::from_millis(500))
        .await
        .expect("klien dragonfly")
}

type Sweep = SweepLogins<PgLoginRosters, DragonflyLoginTracker, DragonflyPublisher>;

/// Satu worker dengan koneksi Dragonfly sendiri.
async fn worker(pool: &PgPool, url: &str) -> Sweep {
    let client = connect(url).await;
    SweepLogins::new(
        PgLoginRosters::new(pool.clone()),
        DragonflyLoginTracker::new(client.clone()),
        DragonflyPublisher::new(client),
    )
}

fn waiting(n: u128) -> WaitingStudent {
    WaitingStudent {
        student: student(n),
        user: user(n),
        participant: None,
    }
}

/// Semua event yang tiba sampai kanal diam 700 ms: siswa, status, dan apakah `participant_id` ada.
async fn received(messages: &mut impl BusReceiver) -> Vec<(String, String, bool)> {
    let mut events = Vec::new();
    while let Ok(event) = tokio::time::timeout(Duration::from_millis(700), messages.recv()).await {
        let Some(BusEvent::Message(message)) = event else {
            panic!("subscriber terputus: {event:?}");
        };
        let envelope: Value = serde_json::from_str(&message.payload).expect("json");
        assert_eq!(envelope["type"], "participant_status");
        assert_eq!(envelope["data"]["exam_id"], UJIAN.to_string());
        let text = |field: &str| envelope["data"][field].as_str().expect(field).to_owned();
        events.push((
            text("student_id"),
            text("status"),
            !envelope["data"]["participant_id"].is_null(),
        ));
    }
    events.sort();
    events
}

fn seen(n: u128, status: &str, participant: bool) -> (String, String, bool) {
    (student(n).to_string(), status.to_owned(), participant)
}

#[tokio::test]
async fn ujian_aktif_dari_30_menit_sebelum_sampai_akhir_tiap_jendela() {
    let (_pg, su, pool) = postgres().await;
    let rosters = PgLoginRosters::new(pool.clone());
    let at = |t: OffsetDateTime| {
        let rosters = rosters.clone();
        async move { rosters.active_at(A, Some(t)).await.expect("aktif") }
    };
    let second = time::Duration::SECOND;
    // (awal pemantauan, akhir) kedua sesi; di antaranya ujian tidak aktif.
    for (from, to) in [
        (
            datetime!(2026-12-29 07:30 UTC),
            datetime!(2026-12-29 10:00 UTC),
        ),
        (
            datetime!(2026-12-29 12:30 UTC),
            datetime!(2026-12-29 15:00 UTC),
        ),
    ] {
        assert!(at(from - second).await.is_empty());
        // Semua peserta ujian ikut, juga yang sesinya bukan sesi ini.
        let all = vec![ActiveExam {
            exam: UJIAN,
            waiting: vec![waiting(1), waiting(2), waiting(3)],
        }];
        assert_eq!(at(from).await, all);
        assert_eq!(at(to).await, all);
        assert!(at(to + second).await.is_empty());
    }
    // Tambahan waktu sesi 1 memperpanjang jendelanya (ADR-0029), bukan sesi 2.
    sqlx::query(
        "INSERT INTO exam_time_extensions
             (tenant_id, id, exam_id, session_slot_id, minutes, created_by)
         SELECT tenant_id, gen_random_uuid(), $1, id, 30, $2
           FROM exam_session_slots WHERE name = 'Sesi 1'",
    )
    .bind(UJIAN.as_uuid())
    .bind(GURU)
    .execute(&mut sqlx::PgConnection::connect(&su).await.expect("superuser"))
    .await
    .expect("tambahan waktu");
    let extended = datetime!(2026-12-29 10:30 UTC);
    assert_eq!(at(extended).await.len(), 1);
    assert!(at(extended + second).await.is_empty());
    assert!(at(datetime!(2026-12-29 15:00:01 UTC)).await.is_empty());
    let open = datetime!(2026-12-29 09:00 UTC);
    assert!(
        rosters
            .active_at(B, Some(open))
            .await
            .expect("tenant B")
            .is_empty()
    );

    // Yang sudah mulai tidak menunggu; ujian tetap terdaftar walau tidak ada yang menunggu.
    let store = PgParticipants::new(pool);
    let mut started = Vec::new();
    for n in 1..=3 {
        let participant = begin(&store, n).await;
        started.push((student(n), participant));
    }
    assert_eq!(
        at(open).await,
        vec![ActiveExam {
            exam: UJIAN,
            waiting: Vec::new()
        }]
    );
    let students = [student(1), student(3)];
    let found = rosters.started(A, UJIAN, &students).await.expect("mulai");
    assert_eq!(
        found
            .iter()
            .map(|s| (s.student, s.participant, s.status))
            .collect::<Vec<_>>(),
        vec![
            (started[0].0, started[0].1, ParticipantStatus::Berlangsung),
            (started[2].0, started[2].1, ParticipantStatus::Berlangsung),
        ]
    );
    assert!(
        rosters
            .started(B, UJIAN, &students)
            .await
            .expect("tenant B")
            .is_empty()
    );
    let tenants = rosters.tenants().await.expect("tenant");
    assert!(tenants.contains(&A) && tenants.contains(&B));
}

async fn begin(store: &PgParticipants, n: u128) -> ParticipantId {
    let participant = store
        .ensure(A, UJIAN, student(n))
        .await
        .expect("ensure")
        .expect("peserta");
    let outcome = store.start(A, participant, user(n)).await.expect("start");
    assert!(matches!(outcome, StartOutcome::Started { .. }));
    participant
}

#[tokio::test]
async fn tiga_worker_mengirim_tiap_perubahan_sekali() {
    let (_pg, su, pool) = postgres().await;
    let (_df, url) = redis().await;
    // Sesi 1 dibuka 10 menit lagi menurut jam database.
    exec(
        &su,
        "UPDATE exam_session_windows
            SET starts_at = now() + interval '10 minutes', ends_at = now() + interval '2 hours'",
    )
    .await;
    let workers = [
        worker(&pool, &url).await,
        worker(&pool, &url).await,
        worker(&pool, &url).await,
    ];
    let client = connect(&url).await;
    let presence = DragonflySessionRegistry::new(client.clone(), Duration::from_secs(3600));
    let (bus, mut messages) = dragonfly::subscriber(&url, Duration::from_millis(500))
        .await
        .expect("subscriber");
    bus.subscribe(&format!("t:{A}:exam:{UJIAN}:staff"))
        .await
        .expect("subscribe");
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Putaran yang sama di tiga worker: hanya satu yang mengerjakan.
    let together = async |round: i64| {
        let (a, b, c) = tokio::join!(
            workers[0].execute(round),
            workers[1].execute(round),
            workers[2].execute(round)
        );
        a.expect("worker 1") + b.expect("worker 2") + c.expect("worker 3")
    };
    let online = async |n: u128| {
        presence
            .touch_presence(A, user(n), "perangkat-uji")
            .await
            .expect("presence");
    };
    assert_eq!(together(1).await, 0);
    for n in [1, 2, 4] {
        online(n).await;
    }
    // Presence pengguna yang sama di tenant lain tidak berarti apa-apa di sini.
    presence
        .touch_presence(B, user(3), "perangkat-uji")
        .await
        .expect("presence B");
    assert_eq!(together(2).await, 2);
    assert_eq!(
        received(&mut messages).await,
        vec![seen(1, "sudah_login", false), seen(2, "sudah_login", false)]
    );

    // Heartbeat berikutnya tidak memicu event.
    for round in 3..6 {
        online(1).await;
        online(2).await;
        assert_eq!(together(round).await, 0);
    }
    assert!(received(&mut messages).await.is_empty());

    // Tanpa giliran putaran pun (jam worker berbeda), satu perubahan hanya dimiliki satu worker.
    online(3).await;
    let (a, b, c) = tokio::join!(
        workers[0].execute(6),
        workers[1].execute(7),
        workers[2].execute(8)
    );
    assert_eq!(a.unwrap() + b.unwrap() + c.unwrap(), 1);
    assert_eq!(
        received(&mut messages).await,
        vec![seen(3, "sudah_login", false)]
    );

    // Siswa 1 keluar.
    presence.release(A, user(1)).await.expect("release");
    assert_eq!(together(9).await, 1);
    assert_eq!(
        received(&mut messages).await,
        vec![seen(1, "terjadwal", false)]
    );

    // Siswa 2 mulai: tidak ada event dari pemeriksaan. Dikeluarkan lalu masuk lagi: diumumkan lagi,
    // kini dengan `participant_id`.
    let store = PgParticipants::new(pool.clone());
    let participant = begin(&store, 2).await;
    assert_eq!(together(10).await, 0);
    let kicked = store
        .transition(
            A,
            participant,
            ParticipantEvent::Kick,
            ParticipantActor::User(UserId::from_uuid(GURU)),
        )
        .await
        .expect("kick");
    assert!(matches!(kicked, TransitionOutcome::Changed { .. }));
    assert_eq!(together(11).await, 1);
    assert_eq!(
        received(&mut messages).await,
        vec![seen(2, "sudah_login", true)]
    );
}

#[tokio::test]
async fn pembanding_melayani_ujian_besar_dan_gagal_saat_dragonfly_mati() {
    let (container, url) = redis().await;
    let client = connect(&url).await;
    let tracker = DragonflyLoginTracker::new(client.clone());
    let presence = DragonflySessionRegistry::new(client, Duration::from_secs(3600));
    let everyone: Vec<WaitingStudent> = (1000..4000).map(waiting).collect();
    for n in 1000..1500 {
        presence
            .touch_presence(A, user(n), "perangkat-uji")
            .await
            .expect("presence");
    }
    let changes = tracker.changes(A, UJIAN, &everyone).await.expect("banding");
    assert_eq!(changes.len(), 500);
    assert!(changes.iter().all(|(_, online)| *online));
    assert!(
        tracker
            .changes(A, UJIAN, &everyone)
            .await
            .expect("ulang")
            .is_empty()
    );
    // Ujian dan tenant lain punya catatan sendiri.
    assert!(
        tracker
            .changes(B, UJIAN, &everyone)
            .await
            .expect("tenant B")
            .is_empty()
    );
    assert_eq!(
        tracker
            .changes(A, TERHAPUS, &everyone[..1])
            .await
            .expect("ujian lain"),
        vec![(student(1000), true)]
    );
    assert!(tracker.claim_round(A, 1).await.expect("giliran"));
    assert!(!tracker.claim_round(A, 1).await.expect("giliran"));
    assert!(tracker.claim_round(B, 1).await.expect("giliran"));

    container.stop().await.expect("stop");
    assert!(tracker.claim_round(A, 2).await.is_err());
    assert!(tracker.changes(A, UJIAN, &everyone).await.is_err());
}
