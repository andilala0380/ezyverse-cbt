//! Daftar peserta Live Monitoring (PRD PRC-01, 7.4; Q-161 opsi a, ADR-0025) dengan PostgreSQL dan
//! Dragonfly asli: siapa yang tampil dan urutannya, hitungan jawaban, strike, dan indikasi,
//! ringkasan yang sama dengan isi daftar di setiap kombinasi saringan, isolasi tenant, jumlah query
//! tetap untuk 1.000 peserta, dan daftar yang tetap tampil saat Dragonfly mati. Data sintetis.

use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use application::monitoring::{ListParticipantsInput, MonitorExam, ParticipantList};
use application::ports::authz::{Action, Authorizer, EffectivePermissions, Principal, Resource};
use application::ports::identity::SessionRegistry as _;
use application::ports::monitoring::{
    AnswerReviewStore as _, AssignedStudents as _, MonitoringStore as _, PresenceReader as _,
    ProgressStore as _, RosterQuery,
};
use application::ports::realtime::ParticipantProgress;
use domain::authz::exam_coverage::ExamCoverage;
use domain::exam::ExamId;
use domain::identity::{SessionId, UserId};
use domain::participant::{MonitorStatus, ParticipantId};
use domain::tenant::TenantId;
use infrastructure::dragonfly::{self, DragonflySessionRegistry};
use infrastructure::postgres::{PgExams, PgMonitoring, PgPool, connect_pool};
use shared::error::{AppError, ErrorCode};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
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
/// Kelas peserta ujian dan kelas lain, keduanya kelas 10.
const X1: Uuid = id(31);
const X2: Uuid = id(32);
const UJIAN: ExamId = ExamId::from_uuid(id(51));

fn user(n: u128) -> UserId {
    UserId::from_uuid(id(0x1_0000 + n))
}

/// Peserta siswa `n`.
fn participant(n: u128) -> Uuid {
    id(0x3_0000 + n)
}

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
        // Menghitung query yang benar-benar dijalankan aplikasi.
        .with_cmd([
            "postgres",
            "-c",
            "shared_preload_libraries=pg_stat_statements",
        ])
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
        "CREATE EXTENSION pg_stat_statements;
         ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
    )
    .await;
    let migrator = connect_pool(&url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    exec(&su, SEED_TENANTS).await;
    exec(&su, &seed()).await;
    let app = connect_pool(&url("ezcbt_app"), 1, 0).await.expect("pool");
    (container, su, app)
}

async fn exec(su: &str, sql: &str) {
    let mut conn = PgConnection::connect(su).await.expect("koneksi");
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&mut conn)
        .await
        .expect("sql");
}

/// Ujian kelas X-1 beragama Islam di Sesi 1, 08.00–10.00 selama 90 menit, tiga soal dan satu soal
/// yang sudah dihapus. Siswa ditambah lewat [`student`].
fn seed() -> String {
    let a = A.as_uuid();
    let (s, t, p, s1) = (id(2), id(3), id(4), id(41));
    let mut sql = format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ('{a}', '{GURU}', 'guru-1', NULL, 'guru');
         INSERT INTO subjects (tenant_id, id, code, name) VALUES ('{a}', '{s}', 'MTK', 'Matematika');
         INSERT INTO exam_types (tenant_id, id, code, name) VALUES ('{a}', '{t}', 'PAS', 'PAS');
         INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                        exam_type_id, owner_id)
         VALUES ('{a}', '{p}', 'MTK-X-PAS-001', 'Paket', '{s}', 10, '{t}', '{GURU}');
         INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ('{a}', '{X1}', 'X-1', 10), ('{a}', '{X2}', 'X-2', 10);
         INSERT INTO exam_session_slots (tenant_id, id, name) VALUES ('{a}', '{s1}', 'Sesi 1');
         INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                            duration_minutes, kkm, token, created_by, religion_filter, late_cut)
         VALUES ('{a}', '{UJIAN}', 'PAS', '{s}', '{t}', '{p}', 90, 75, '123456', '{GURU}', 'Islam',
                 true);
         INSERT INTO exam_classes (tenant_id, exam_id, class_id) VALUES ('{a}', '{UJIAN}', '{X1}');
         INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
         VALUES ('{a}', '{UJIAN}', '{s1}', now() - interval '1 hour', now() + interval '1 hour');"
    );
    for n in 1..=4 {
        let deleted = if n == 4 { "now()" } else { "NULL" };
        let q = id(60 + n);
        sql.push_str(&format!(
            "INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by,
                                    deleted_at)
             VALUES ('{a}', '{q}', '{p}', 'essay', 'Soal', {n}, '{GURU}', {deleted});
             INSERT INTO exam_questions (tenant_id, exam_id, question_id, sort_order)
             VALUES ('{a}', '{UJIAN}', '{q}', {n});"
        ));
    }
    sql
}

