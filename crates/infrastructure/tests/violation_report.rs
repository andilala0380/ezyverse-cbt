//! Linimasa Laporan Pelanggaran (PRD AUD-01; Q-175 opsi a) dengan PostgreSQL asli: keenam sumber
//! dalam satu urutan yang sama di setiap ukuran halaman, juga bila waktunya sama, saringan jenis,
//! kelas, dan siswa, tambahan waktu satu sesi, pelaku staf dan sistem, serta isolasi tenant dan
//! ujian. Data sintetis.

use std::net::{IpAddr, Ipv4Addr};

use application::ports::authz::{
    Action, Authorizer, EffectivePermissions, ExamRef, Principal, Resource,
};
use application::ports::violation_report::{TimelineActor, TimelineDetail, TimelineEntry};
use application::violation_report::{ReadViolationReport, TimelineInput};
use domain::authz::exam_coverage::ExamCoverage;
use domain::exam::ExamId;
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use infrastructure::postgres::{PgExams, PgPool, PgViolationReport, connect_pool};
use shared::error::{AppError, ErrorCode};
use shared::pagination::Page;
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
/// Pembuat ujian bernama profil "Bu Guru", dan proktor tanpa profil.
const GURU: Uuid = id(1);
const PROKTOR: Uuid = id(5);
/// Kelas peserta ujian, dan kelas yang bukan peserta.
const X1: Uuid = id(31);
const X2: Uuid = id(32);
const X3: Uuid = id(33);
const SESI_1: Uuid = id(41);
const SESI_2: Uuid = id(42);
const UJIAN: ExamId = ExamId::from_uuid(id(51));
const UJIAN_LAIN: ExamId = ExamId::from_uuid(id(52));

fn student(n: u128) -> Uuid {
    id(0x2_0000 + n)
}

async fn exec(su: &str, sql: &str) {
    let mut conn = PgConnection::connect(su).await.expect("koneksi");
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&mut conn)
        .await
        .expect("sql");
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
    let app = connect_pool(&url("ezcbt_app"), 1, 0).await.expect("pool");
    (container, su, app)
}

/// Siswa: 1 dan 4 di X-1 Sesi 1 (4 belum mulai), 2 di X-2 Sesi 2, 3 di X-3 Sesi 1 yang kelasnya
/// bukan peserta. Yang sudah mulai: 1 dan 2.
fn seed() -> String {
    let a = A.as_uuid();
    let (s, t, p) = (id(2), id(3), id(4));
    let mut sql = format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ('{a}', '{GURU}', 'guru-1', NULL, 'guru'),
                ('{a}', '{PROKTOR}', 'proktor-1', NULL, 'proktor');
         INSERT INTO staff_profiles (tenant_id, user_id, name) VALUES ('{a}', '{GURU}', 'Bu Guru');
         INSERT INTO subjects (tenant_id, id, code, name) VALUES ('{a}', '{s}', 'MTK', 'Matematika');
         INSERT INTO exam_types (tenant_id, id, code, name) VALUES ('{a}', '{t}', 'PAS', 'PAS');
         INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                        exam_type_id, owner_id)
         VALUES ('{a}', '{p}', 'MTK-X-PAS-001', 'Paket', '{s}', 10, '{t}', '{GURU}');
         INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ('{a}', '{X1}', 'X-1', 10), ('{a}', '{X2}', 'X-2', 10), ('{a}', '{X3}', 'X-3', 10);
         INSERT INTO exam_session_slots (tenant_id, id, name)
         VALUES ('{a}', '{SESI_1}', 'Sesi 1'), ('{a}', '{SESI_2}', 'Sesi 2');"
    );
    for exam in [UJIAN, UJIAN_LAIN] {
        sql.push_str(&format!(
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by)
             VALUES ('{a}', '{exam}', 'PAS', '{s}', '{t}', '{p}', 90, 75, '123456', '{GURU}');
             INSERT INTO exam_classes (tenant_id, exam_id, class_id)
             VALUES ('{a}', '{exam}', '{X1}'), ('{a}', '{exam}', '{X2}');
             INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
             VALUES ('{a}', '{exam}', '{SESI_1}', now() - interval '1 hour', now() + interval '1 hour'),
                    ('{a}', '{exam}', '{SESI_2}', now() - interval '1 hour', now() + interval '1 hour');"
        ));
    }
    for (n, name, class, slot) in [
        (1, "Ani", X1, SESI_1),
        (2, "Budi", X2, SESI_2),
        (3, "Cici", X3, SESI_1),
        (4, "Dodi", X1, SESI_1),
    ] {
        sql.push_str(&format!(
            "INSERT INTO users (tenant_id, id, username, password_hash, role)
             VALUES ('{a}', '{}', 'siswa-{n}', NULL, 'siswa');
             INSERT INTO students (tenant_id, id, user_id, nisn, name, class_id, religion,
                                   session_slot_id, card_password_enc)
             VALUES ('{a}', '{}', '{}', '{n:010}', '{name}', '{class}', 'Islam', '{slot}',
                     decode(repeat('00', 60), 'hex'));",
            id(0x1_0000 + n),
            student(n),
            id(0x1_0000 + n),
        ));
    }
    for (exam, base) in [(UJIAN, 0x3_0000), (UJIAN_LAIN, 0x4_0000)] {
        for n in [1, 2] {
            sql.push_str(&format!(
                "INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status, started_at)
                 VALUES ('{a}', '{}', '{exam}', '{}', 'berlangsung', now() - interval '30 minutes');",
                id(base + n),
                student(n)
            ));
        }
    }
    sql
}

