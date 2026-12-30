//! Anti-cheat server (PRD AC-02, AC-03, AC-04, AC-06; BE §13.6; Q-134 opsi a) dengan PostgreSQL
//! asli: strike dihitung sejak `strike_reset_at`, mencapai batas tenant memblokir dalam transaksi
//! yang sama dengan jejak pelaku sistem, `client_event_id` idempoten, indikasi fokus berhenti di
//! 100, laporan hanya dari peserta `berlangsung`, isi riwayat tidak bisa diubah atau dihapus, dan
//! isolasi tenant. Penanda pelanggaran diuji di `student_exams.rs` (F2-03.3).

use application::ports::participants::{
    IndicatorOutcome, ParticipantStore, Report, ViolationOutcome,
};
use domain::anticheat::{FOCUS_INDICATOR_LIMIT, IndicatorKind, ViolationKind};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::participant::{ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use infrastructure::postgres::{PgParticipants, connect_pool};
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

    async fn store(&self) -> PgParticipants {
        PgParticipants::new(
            connect_pool(&self.url("ezcbt_app"), 4, 0)
                .await
                .expect("pool"),
        )
    }

    /// Menjalankan `sql` sebagai `ezcbt_app` di tenant A; mengembalikan pesan galatnya.
    async fn app_error(&self, sql: &'static str, participant: Uuid) -> String {
        let mut conn = PgConnection::connect(&self.url("ezcbt_app"))
            .await
            .expect("koneksi app");
        let mut tx = conn.begin().await.expect("transaksi");
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(A.as_uuid().to_string())
            .execute(&mut *tx)
            .await
            .expect("tenant");
        sqlx::query(sql)
            .bind(A.as_uuid())
            .bind(participant)
            .execute(&mut *tx)
            .await
            .expect_err("ditolak")
            .to_string()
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
    student_user: Uuid,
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
        student_user: siswa,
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

fn violation(id: u128) -> Report<ViolationKind> {
    Report {
        client_event_id: Uuid::from_u128(id),
        kind: ViolationKind::TabHidden,
        occurred_at: OffsetDateTime::now_utc(),
    }
}

fn indicator(id: u128) -> Report<IndicatorKind> {
    Report {
        client_event_id: Uuid::from_u128(id),
        kind: IndicatorKind::RenderStalled,
        occurred_at: OffsetDateTime::now_utc(),
    }
}

fn done(
    recorded: bool,
    strikes: i64,
    strike_limit: i64,
    status: ParticipantStatus,
) -> ViolationOutcome {
    ViolationOutcome::Done {
        recorded,
        strikes,
        strike_limit,
        status,
    }
}

async fn count(db: &Db, sql: &str, participant: ParticipantId) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .bind(A.as_uuid())
        .bind(participant.as_uuid())
        .fetch_one(&mut db.su().await)
        .await
        .expect("hitung")
}

#[tokio::test]
async fn strike_mencapai_batas_memblokir_dan_dihitung_ulang_sejak_buka_blokir() {
    use ParticipantStatus::{Berlangsung, Diblokir};
    let db = postgres().await;
    let store = db.store().await;
    let (f, id) = running(&db, &store).await;

    // Tanpa baris tenant_settings: bawaan kolom (5).
    db.exec(&format!(
        "DELETE FROM tenant_settings WHERE tenant_id = '{A}'"
    ))
    .await;
    let first = store
        .record_violation(A, id, violation(1))
        .await
        .expect("v1");
    assert_eq!(first, done(true, 1, 5, Berlangsung));

    db.exec(&format!(
        "INSERT INTO tenant_settings (tenant_id, strike_limit) VALUES ('{A}', 3)"
    ))
    .await;
    let second = store
        .record_violation(A, id, violation(2))
        .await
        .expect("v2");
    assert_eq!(second, done(true, 2, 3, Berlangsung));
    // Kirim ulang: tidak dicatat dua kali.
    let again = store
        .record_violation(A, id, violation(2))
        .await
        .expect("ulang");
    assert_eq!(again, done(false, 2, 3, Berlangsung));

    let third = store
        .record_violation(A, id, violation(3))
        .await
        .expect("v3");
    assert_eq!(third, done(true, 3, 3, Diblokir));
    assert_eq!(
        sqlx::query_as::<_, (String, String, String, String, Option<Uuid>)>(
            "SELECT from_status, to_status, event, actor_type, actor_id
               FROM participant_status_history
              WHERE tenant_id = $1 AND participant_id = $2 ORDER BY id DESC LIMIT 1",
        )
        .bind(A.as_uuid())
        .bind(id.as_uuid())
        .fetch_one(&mut db.su().await)
        .await
        .expect("jejak"),
        (
            "berlangsung".to_owned(),
            "diblokir".to_owned(),
            "block".to_owned(),
            "system".to_owned(),
            None
        )
    );

    // Diblokir: laporan baru ditolak, kiriman ulang laporan yang memblokir tetap 200.
    assert_eq!(
        store
            .record_violation(A, id, violation(4))
            .await
            .expect("v4"),
        ViolationOutcome::Invalid { from: Diblokir }
    );
    assert_eq!(
        store
            .record_violation(A, id, violation(3))
            .await
            .expect("ulang v3"),
        done(false, 3, 3, Diblokir)
    );

    // Buka blokir: strike dihitung ulang, riwayat tetap ada (AC-03).
    store
        .transition(
            A,
            id,
            ParticipantEvent::Unblock,
            ParticipantActor::User(UserId::from_uuid(f.student_user)),
        )
        .await
        .expect("buka blokir");
    let fresh = store
        .record_violation(A, id, violation(5))
        .await
        .expect("v5");
    assert_eq!(fresh, done(true, 1, 3, Berlangsung));
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM exam_violations WHERE tenant_id = $1 AND participant_id = $2",
            id
        )
        .await,
        4
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM exam_focus_indicators WHERE tenant_id = $1 AND participant_id = $2",
            id
        )
        .await,
        0
    );
}

