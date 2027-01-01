//! Lonceng notifikasi (PRD NTF-02, NTF-05, NTF-06; Q-173 opsi a, ADR-0032) dengan PostgreSQL asli:
//! 200 pelanggaran bersamaan menjadi tepat 200 baris, laporan ulang tidak berlipat, batas masa
//! simpan 30 hari, notifikasi sebelum akun dibuat, penanda baca yang tidak mundur, dan isolasi
//! tenant.

use std::collections::HashSet;

use application::ports::notifications::{
    Inbox, NewNotification, NotificationInbox as _, NotificationLog as _, NotificationQuery,
    NotificationRetention as _, Viewer, Visibility,
};
use application::ports::participants::{ParticipantStore as _, Report, ViolationOutcome};
use domain::anticheat::ViolationKind;
use domain::authz::exam_coverage::ExamCoverage;
use domain::device::DeviceEventKind;
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::notification::{Notice, NotificationId, UNREAD_CAP};
use domain::participant::{ParticipantActor, ParticipantEvent, ParticipantId};
use domain::student::StudentId;
use domain::tenant::TenantId;
use infrastructure::postgres::{
    PgExpiredExams, PgNotifications, PgParticipants, PgPool, connect_pool,
};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use time::OffsetDateTime;
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001));

struct Db {
    _container: ContainerAsync<GenericImage>,
    base: String,
}

impl Db {
    fn url(&self, user: &str) -> String {
        format!("postgres://{user}:uji-{user}@{}/ezcbt", self.base)
    }

    async fn su(&self) -> PgConnection {
        PgConnection::connect(&self.url("postgres"))
            .await
            .expect("koneksi")
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut self.su().await)
            .await
            .expect("sql");
    }

    async fn pool(&self) -> PgPool {
        connect_pool(&self.url("ezcbt_app"), 8, 0)
            .await
            .expect("pool")
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&mut self.su().await)
            .await
            .expect("hitung")
    }
}

async fn postgres() -> Db {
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
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
    )
    .await;
    let migrator = connect_pool(&db.url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    db.exec(SEED_TENANTS).await;
    db
}

async fn add_user(db: &Db, username: &str, role: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ($1, gen_random_uuid(), $2, NULL, $3) RETURNING id",
    )
    .bind(A.as_uuid())
    .bind(username)
    .bind(role)
    .fetch_one(&mut db.su().await)
    .await
    .expect("tambah pengguna")
}

/// Ujian dan satu siswa di tenant A.
struct Fixture {
    exam: ExamId,
    student: StudentId,
}

async fn fixture(db: &Db) -> Fixture {
    let [subject, exam_type, package, exam, class, student] =
        std::array::from_fn(|_| Uuid::now_v7());
    let guru = add_user(db, "guru-1", "guru").await;
    let siswa = add_user(db, "siswa-1", "siswa").await;
    let mut su = db.su().await;
    let statements: [(&str, Vec<Uuid>); 6] = [
        (
            "INSERT INTO subjects (tenant_id, id, code, name) VALUES ($1, $2, 'IND', 'Indonesia')",
            vec![subject],
        ),
        (
            "INSERT INTO exam_types (tenant_id, id, code, name) VALUES ($1, $2, 'PSAT', 'PSAT')",
            vec![exam_type],
        ),
        (
            "INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                            exam_type_id, owner_id)
             VALUES ($1, $2, 'IND-X-PSAT-001', 'Paket', $3, 10, $4, $5)",
            vec![package, subject, exam_type, guru],
        ),
        (
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by)
             VALUES ($1, $2, 'PSAT', $3, $4, $5, 90, 75, '123456', $6)",
            vec![exam, subject, exam_type, package, guru],
        ),
        (
            "INSERT INTO classes (tenant_id, id, class_code, grade_level) VALUES ($1, $2, 'X-1', 10)",
            vec![class],
        ),
        (
            "INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
             VALUES ($1, $2, $3, 'Siswa Sintetis', $4, decode(repeat('00', 32), 'hex'))",
            vec![student, siswa, class],
        ),
    ];
    for (sql, binds) in statements {
        let mut query = sqlx::query(sql).bind(A.as_uuid());
        for id in binds {
            query = query.bind(id);
        }
        query.execute(&mut su).await.expect(sql);
    }
    Fixture {
        exam: ExamId::from_uuid(exam),
        student: StudentId::from_uuid(student),
    }
}