/// Keenam jenis di `exam` dengan ID mulai `base`. Yang berwaktu sama urut menurut ID, dan ID-nya
/// sengaja tidak urut menurut jenis.
fn events(exam: ExamId, participants: u128, base: u128) -> String {
    let a = A.as_uuid();
    let (p1, p2) = (id(participants + 1), id(participants + 2));
    let e = |n: u128| id(base + n);
    let at = |minutes: u32| format!("date_trunc('minute', now()) - interval '{minutes} minutes'");
    format!(
        "INSERT INTO exam_violations (tenant_id, id, created_at, exam_id, participant_id,
                                      client_event_id, type, occurred_at, unblocked_at, unblocked_by,
                                      resolved_at, resolved_by)
         VALUES ('{a}', '{}', {t20}, '{exam}', '{p1}', gen_random_uuid(), 'tab_hidden', {t20},
                 now(), '{PROKTOR}', now(), '{GURU}'),
                ('{a}', '{}', {t10}, '{exam}', '{p2}', gen_random_uuid(), 'window_blur', {t20},
                 NULL, NULL, NULL, NULL);
         INSERT INTO exam_focus_indicators (tenant_id, id, created_at, exam_id, participant_id,
                                            client_event_id, type, occurred_at)
         VALUES ('{a}', '{}', {t10}, '{exam}', '{p1}', gen_random_uuid(), 'render_stalled', {t10});
         INSERT INTO exam_warnings (tenant_id, id, created_at, exam_id, participant_id, message,
                                    created_by, acknowledged_at)
         VALUES ('{a}', '{}', {t10}, '{exam}', '{p1}', 'Fokus.', '{GURU}', now());
         INSERT INTO exam_force_submits (tenant_id, id, created_at, exam_id, participant_id,
                                         actor_type, actor_id, previous_status, reason)
         VALUES ('{a}', '{}', {t10}, '{exam}', '{p1}', 'staff', '{PROKTOR}', 'diblokir', NULL),
                ('{a}', '{}', {t2}, '{exam}', '{p2}', 'system', NULL, 'berlangsung', 'time_over');
         INSERT INTO exam_time_extensions (tenant_id, id, created_at, exam_id, session_slot_id,
                                           participant_id, minutes, reason, created_by)
         VALUES ('{a}', '{}', {t10}, '{exam}', '{SESI_1}', NULL, 10, 'Listrik padam', '{PROKTOR}'),
                ('{a}', '{}', {t5}, '{exam}', NULL, '{p2}', 5, NULL, '{GURU}');
         INSERT INTO device_change_requests (tenant_id, id, exam_id, student_id, kind, status,
                                             device_id, device_label, previous_device_label, ip,
                                             requested_at, decided_by, decided_at, reason,
                                             expires_at, used_at)
         VALUES ('{a}', '{}', '{exam}', '{}', 'device_change', 'approved', 'b', 'HP', 'Laptop',
                 '203.0.113.7', {t10}, '{GURU}', now(), NULL, now(), now()),
                ('{a}', '{}', '{exam}', '{}', 'login_reset', 'pending', 'c', NULL, NULL, NULL,
                 {t30}, NULL, NULL, NULL, NULL, NULL),
                ('{a}', '{}', '{exam}', '{}', 'device_change', 'rejected', 'd', 'HP', NULL, NULL,
                 {t1}, '{PROKTOR}', now(), 'Tetap di tempat', NULL, NULL);",
        e(9),
        e(3),
        e(2),
        e(6),
        e(1),
        e(10),
        e(4),
        e(8),
        e(5),
        student(1),
        e(7),
        student(4),
        e(11),
        student(2),
        t30 = at(30),
        t20 = at(20),
        t10 = at(10),
        t5 = at(5),
        t2 = at(2),
        t1 = at(1),
    )
}