/// Siswa `n` bernama `name`, kelas, agama, sesi, status akun, dan terhapus atau tidak.
fn student(
    n: u128,
    name: &str,
    class: Uuid,
    religion: &str,
    slot: bool,
    (status, deleted): (&str, bool),
) -> String {
    let a = A.as_uuid();
    let slot = if slot {
        format!("'{}'", id(41))
    } else {
        "NULL".to_owned()
    };
    let deleted = if deleted { "now()" } else { "NULL" };
    format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role, status)
         VALUES ('{a}', '{}', 'siswa-{n}', NULL, 'siswa', '{status}');
         INSERT INTO students (tenant_id, id, user_id, nisn, name, class_id, religion,
                               session_slot_id, card_password_enc, deleted_at)
         VALUES ('{a}', '{}', '{}', '{:010}', '{name}', '{class}', '{religion}', {slot},
                 decode(repeat('00', 60), 'hex'), {deleted});",
        user(n),
        id(0x2_0000 + n),
        user(n),
        n
    )
}

/// Siswa `n` sudah mulai 30 menit lalu dengan ketiga soal di paper-nya, lalu berstatus `status`.
fn started(n: u128, status: &str) -> String {
    let a = A.as_uuid();
    let p = participant(n);
    let finished = if status == "selesai" { "now()" } else { "NULL" };
    format!(
        "INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status, started_at,
                                        finished_at)
         VALUES ('{a}', '{p}', '{UJIAN}', '{}', '{status}', now() - interval '30 minutes',
                 {finished});
         INSERT INTO participant_question_orders (tenant_id, participant_id, question_id, position)
         SELECT '{a}', '{p}', question_id, sort_order FROM exam_questions WHERE sort_order <= 3;",
        id(0x2_0000 + n)
    )
}

fn answer(n: u128, question: u128, value: &str, doubtful: bool) -> String {
    let (a, p, q) = (A.as_uuid(), participant(n), id(60 + question));
    format!(
        "INSERT INTO answers (tenant_id, participant_id, question_id, created_at, value, doubtful,
                              version)
         SELECT '{a}', '{p}', '{q}', started_at, '{value}', {doubtful}, 1
           FROM exam_participants WHERE id = '{p}';"
    )
}

/// Laporan `table` siswa `n`, `minutes` menit lalu.
fn report(table: &str, n: u128, kind: &str, minutes: u32) -> String {
    let (a, p) = (A.as_uuid(), participant(n));
    format!(
        "INSERT INTO {table} (tenant_id, id, created_at, exam_id, participant_id, client_event_id,
                              type, occurred_at)
         VALUES ('{a}', gen_random_uuid(), now() - interval '{minutes} minutes', '{UJIAN}', '{p}',
                 gen_random_uuid(), '{kind}', now());"
    )
}

async fn redis() -> (ContainerAsync<GenericImage>, DragonflySessionRegistry) {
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
    let client = dragonfly::connect(
        &format!("redis://{host}:{port}"),
        Duration::from_millis(500),
    )
    .await
    .expect("klien dragonfly");
    let registry = DragonflySessionRegistry::new(client, Duration::from_secs(3600));
    (container, registry)
}

/// Mengizinkan semua aksi; izinnya diuji di `tests/authz`.
struct AllowAll;

impl Authorizer for AllowAll {
    async fn authorize(&self, _: &Principal, _: Action, _: &Resource) -> Result<(), AppError> {
        Ok(())
    }

    async fn effective_permissions(&self, _: &Principal) -> Result<EffectivePermissions, AppError> {
        unreachable!()
    }
}

fn who(tenant: TenantId) -> Principal {
    Principal {
        tenant,
        user: UserId::from_uuid(GURU),
        session: SessionId::from_uuid(id(9)),
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
    }
}