/// Peserta `berlangsung` dari fixture.
async fn running(db: &Db, store: &PgParticipants) -> (Fixture, ParticipantId) {
    let f = fixture(db).await;
    let id = store
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");
    store
        .transition(A, id, ParticipantEvent::Start, ParticipantActor::System)
        .await
        .expect("start");
    (f, id)
}

fn auto_submitted(exam: Option<ExamId>, count: u32) -> NewNotification {
    NewNotification {
        exam,
        student: None,
        participant: None,
        notice: Notice::AutoSubmitted { count },
    }
}

const fn latest(fetch: u32) -> NotificationQuery {
    NotificationQuery {
        before: None,
        fetch,
    }
}

async fn staff(db: &Db, username: &str) -> UserId {
    UserId::from_uuid(add_user(db, username, "proktor").await)
}

/// Pengawas seluruh sekolah.
async fn everything(store: &PgNotifications, tenant: TenantId) -> Visibility {
    let exams = store.exams(tenant).await.expect("ujian");
    Visibility {
        school: true,
        exams: exams
            .iter()
            .map(|exam| (ExamId::from_uuid(exam.id), ExamCoverage::Whole))
            .collect(),
    }
}

async fn read(store: &PgNotifications, tenant: TenantId, viewer: Viewer, fetch: u32) -> Inbox {
    let visibility = everything(store, tenant).await;
    store
        .list(tenant, viewer, &visibility, latest(fetch))
        .await
        .expect("lonceng")
}

#[tokio::test]
async fn dua_ratus_pelanggaran_bersamaan_tepat_dua_ratus_notifikasi() {
    let db = postgres().await;
    db.exec(&format!(
        "INSERT INTO tenant_settings (tenant_id, strike_limit) VALUES ('{A}', 200)
         ON CONFLICT (tenant_id) DO UPDATE SET strike_limit = 200"
    ))
    .await;
    let pool = db.pool().await;
    let participants = PgParticipants::new(pool.clone());
    let viewer = Viewer::Staff(staff(&db, "proktor-1").await);
    let (f, id) = running(&db, &participants).await;

    // Setiap laporan dikirim dua kali, seperti klien yang mengulang karena jawabannya hilang.
    let sends = (0..400_u128).map(|n| {
        let participants = participants.clone();
        tokio::spawn(async move {
            let report = Report {
                client_event_id: Uuid::from_u128(n % 200 + 1),
                kind: ViolationKind::TabHidden,
                occurred_at: OffsetDateTime::now_utc(),
            };
            participants.record_violation(A, id, report).await
        })
    });
    let mut recorded = 0;
    for send in sends.collect::<Vec<_>>() {
        if let ViolationOutcome::Done { recorded: true, .. } =
            send.await.expect("tugas").expect("laporan")
        {
            recorded += 1;
        }
    }
    assert_eq!(recorded, 200);
    assert_eq!(db.count("SELECT count(*) FROM notifications").await, 200);

    let store = PgNotifications::new(pool);
    let inbox = read(&store, A, viewer, 201).await;
    assert_eq!(inbox.unread, UNREAD_CAP);
    assert_eq!(inbox.items.len(), 200);
    let mut strikes = HashSet::new();
    for item in &inbox.items {
        assert_eq!(
            (item.exam, item.student, item.participant, item.read),
            (Some(f.exam), Some(f.student), Some(id), false)
        );
        assert_eq!(item.exam_title.as_deref(), Some("PSAT"));
        assert_eq!(item.student_name.as_deref(), Some("Siswa Sintetis"));
        assert_eq!(item.class_name.as_deref(), Some("X-1"));
        let Notice::Violation {
            kind: ViolationKind::TabHidden,
            strikes: strike,
            strike_limit: 200,
            blocked,
        } = item.notice
        else {
            panic!("{item:?}");
        };
        assert_eq!(blocked, strike == 200, "hanya yang mencapai batas");
        strikes.insert(strike);
    }
    assert_eq!(strikes, (1..=200).collect());
    assert!(
        inbox
            .items
            .is_sorted_by_key(|item| std::cmp::Reverse(item.id)),
        "terbaru lebih dulu"
    );
}

