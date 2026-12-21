//! Peserta ujian dan perpindahan statusnya (PRD EXM-11; BE §13.5; Q-130 opsi a) dengan PostgreSQL
//! asli: baris peserta dibuat idempoten, delapan perpindahan diagram tercatat dengan pelakunya,
//! kolom waktu mengikuti perpindahan, perpindahan di luar diagram tidak mengubah apa pun, jejak
//! hanya dapat ditambah, dan isolasi tenant. Seluruh pasangan status × peristiwa diuji di domain.

use application::ports::participants::{ParticipantStore, TransitionOutcome};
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

/// Status dan kolom waktu baris peserta.
#[derive(Debug, sqlx::FromRow)]
struct Row {
    status: String,
    started_at: Option<OffsetDateTime>,
    finished_at: Option<OffsetDateTime>,
    strike_reset_at: Option<OffsetDateTime>,
}

async fn row(db: &Db, participant: ParticipantId) -> Row {
    sqlx::query_as(
        "SELECT status, started_at, finished_at, strike_reset_at
           FROM exam_participants WHERE tenant_id = $1 AND id = $2",
    )
    .bind(A.as_uuid())
    .bind(participant.as_uuid())
    .fetch_one(&mut db.su().await)
    .await
    .expect("peserta")
}

/// Jejak peserta urut waktu: (dari, ke, peristiwa, jenis pelaku, ID pelaku).
async fn history(
    db: &Db,
    participant: ParticipantId,
) -> Vec<(String, String, String, String, Option<Uuid>)> {
    sqlx::query_as(
        "SELECT from_status, to_status, event, actor_type, actor_id
           FROM participant_status_history
          WHERE tenant_id = $1 AND participant_id = $2 ORDER BY id",
    )
    .bind(A.as_uuid())
    .bind(participant.as_uuid())
    .fetch_all(&mut db.su().await)
    .await
    .expect("jejak")
}

fn user(id: Uuid) -> ParticipantActor {
    ParticipantActor::User(UserId::from_uuid(id))
}

#[tokio::test]
async fn perpindahan_mencatat_jejak_pelaku_dan_kolom_waktu() {
    let db = postgres().await;
    let store = db.store().await;
    let f = fixture(&db).await;
    let staf = add_user(&db, "pengawas-1", "pengawas").await;

    // Baris peserta dibuat sekali berstatus `terjadwal`, tanpa jejak.
    let id = store
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");
    assert_eq!(
        store.ensure(A, f.exam, f.student).await.expect("ensure"),
        Some(id)
    );
    let fresh = row(&db, id).await;
    assert_eq!(fresh.status, "terjadwal");
    assert_eq!(
        (fresh.started_at, fresh.finished_at, fresh.strike_reset_at),
        (None, None, None)
    );
    assert!(history(&db, id).await.is_empty());

    use ParticipantEvent as E;
    use ParticipantStatus as S;
    let step = async |event, actor, from, to| {
        assert_eq!(
            store
                .transition(A, id, event, actor)
                .await
                .expect("transition"),
            TransitionOutcome::Changed { from, to },
            "{event:?}"
        );
        row(&db, id).await
    };
    let started = step(E::Start, user(f.student_user), S::Terjadwal, S::Berlangsung).await;
    let started_at = started.started_at.expect("started_at");
    let blocked = step(
        E::Block,
        ParticipantActor::System,
        S::Berlangsung,
        S::Diblokir,
    )
    .await;
    assert_eq!(blocked.strike_reset_at, None);
    let unblocked = step(E::Unblock, user(staf), S::Diblokir, S::Berlangsung).await;
    assert!(unblocked.strike_reset_at.is_some());
    let kicked = step(E::Kick, user(staf), S::Berlangsung, S::Terjadwal).await;
    assert_eq!(kicked.started_at, Some(started_at));
    let restarted = step(E::Start, user(f.student_user), S::Terjadwal, S::Berlangsung).await;
    assert_eq!(restarted.started_at, Some(started_at));
    let forced = step(E::ForceSubmit, user(staf), S::Berlangsung, S::Selesai).await;
    assert!(forced.finished_at.is_some());
    let reopened = step(E::Reopen, user(staf), S::Selesai, S::Berlangsung).await;
    assert_eq!(reopened.finished_at, None);
    step(
        E::Block,
        ParticipantActor::System,
        S::Berlangsung,
        S::Diblokir,
    )
    .await;
    step(E::Kick, user(staf), S::Diblokir, S::Terjadwal).await;
    step(E::Start, user(f.student_user), S::Terjadwal, S::Berlangsung).await;
    step(
        E::Block,
        ParticipantActor::System,
        S::Berlangsung,
        S::Diblokir,
    )
    .await;
    step(
        E::AutoSubmit,
        ParticipantActor::System,
        S::Diblokir,
        S::Selesai,
    )
    .await;
    step(E::Reopen, user(staf), S::Selesai, S::Berlangsung).await;
    let done = step(E::Submit, user(f.student_user), S::Berlangsung, S::Selesai).await;
    assert_eq!(done.status, "selesai");
    assert_eq!(done.started_at, Some(started_at));

    let trail = history(&db, id).await;
    let s = |v: &str| v.to_owned();
    let student = Some(f.student_user);
    let proctor = Some(staf);
    assert_eq!(
        trail,
        [
            (
                s("terjadwal"),
                s("berlangsung"),
                s("start"),
                s("user"),
                student
            ),
            (
                s("berlangsung"),
                s("diblokir"),
                s("block"),
                s("system"),
                None
            ),
            (
                s("diblokir"),
                s("berlangsung"),
                s("unblock"),
                s("user"),
                proctor
            ),
            (
                s("berlangsung"),
                s("terjadwal"),
                s("kick"),
                s("user"),
                proctor
            ),
            (
                s("terjadwal"),
                s("berlangsung"),
                s("start"),
                s("user"),
                student
            ),
            (
                s("berlangsung"),
                s("selesai"),
                s("force_submit"),
                s("user"),
                proctor
            ),
            (
                s("selesai"),
                s("berlangsung"),
                s("reopen"),
                s("user"),
                proctor
            ),
            (
                s("berlangsung"),
                s("diblokir"),
                s("block"),
                s("system"),
                None
            ),
            (s("diblokir"), s("terjadwal"), s("kick"), s("user"), proctor),
            (
                s("terjadwal"),
                s("berlangsung"),
                s("start"),
                s("user"),
                student
            ),
            (
                s("berlangsung"),
                s("diblokir"),
                s("block"),
                s("system"),
                None
            ),
            (
                s("diblokir"),
                s("selesai"),
                s("auto_submit"),
                s("system"),
                None
            ),
            (
                s("selesai"),
                s("berlangsung"),
                s("reopen"),
                s("user"),
                proctor
            ),
            (
                s("berlangsung"),
                s("selesai"),
                s("submit"),
                s("user"),
                student
            ),
        ]
    );
}