/// Mengizinkan semua aksi pada cakupan ini; keputusannya diuji di `cedar::decision`.
struct Covers(ExamCoverage);

impl Authorizer for Covers {
    async fn exam_coverage(
        &self,
        _: &Principal,
        _: Action,
        _: &ExamRef,
    ) -> Result<ExamCoverage, AppError> {
        Ok(self.0.clone())
    }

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

type Report = ReadViolationReport<PgExams, PgViolationReport, Covers>;

fn input(kind: &str, class: Option<Uuid>, student: Option<Uuid>) -> TimelineInput {
    TimelineInput {
        kind: Some(kind.to_owned()),
        class_id: class.map(|id| id.to_string()),
        student_id: student.map(|id| id.to_string()),
        cursor: None,
        limit: Some(200),
    }
}

async fn read(report: &Report, input: TimelineInput) -> Page<TimelineEntry> {
    report
        .timeline(&who(A), UJIAN, input)
        .await
        .expect("linimasa")
}

/// Nomor kejadian (lihat [`events`]) semua halaman berukuran `limit`.
async fn numbers(report: &Report, input: TimelineInput, limit: u32) -> Vec<u128> {
    let mut next = TimelineInput {
        limit: Some(limit),
        ..input
    };
    let mut found = Vec::new();
    loop {
        let page = read(report, next.clone()).await;
        assert!(page.items.len() <= limit as usize);
        found.extend(
            page.items
                .iter()
                .map(|entry| entry.id.as_u128() - id(0x5_0000).as_u128()),
        );
        match page.next_cursor {
            Some(cursor) => {
                assert_eq!(page.items.len(), limit as usize, "halaman penuh");
                next.cursor = Some(cursor);
            }
            None => return found,
        }
    }
}

#[tokio::test]
async fn enam_jenis_urut_di_setiap_ukuran_halaman_dan_saringan() {
    let (_pg, su, pool) = postgres().await;
    exec(&su, &events(UJIAN, 0x3_0000, 0x5_0000)).await;
    exec(&su, &events(UJIAN_LAIN, 0x4_0000, 0x6_0000)).await;
    let report = Report::new(
        PgExams::new(pool.clone()),
        PgViolationReport::new(pool.clone()),
        Covers(ExamCoverage::Whole),
    );

    // 7 (30 menit lalu), 9 (20), 1–6 (10, waktu sama), 8 (5), 10 (2), 11 (1).
    let all = [7, 9, 1, 2, 3, 4, 5, 6, 8, 10, 11];
    for limit in 1..=12 {
        assert_eq!(
            numbers(&report, input("", None, None), limit).await,
            all,
            "limit {limit}"
        );
    }

    // Tambahan waktu Sesi 1 (4) hanya ikut kelas dan siswa peserta di sesi itu, juga yang belum
    // mulai; X-3 ada di Sesi 1 tetapi bukan peserta ujian ini.
    for (kind, class, who, expected) in [
        ("violation", None, None, vec![9, 3]),
        ("focus_indicator", None, None, vec![2]),
        ("warning", None, None, vec![6]),
        ("force_submit", None, None, vec![1, 10]),
        ("time_extension", None, None, vec![4, 8]),
        ("device_request", None, None, vec![7, 5, 11]),
        ("warning,force_submit", None, None, vec![1, 6, 10]),
        ("", Some(X1), None, vec![7, 9, 1, 2, 4, 5, 6]),
        ("", Some(X2), None, vec![3, 8, 10, 11]),
        ("", Some(X3), None, vec![]),
        ("", None, Some(student(1)), vec![9, 1, 2, 4, 5, 6]),
        ("", None, Some(student(2)), vec![3, 8, 10, 11]),
        ("", None, Some(student(3)), vec![]),
        ("", None, Some(student(4)), vec![7, 4]),
        ("", Some(X2), Some(student(1)), vec![]),
        ("time_extension", Some(X1), None, vec![4]),
        (
            "violation,time_extension",
            None,
            Some(student(2)),
            vec![3, 8],
        ),
    ] {
        for limit in [1, 3, 200] {
            assert_eq!(
                numbers(&report, input(kind, class, who), limit).await,
                expected,
                "{kind} {class:?} {who:?} limit {limit}"
            );
        }
    }

    let page = read(&report, input("", None, None)).await;
    let row = |n: u128| {
        page.items
            .iter()
            .find(|entry| entry.id == id(0x5_0000 + n))
            .expect("baris")
    };
    let name = |n: u128| row(n).student.as_ref().map(|s| s.name.as_str());
    let staff = |name: &str| {
        Some(TimelineActor::Staff {
            name: name.to_owned(),
        })
    };
    // Pelaku: nama profil, username bila tanpa profil, sistem, atau siswanya sendiri.
    for (n, actor) in [
        (1, staff("proktor-1")),
        (2, None),
        (3, None),
        (4, staff("proktor-1")),
        (5, staff("Bu Guru")),
        (6, staff("Bu Guru")),
        (7, None),
        (8, staff("Bu Guru")),
        (9, None),
        (10, Some(TimelineActor::System)),
        (11, staff("proktor-1")),
    ] {
        assert_eq!(row(n).actor, actor, "{n}");
    }
    assert_eq!(
        (name(9), name(7), name(4)),
        (Some("Ani"), Some("Dodi"), None)
    );
    let first = row(9).student.as_ref().expect("siswa");
    assert_eq!(
        (first.class_name.as_str(), first.nisn.as_deref()),
        ("X-1", Some("0000000001"))
    );

    match &row(9).detail {
        TimelineDetail::Violation {
            unblocked: Some(unblocked),
            resolved: Some(resolved),
            ..
        } => assert_eq!(
            (unblocked.by_name.as_str(), resolved.by_name.as_str()),
            ("proktor-1", "Bu Guru")
        ),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &row(3).detail,
        TimelineDetail::Violation { unblocked: None, resolved: None, occurred_at, .. }
            if *occurred_at < row(3).at
    ));
    assert!(matches!(
        &row(4).detail,
        TimelineDetail::TimeExtension { minutes: 10, reason: Some(reason), session_slot_name: Some(slot) }
            if reason == "Listrik padam" && slot == "Sesi 1"
    ));
    assert!(matches!(
        &row(8).detail,
        TimelineDetail::TimeExtension {
            minutes: 5,
            reason: None,
            session_slot_name: None
        }
    ));
    assert!(matches!(
        &row(10).detail,
        TimelineDetail::ForceSubmit { reason: Some(reason), .. } if reason == "time_over"
    ));
    assert!(matches!(
        &row(11).detail,
        TimelineDetail::DeviceRequest { reason: Some(reason), used_at: None, .. }
            if reason == "Tetap di tempat"
    ));