type Monitor = MonitorExam<PgExams, PgMonitoring, DragonflySessionRegistry, AllowAll>;

fn monitor(pool: &PgPool, presence: &DragonflySessionRegistry) -> Monitor {
    MonitorExam::new(
        PgExams::new(pool.clone()),
        PgMonitoring::new(pool.clone()),
        presence.clone(),
        AllowAll,
    )
}

fn input(status: Option<&str>, class: Option<Uuid>, q: Option<&str>) -> ListParticipantsInput {
    ListParticipantsInput {
        status: status.map(str::to_owned),
        class_id: class.map(|id| id.to_string()),
        q: q.map(str::to_owned),
    }
}

/// `nama:status`, urut seperti daftar.
fn rows(list: &ParticipantList) -> Vec<String> {
    list.participants
        .iter()
        .map(|p| format!("{}:{}", p.entry.name, p.status.as_str()))
        .collect()
}

/// Siswa 1–5 terdaftar; 6–8 sudah mulai lalu pindah kelas, dinonaktifkan, atau dihapus; 9–12 bukan
/// peserta.
async fn school(su: &str) {
    let active = ("active", false);
    let mut sql = String::new();
    for (n, name, class, religion, slot, account) in [
        (1, "Ani 10", X1, "Islam", true, active),
        (2, "Ani 2", X1, "Islam", true, active),
        (3, "Budi", X1, "Islam", true, active),
        (4, "Cici", X1, "Islam", true, active),
        (5, "Dodi", X1, "Islam", true, active),
        (6, "Eka pindah", X2, "Islam", false, active),
        (7, "Fajar nonaktif", X1, "Islam", true, ("inactive", false)),
        (8, "Gita terhapus", X1, "Islam", true, ("active", true)),
        (9, "Hadi beda agama", X1, "Kristen", true, active),
        (10, "Ika tanpa sesi", X1, "Islam", false, active),
        (11, "Joko nonaktif", X1, "Islam", true, ("inactive", false)),
        (12, "Kiki beda kelas", X2, "Islam", true, active),
    ] {
        sql.push_str(&student(n, name, class, religion, slot, account));
    }
    for (n, status) in [
        (3, "berlangsung"),
        (4, "diblokir"),
        (5, "selesai"),
        (6, "berlangsung"),
        (7, "berlangsung"),
        (8, "selesai"),
    ] {
        sql.push_str(&started(n, status));
    }
    // Siswa 3: satu jawaban berisi, satu dikosongkan, satu hanya ditandai ragu-ragu.
    sql.push_str(&answer(3, 1, "\"Jawaban\"", true));
    sql.push_str(&answer(3, 2, "null", false));
    sql.push_str(&answer(3, 3, "\"\"", true));
    // Siswa 4: bentuk kosong tipe lain tidak dihitung; `false` dan `0` adalah isi.
    sql.push_str(&answer(4, 1, "[]", false));
    sql.push_str(&answer(4, 2, "{}", false));
    sql.push_str(&answer(4, 3, "{\"a\": false, \"b\": 0}", false));
    // Siswa 3: dua strike, satu di antaranya sebelum buka blokir; dua indikasi.
    sql.push_str(&report("exam_violations", 3, "tab_hidden", 20));
    sql.push_str(&report("exam_violations", 3, "tab_hidden", 5));
    sql.push_str(&report("exam_focus_indicators", 3, "render_stalled", 20));
    sql.push_str(&report("exam_focus_indicators", 3, "render_stalled", 5));
    for _ in 0..5 {
        sql.push_str(&report("exam_violations", 4, "window_blur", 10));
    }
    sql.push_str(&format!(
        "UPDATE exam_participants SET strike_reset_at = now() - interval '10 minutes'
          WHERE id = '{}';
         ANALYZE;",
        participant(3)
    ));
    exec(su, &sql).await;
}