#[tokio::test]
async fn perpindahan_di_luar_diagram_tidak_mengubah_apa_pun() {
    let db = postgres().await;
    let store = db.store().await;
    let f = fixture(&db).await;
    let id = store
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");
    let system = ParticipantActor::System;

    for event in [
        ParticipantEvent::Kick,
        ParticipantEvent::Submit,
        ParticipantEvent::Reopen,
    ] {
        assert_eq!(
            store
                .transition(A, id, event, system)
                .await
                .expect("transition"),
            TransitionOutcome::Invalid {
                from: ParticipantStatus::Terjadwal
            },
            "{event:?}"
        );
    }
    let before = row(&db, id).await;
    assert_eq!(before.status, "terjadwal");
    assert!(history(&db, id).await.is_empty());

    store
        .transition(A, id, ParticipantEvent::Start, system)
        .await
        .expect("start");
    store
        .transition(A, id, ParticipantEvent::Submit, system)
        .await
        .expect("submit");
    // Keluarkan dari `selesai` tidak diizinkan (EXM-11).
    assert_eq!(
        store
            .transition(A, id, ParticipantEvent::Kick, system)
            .await
            .expect("kick"),
        TransitionOutcome::Invalid {
            from: ParticipantStatus::Selesai
        }
    );
    let after = row(&db, id).await;
    assert_eq!(after.status, "selesai");
    assert!(after.finished_at.is_some());
    assert_eq!(history(&db, id).await.len(), 2);

    let missing = ParticipantId::from_uuid(Uuid::now_v7());
    assert_eq!(
        store
            .transition(A, missing, ParticipantEvent::Start, system)
            .await
            .expect("transition"),
        TransitionOutcome::NotFound
    );
}

#[tokio::test]
async fn peserta_hanya_untuk_ujian_dan_siswa_yang_ada_di_tenantnya() {
    let db = postgres().await;
    let store = db.store().await;
    let f = fixture(&db).await;
    let id = store
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");

    // Tenant lain tidak melihat ujian, siswa, maupun pesertanya (RLS).
    assert_eq!(
        store.ensure(B, f.exam, f.student).await.expect("ensure"),
        None
    );
    assert_eq!(
        store
            .transition(B, id, ParticipantEvent::Start, ParticipantActor::System)
            .await
            .expect("transition"),
        TransitionOutcome::NotFound
    );
    let unknown = StudentId::from_uuid(Uuid::now_v7());
    assert_eq!(
        store.ensure(A, f.exam, unknown).await.expect("ensure"),
        None
    );

    // Ujian terhapus tidak lagi punya peserta.
    sqlx::query("UPDATE exams SET deleted_at = now() WHERE tenant_id = $1 AND id = $2")
        .bind(A.as_uuid())
        .bind(f.exam.as_uuid())
        .execute(&mut db.su().await)
        .await
        .expect("hapus ujian");
    assert_eq!(
        store.ensure(A, f.exam, f.student).await.expect("ensure"),
        None
    );
}

#[tokio::test]
async fn jejak_hanya_ditambah_dan_kolom_konsisten() {
    let db = postgres().await;
    let store = db.store().await;
    let f = fixture(&db).await;
    let id = store
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");
    store
        .transition(A, id, ParticipantEvent::Start, ParticipantActor::System)
        .await
        .expect("start");
    let id = id.as_uuid();

    for sql in [
        "UPDATE participant_status_history SET event = 'kick'
          WHERE tenant_id = $1 AND participant_id = $2",
        "DELETE FROM participant_status_history WHERE tenant_id = $1 AND participant_id = $2",
        "DELETE FROM exam_participants WHERE tenant_id = $1 AND id = $2",
    ] {
        let err = db.app_error(sql, id).await;
        assert!(err.contains("permission denied"), "{sql}: {err}");
    }
    for (sql, constraint) in [
        (
            "INSERT INTO participant_status_history
                 (tenant_id, id, participant_id, from_status, to_status, event, actor_type)
             VALUES ($1, gen_random_uuid(), $2, 'berlangsung', 'diblokir', 'block', 'user')",
            "participant_status_history_actor_check",
        ),
        (
            "UPDATE exam_participants SET status = 'selesai' WHERE tenant_id = $1 AND id = $2",
            "exam_participants_finished_check",
        ),
        (
            "UPDATE exam_participants SET started_at = NULL WHERE tenant_id = $1 AND id = $2",
            "exam_participants_started_check",
        ),
    ] {
        let err = db.app_error(sql, id).await;
        assert!(err.contains(constraint), "{sql}: {err}");
    }
}