#[tokio::test]
async fn hanya_sejak_akun_dibuat_dan_penanda_baca_tidak_mundur() {
    let db = postgres().await;
    let pool = db.pool().await;
    // Penulis di luar transaksi: jalur yang sama dengan job kumpul otomatis.
    let log = PgExpiredExams::new(pool.clone());
    let store = PgNotifications::new(pool);
    let exam = fixture(&db).await.exam;
    let old = staff(&db, "lama").await;
    for count in 1..=3 {
        log.record(A, &auto_submitted(Some(exam), count)).await;
    }
    let new = staff(&db, "baru").await;
    log.record(A, &auto_submitted(None, 4)).await;

    let all = read(&store, A, Viewer::Staff(old), 10).await;
    let counts: Vec<_> = all.items.iter().map(|item| item.notice.clone()).collect();
    assert_eq!(
        counts,
        [4, 3, 2, 1].map(|count| Notice::AutoSubmitted { count })
    );
    assert_eq!(all.unread, 4);
    assert_eq!(all.items[1].exam_title.as_deref(), Some("PSAT"));
    assert_eq!(all.items[0].exam_title, None);
    let fresh = read(&store, A, Viewer::Staff(new), 10).await;
    assert_eq!((fresh.items.len(), fresh.unread), (1, 1));

    // Halaman berikutnya mulai sesudah yang terakhir tampil.
    let next = NotificationQuery {
        before: Some(all.items[1].id),
        fetch: 10,
    };
    let visibility = everything(&store, A).await;
    let rest = store
        .list(A, Viewer::Staff(old), &visibility, next)
        .await
        .expect("sisa");
    assert_eq!(rest.items, all.items[2..]);
    assert_eq!(rest.unread, 4, "hitungan tidak bergantung halaman");

    let mark = |up_to: NotificationId| store.mark_read(A, old, up_to);
    assert!(mark(all.items[1].id).await.expect("tandai"));
    // Tab lain yang masih menampilkan daftar lama tidak memundurkan penanda.
    assert!(mark(all.items[3].id).await.expect("tandai lama"));
    let after = read(&store, A, Viewer::Staff(old), 10).await;
    let flags: Vec<bool> = after.items.iter().map(|item| item.read).collect();
    assert_eq!(flags, [false, true, true, true]);
    assert_eq!(after.unread, 1);
    assert_eq!(read(&store, A, Viewer::Staff(new), 10).await.unread, 1);
    let unknown = NotificationId::from_uuid(Uuid::now_v7());
    assert!(!mark(unknown).await.expect("tidak dikenal"));

    // Impersonasi melihat semuanya sebagai sudah dibaca.
    let support = read(&store, A, Viewer::Impersonator, 10).await;
    assert_eq!((support.items.len(), support.unread), (4, 0));
    assert!(support.items.iter().all(|item| item.read));

    // Tenant lain tidak melihat dan tidak dapat menandai.
    assert!(
        read(&store, B, Viewer::Impersonator, 10)
            .await
            .items
            .is_empty()
    );
    assert!(
        !store
            .mark_read(B, old, all.items[0].id)
            .await
            .expect("tenant lain")
    );
}