    // Ujian sekolah lain tidak pernah ada.
    let err = report
        .timeline(&who(B), UJIAN, TimelineInput::default())
        .await
        .expect_err("tenant lain");
    assert_eq!(err.code(), ErrorCode::NotFound);
}

/// ADR-0036: pengawas sesi atau ruang hanya melihat siswanya, dan tambahan waktu sesi siswa itu.
#[tokio::test]
async fn cakupan_sebagian_hanya_memuat_siswa_sesi_atau_ruang_itu() {
    let (_pg, su, pool) = postgres().await;
    exec(&su, &events(UJIAN, 0x3_0000, 0x5_0000)).await;
    let (a, ruang, kosong) = (A.as_uuid(), id(0x71), id(0x72));
    exec(
        &su,
        &format!(
            "INSERT INTO rooms (tenant_id, id, name)
             VALUES ('{a}', '{ruang}', 'Ruang 3'), ('{a}', '{kosong}', 'Ruang 4');
             UPDATE students SET room_id = '{ruang}' WHERE id IN ('{}', '{}');",
            student(3),
            student(4)
        ),
    )
    .await;
    for (slots, rooms, class, expected) in [
        (vec![SESI_1], vec![], None, vec![7, 9, 1, 2, 4, 5, 6]),
        (vec![SESI_2], vec![], None, vec![3, 8, 10, 11]),
        (vec![], vec![ruang], None, vec![7, 4]),
        (vec![], vec![kosong], None, vec![]),
        (vec![SESI_2], vec![ruang], None, vec![7, 3, 4, 8, 10, 11]),
        // Saringan dipersempit, bukan diperluas, oleh cakupan.
        (vec![], vec![ruang], Some(X2), vec![]),
        (vec![SESI_2], vec![ruang], Some(X1), vec![7, 4]),
    ] {
        let coverage = ExamCoverage::Parts {
            session_slots: slots.iter().copied().collect(),
            rooms: rooms.iter().copied().collect(),
        };
        let report = Report::new(
            PgExams::new(pool.clone()),
            PgViolationReport::new(pool.clone()),
            Covers(coverage),
        );
        for limit in [1, 200] {
            let found = numbers(&report, input("", class, None), limit).await;
            assert_eq!(
                found, expected,
                "{slots:?} {rooms:?} {class:?} limit {limit}"
            );
        }
    }
}