#[tokio::test]
async fn peserta_hitungan_dan_ringkasan_di_setiap_kombinasi_saringan() {
    let ((_pg, su, pool), (_df, presence)) = tokio::join!(postgres(), redis());
    school(&su).await;
    let monitor = monitor(&pool, &presence);
    for n in [2, 3, 6] {
        presence
            .touch_presence(A, user(n), "perangkat")
            .await
            .expect("presence");
    }

    let all = monitor
        .participants(&who(A), UJIAN, input(None, None, None))
        .await
        .expect("daftar");
    // Urut kelas, lalu nama secara alami; peserta yang pindah kelas ada di kelas barunya.
    assert_eq!(
        rows(&all),
        [
            "Ani 2:sudah_login",
            "Ani 10:terjadwal",
            "Budi:berlangsung",
            "Cici:diblokir",
            "Dodi:selesai",
            "Fajar nonaktif:berlangsung",
            "Gita terhapus:selesai",
            "Eka pindah:berlangsung",
        ]
    );
    assert!(all.presence_available);
    assert_eq!(all.strike_limit, 5);

    let of = |name: &str| {
        all.participants
            .iter()
            .find(|p| p.entry.name == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let counts = |name: &str| {
        let e = &of(name).entry;
        (
            (e.answered, e.doubtful, e.question_count),
            (e.strikes, e.focus_indicators),
        )
    };
    assert_eq!(counts("Budi"), ((1, 2, 3), (1, 2)));
    assert_eq!(counts("Cici"), ((1, 0, 3), (5, 0)));
    // Belum mulai: soal ujian yang belum dihapus.
    assert_eq!(counts("Ani 2"), ((0, 0, 3), (0, 0)));

    // Progres realtime memakai hitungan yang sama; yang belum mulai dan tenant lain dilewati.
    let store = PgMonitoring::new(pool.clone());
    let ids: Vec<_> = (1..=8)
        .map(|n| ParticipantId::from_uuid(participant(n)))
        .collect();
    let mut progress = store.progress(A, &ids).await.expect("progres");
    progress.sort_by_key(|(_, p)| p.participant.as_uuid());
    let expected: Vec<_> = ["Budi", "Cici"]
        .map(|name| {
            let entry = &of(name).entry;
            let progress = ParticipantProgress {
                participant: entry.participant.expect("peserta"),
                student: entry.student,
                answered: entry.answered,
                doubtful: entry.doubtful,
            };
            (UJIAN, progress)
        })
        .into();
    assert_eq!(progress, expected);
    assert_eq!(store.progress(B, &ids).await.expect("tenant lain"), []);

    let ani = of("Ani 2");
    assert_eq!(ani.entry.participant, None);
    assert_eq!(ani.entry.class_name, "X-1");
    assert_eq!(ani.entry.session_slot_name.as_deref(), Some("Sesi 1"));
    assert_eq!((ani.online, ani.deadline), (Some(true), None));
    // `late_cut`: mulai 30 menit setelah sesi dibuka tidak memundurkan tenggat.
    let budi = of("Budi");
    let time = budi.entry.time.expect("jadwal");
    assert_eq!(
        budi.deadline,
        Some(time.starts_at + time::Duration::minutes(90))
    );
    assert!(of("Cici").deadline.is_some());
    assert_eq!(of("Dodi").deadline, None);
    assert!(of("Dodi").entry.finished_at.is_some());
    // Tidak lagi bersesi: tenggatnya tidak dapat dihitung.
    assert_eq!(
        (of("Eka pindah").online, of("Eka pindah").deadline),
        (Some(true), None)
    );

    // Angka tiap kartu = jumlah baris saat status itu dipilih, di setiap saringan lain.
    let statuses = [
        MonitorStatus::Terjadwal,
        MonitorStatus::SudahLogin,
        MonitorStatus::Berlangsung,
        MonitorStatus::Diblokir,
        MonitorStatus::Selesai,
    ];
    let mut seen = Vec::new();
    for class in [None, Some(X1), Some(X2), Some(id(99))] {
        for q in [
            None,
            Some("ani"),
            Some("SISWA-3"),
            Some("0000000004"),
            Some("%"),
        ] {
            let whole = monitor
                .participants(&who(A), UJIAN, input(None, class, q))
                .await
                .expect("daftar");
            assert_eq!(whole.summary.total, whole.participants.len());
            seen.push(whole.summary.total);
            let mut total = 0;
            for status in statuses {
                let list = monitor
                    .participants(&who(A), UJIAN, input(Some(status.as_str()), class, q))
                    .await
                    .expect("daftar");
                assert_eq!(
                    list.summary, whole.summary,
                    "kartu tidak ikut saringan status"
                );
                assert!(list.participants.iter().all(|p| p.status == status));
                let card = match status {
                    MonitorStatus::Terjadwal => whole.summary.terjadwal,
                    MonitorStatus::SudahLogin => whole.summary.sudah_login,
                    MonitorStatus::Berlangsung => whole.summary.berlangsung,
                    MonitorStatus::Diblokir => whole.summary.diblokir,
                    MonitorStatus::Selesai => whole.summary.selesai,
                };
                assert_eq!(card, list.participants.len(), "{class:?} {q:?} {status:?}");
                total += card;
            }
            assert_eq!(total, whole.summary.total);
        }
    }
    assert_eq!(
        seen,
        [
            [8, 2, 1, 1, 0], // semua kelas
            [7, 2, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [0; 5],
        ]
        .concat()
    );

    // Sekolah lain tidak melihat ujian maupun pesertanya.
    let err = monitor
        .participants(&who(B), UJIAN, input(None, None, None))
        .await
        .expect_err("tenant lain");
    assert_eq!(err.code(), ErrorCode::NotFound);
    let roster = PgMonitoring::new(pool)
        .roster(B, UJIAN, &ExamCoverage::Whole, &RosterQuery::default())
        .await
        .expect("daftar");
    assert_eq!(roster.entries, []);
}

/// ADR-0027: soal yang dihitung terjawab di daftar sama dengan yang punya hasil di detail jawaban.
#[tokio::test]
async fn detail_jawaban_cocok_dengan_hitungan_daftar_dan_terisolasi() {
    let (_pg, su, pool) = postgres().await;
    school(&su).await;
    let store = PgMonitoring::new(pool);
    let roster = store
        .roster(A, UJIAN, &ExamCoverage::Whole, &RosterQuery::default())
        .await
        .expect("daftar");
    let mut started = 0;
    for entry in roster.entries {
        let Some(participant) = entry.participant else {
            continue;
        };
        started += 1;
        let detail = store
            .answers(A, UJIAN, &ExamCoverage::Whole, participant)
            .await
            .expect("detail")
            .expect("peserta");
        let papers: Vec<_> = detail.paper.questions.iter().map(|q| q.id).collect();
        let answers: Vec<_> = detail.answers.iter().map(|a| a.question).collect();
        assert_eq!((&papers, papers.len()), (&answers, 3), "{}", entry.name);
        let marked = detail.answers.iter().filter(|a| a.scored.mark().is_some());
        assert_eq!(marked.count(), entry.answered as usize, "{}", entry.name);
        let doubtful = detail.answers.iter().filter(|a| a.doubtful);
        assert_eq!(doubtful.count(), entry.doubtful as usize, "{}", entry.name);

        // Sekolah lain dan ujian lain tidak melihat peserta itu.
        for (tenant, exam) in [(B, UJIAN), (A, ExamId::from_uuid(id(52)))] {
            let other = store
                .answers(tenant, exam, &ExamCoverage::Whole, participant)
                .await;
            assert!(other.expect("detail").is_none());
        }
    }
    assert_eq!(started, 6);
}

/// ADR-0036: daftar, detail jawaban, dan penyaring event memakai siswa yang sama.
#[tokio::test]
async fn cakupan_sebagian_hanya_memuat_siswa_sesi_atau_ruang_itu() {
    let (_pg, su, pool) = postgres().await;
    school(&su).await;
    let (a, ruang) = (A.as_uuid(), id(71));
    exec(
        &su,
        &format!(
            "INSERT INTO rooms (tenant_id, id, name) VALUES ('{a}', '{ruang}', 'Ruang 3');
             UPDATE students SET room_id = '{ruang}' WHERE name IN ('Budi', 'Ani 2', 'Eka pindah');"
        ),
    )
    .await;
    let store = PgMonitoring::new(pool);
    let all = store
        .roster(A, UJIAN, &ExamCoverage::Whole, &RosterQuery::default())
        .await
        .expect("daftar")
        .entries;
    assert_eq!(all.len(), 8);
    for (slots, rooms, expected) in [
        (vec![], vec![ruang], vec!["Ani 2", "Budi", "Eka pindah"]),
        (
            vec![id(41)],
            vec![],
            vec![
                "Ani 2",
                "Ani 10",
                "Budi",
                "Cici",
                "Dodi",
                "Fajar nonaktif",
                "Gita terhapus",
            ],
        ),
        (vec![id(42)], vec![], vec![]),
    ] {
        let coverage = ExamCoverage::Parts {
            session_slots: slots.iter().copied().collect(),
            rooms: rooms.iter().copied().collect(),
        };
        let roster = store
            .roster(A, UJIAN, &coverage, &RosterQuery::default())
            .await
            .expect("daftar");
        let names: Vec<_> = roster.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, expected, "{slots:?} {rooms:?}");
        let students = store.students(A, &slots, &rooms).await.expect("siswa");
        assert_eq!(store.students(B, &slots, &rooms).await.expect("B").len(), 0);
        for entry in &all {
            let seen = names.contains(&entry.name.as_str());
            assert_eq!(students.contains(&entry.student), seen, "{}", entry.name);
            if let Some(participant) = entry.participant {
                let detail = store.answers(A, UJIAN, &coverage, participant).await;
                assert_eq!(detail.expect("detail").is_some(), seen, "{}", entry.name);
            }
        }
    }
}

#[tokio::test]
async fn daftar_tetap_tampil_saat_dragonfly_mati() {
    let ((_pg, su, pool), (df, presence)) = tokio::join!(postgres(), redis());
    school(&su).await;
    presence
        .touch_presence(A, user(2), "perangkat")
        .await
        .expect("presence");
    df.stop().await.expect("dragonfly berhenti");

    let started = Instant::now();
    let list = monitor(&pool, &presence)
        .participants(&who(A), UJIAN, input(None, Some(X1), None))
        .await
        .expect("daftar");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!list.presence_available);
    assert!(list.participants.iter().all(|p| p.online.is_none()));
    assert_eq!(
        rows(&list)[..3],
        ["Ani 2:terjadwal", "Ani 10:terjadwal", "Budi:berlangsung"]
    );
    assert_eq!((list.summary.terjadwal, list.summary.sudah_login), (2, 0));
}

/// Query yang dijalankan aplikasi sejak `pg_stat_statements` dikosongkan.
async fn queries(su: &str) -> i64 {
    let mut conn = PgConnection::connect(su).await.expect("koneksi");
    sqlx::query_scalar(
        "SELECT COALESCE(sum(calls), 0)::bigint
           FROM pg_stat_statements s JOIN pg_roles r ON r.oid = s.userid
          WHERE r.rolname = 'ezcbt_app'",
    )
    .fetch_one(&mut conn)
    .await
    .expect("statistik")
}

#[tokio::test]
async fn seribu_peserta_dibaca_dengan_jumlah_query_yang_sama() {
    let ((_pg, su, pool), (_df, presence)) = tokio::join!(postgres(), redis());
    let active = ("active", false);
    let one = |n: u128| {
        [
            student(n, &format!("Siswa {n}"), X1, "Islam", true, active),
            started(n, "berlangsung"),
            answer(n, 1, "\"a\"", false),
            report("exam_violations", n, "tab_hidden", 5),
        ]
        .concat()
    };
    exec(&su, &one(1)).await;
    let monitor = monitor(&pool, &presence);
    let count = async || {
        // Pemanggilan pertama menyiapkan statement dan tipe di koneksi satu-satunya.
        monitor
            .participants(&who(A), UJIAN, input(None, None, None))
            .await
            .expect("daftar");
        exec(&su, "SELECT pg_stat_statements_reset()").await;
        let list = monitor
            .participants(&who(A), UJIAN, input(None, None, None))
            .await
            .expect("daftar");
        (list, queries(&su).await)
    };
    let (list, few) = count().await;
    assert_eq!(list.summary.total, 1);
    assert!(few > 0);

    exec(&su, &(2..=1_200).map(one).collect::<String>()).await;
    presence
        .touch_presence(A, user(1_200), "perangkat")
        .await
        .expect("presence");
    let (list, many) = count().await;
    assert_eq!(list.summary.berlangsung, 1_200);
    assert_eq!(
        many, few,
        "jumlah query tidak bergantung pada jumlah peserta"
    );
    assert!(
        list.participants
            .iter()
            .all(|p| (p.entry.answered, p.entry.strikes) == (1, 1))
    );
    // Presence dibaca per 1.000 kunci; yang tersambung ada di potongan kedua.
    let online: Vec<_> = list
        .participants
        .iter()
        .filter(|p| p.online == Some(true))
        .map(|p| p.entry.name.as_str())
        .collect();
    assert_eq!(online, ["Siswa 1200"]);
    assert!(presence.online(A, &[]).await.expect("kosong").is_empty());
}