/// ADR-0036: isi dan hitungannya hanya kejadian siswa yang diawasi pembacanya.
#[tokio::test]
async fn hanya_kejadian_siswa_yang_diawasi() {
    let db = postgres().await;
    let pool = db.pool().await;
    let log = PgExpiredExams::new(pool.clone());
    let store = PgNotifications::new(pool);
    let viewer = Viewer::Staff(staff(&db, "proktor-1").await);
    let Fixture { exam, student } = fixture(&db).await;
    let [slot, room, other] = std::array::from_fn(|_| Uuid::now_v7());
    db.exec(&format!(
        "INSERT INTO exam_session_slots (tenant_id, id, name) VALUES ('{A}', '{slot}', 'Sesi 1');
         INSERT INTO rooms (tenant_id, id, name) VALUES ('{A}', '{room}', 'Ruang 3');
         UPDATE students SET session_slot_id = '{slot}', room_id = '{room}';"
    ))
    .await;
    let device = |exam| NewNotification {
        exam,
        student: Some(student),
        participant: None,
        notice: Notice::Device {
            kind: DeviceEventKind::AccountInUse,
            device_label: None,
            previous_device_label: None,
        },
    };
    // 1: siswa di ujiannya; 2: kumpul otomatis ujian itu; 3: siswa tanpa ujian.
    log.record(A, &device(Some(exam))).await;
    log.record(A, &auto_submitted(Some(exam), 1)).await;
    log.record(A, &device(None)).await;
    let refs = store.exams(A).await.expect("ujian");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].id, exam.as_uuid());
    assert_eq!(store.exams(B).await.expect("B"), []);

    let part = |slots: &[Uuid], rooms: &[Uuid]| ExamCoverage::Parts {
        session_slots: slots.iter().copied().collect(),
        rooms: rooms.iter().copied().collect(),
    };
    let elsewhere = ExamId::from_uuid(other);
    for (school, exams, expected) in [
        (true, vec![(exam, ExamCoverage::Whole)], vec![3, 2, 1]),
        (false, vec![(exam, ExamCoverage::Whole)], vec![2, 1]),
        (true, vec![], vec![3]),
        (false, vec![], vec![]),
        (false, vec![(exam, part(&[slot], &[]))], vec![1]),
        (false, vec![(exam, part(&[], &[room]))], vec![1]),
        (false, vec![(exam, part(&[room], &[slot, other]))], vec![]),
        // Ruang yang sama di ujian lain tidak ikut.
        (false, vec![(elsewhere, part(&[slot], &[room]))], vec![]),
    ] {
        let visibility = Visibility { school, exams };
        let inbox = store
            .list(A, viewer, &visibility, latest(10))
            .await
            .expect("lonceng");
        let found: Vec<_> = inbox
            .items
            .iter()
            .map(|item| match (item.exam, item.student) {
                (Some(_), Some(_)) => 1,
                (Some(_), None) => 2,
                (None, _) => 3,
            })
            .collect();
        assert_eq!(found, expected, "{visibility:?}");
        assert_eq!(inbox.unread as usize, expected.len(), "{visibility:?}");
    }
}

#[tokio::test]
async fn yang_lebih_tua_dari_30_hari_dihapus_bertahap() {
    let db = postgres().await;
    let store = PgNotifications::new(db.pool().await);
    db.exec(&format!(
        "INSERT INTO notifications (tenant_id, id, created_at, kind, data)
         SELECT tenant, gen_random_uuid(), now() - age, 'system_notice',
                jsonb_build_object('kind', 'auto_submit', 'count', 1)
           FROM (VALUES ('{A}'::uuid, interval '720 hours 1 minute', 1001),
                        ('{A}'::uuid, interval '719 hours 59 minutes', 2),
                        ('{B}'::uuid, interval '800 hours', 1)) t (tenant, age, many),
                generate_series(1, many)"
    ))
    .await;
    let tenants = store.tenants().await.expect("tenant");
    assert!(tenants.contains(&A) && tenants.contains(&B));
    let mut purged = Vec::new();
    loop {
        match store.purge(A).await.expect("hapus") {
            0 => break,
            count => purged.push(count),
        }
    }
    assert_eq!(purged, [1000, 1], "paling banyak 1.000 per transaksi");
    // Tersisa: dua yang belum 30 hari di A, dan milik tenant B yang belum gilirannya.
    assert_eq!(db.count("SELECT count(*) FROM notifications").await, 3);
    assert_eq!(store.purge(B).await.expect("hapus"), 1);
}