#[tokio::test]
async fn indikasi_fokus_bukan_strike_dan_berhenti_di_100() {
    let db = postgres().await;
    let store = db.store().await;
    let (_, id) = running(&db, &store).await;
    for n in 1..=FOCUS_INDICATOR_LIMIT {
        let outcome = store
            .record_indicator(A, id, indicator(n.unsigned_abs().into()))
            .await
            .expect("indikasi");
        assert_eq!(
            outcome,
            IndicatorOutcome::Done {
                recorded: true,
                count: n
            }
        );
    }
    assert_eq!(
        store
            .record_indicator(A, id, indicator(1_000))
            .await
            .expect("ke-101"),
        IndicatorOutcome::Done {
            recorded: false,
            count: FOCUS_INDICATOR_LIMIT
        }
    );
    assert_eq!(
        store
            .record_indicator(A, id, indicator(1))
            .await
            .expect("ulang"),
        IndicatorOutcome::Done {
            recorded: false,
            count: FOCUS_INDICATOR_LIMIT
        }
    );
    assert_eq!(row_status(&db, id).await, "berlangsung");
    assert_eq!(
        store
            .record_violation(A, id, violation(1))
            .await
            .expect("strike"),
        done(true, 1, 5, ParticipantStatus::Berlangsung)
    );
}

async fn row_status(db: &Db, participant: ParticipantId) -> String {
    sqlx::query_scalar("SELECT status FROM exam_participants WHERE tenant_id = $1 AND id = $2")
        .bind(A.as_uuid())
        .bind(participant.as_uuid())
        .fetch_one(&mut db.su().await)
        .await
        .expect("status")
}

#[tokio::test]
async fn laporan_hanya_dari_peserta_berlangsung_di_tenantnya() {
    let db = postgres().await;
    let store = db.store().await;
    let f = fixture(&db).await;
    let id = store
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");
    assert_eq!(
        store
            .record_violation(A, id, violation(1))
            .await
            .expect("terjadwal"),
        ViolationOutcome::Invalid {
            from: ParticipantStatus::Terjadwal
        }
    );
    assert_eq!(
        store
            .record_indicator(A, id, indicator(1))
            .await
            .expect("terjadwal"),
        IndicatorOutcome::Invalid {
            from: ParticipantStatus::Terjadwal
        }
    );
    assert_eq!(
        store
            .record_violation(B, id, violation(1))
            .await
            .expect("tenant lain"),
        ViolationOutcome::NotFound
    );
    assert_eq!(
        store
            .record_indicator(B, id, indicator(1))
            .await
            .expect("tenant lain"),
        IndicatorOutcome::NotFound
    );
    let missing = ParticipantId::from_uuid(Uuid::now_v7());
    assert_eq!(
        store
            .record_violation(A, missing, violation(1))
            .await
            .expect("tidak ada"),
        ViolationOutcome::NotFound
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM exam_violations WHERE tenant_id = $1 AND participant_id = $2",
            id
        )
        .await,
        0
    );
}

#[tokio::test]
async fn riwayat_append_only_di_partisi_bulan_berjalan() {
    let db = postgres().await;
    let store = db.store().await;
    let (_, id) = running(&db, &store).await;
    store
        .record_violation(A, id, violation(1))
        .await
        .expect("v");
    store
        .record_indicator(A, id, indicator(2))
        .await
        .expect("i");

    let month = OffsetDateTime::now_utc();
    for parent in ["exam_violations", "exam_focus_indicators"] {
        let partition = format!(
            "{parent}_p{:04}{:02}",
            month.year(),
            u8::from(month.month())
        );
        let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {partition}"
        )))
        .fetch_one(&mut db.su().await)
        .await
        .expect("partisi");
        assert_eq!(rows, 1, "{partition}");
    }
    for sql in [
        "UPDATE exam_violations SET type = 'window_blur' WHERE tenant_id = $1 AND participant_id = $2",
        "UPDATE exam_violations SET created_at = now() WHERE tenant_id = $1 AND participant_id = $2",
        "DELETE FROM exam_violations WHERE tenant_id = $1 AND participant_id = $2",
        "UPDATE exam_focus_indicators SET type = 'render_stalled'
          WHERE tenant_id = $1 AND participant_id = $2",
        "DELETE FROM exam_focus_indicators WHERE tenant_id = $1 AND participant_id = $2",
    ] {
        let err = db.app_error(sql, id.as_uuid()).await;
        assert!(err.contains("permission denied"), "{sql}: {err}");
    }
    let err = db
        .app_error(
            "INSERT INTO exam_violations
                 (tenant_id, id, exam_id, participant_id, client_event_id, type, occurred_at)
             SELECT $1, gen_random_uuid(), exam_id, id, gen_random_uuid(), 'copy_paste', now()
               FROM exam_participants WHERE tenant_id = $1 AND id = $2",
            id.as_uuid(),
        )
        .await;
    assert!(err.contains("exam_violations_type_check"), "{err}");
}
