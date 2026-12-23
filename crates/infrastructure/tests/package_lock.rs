//! Saringan soal dan kunci paket (PRD QB-11, QB-12, LOGIC-007; Q-135 opsi a) dengan PostgreSQL
//! asli: paket terkunci setelah ada peserta mulai, termasuk setelah ujiannya dihapus; mutasi soal
//! dan wacana ditolak; mulai dan mutasi saling menunggu lewat kunci baris paket; saringan tipe dan
//! *Tanpa Kunci* mempertahankan nomor soal di paket; ringkasan tanpa saringan; isolasi tenant.

use std::time::Duration;

use application::ports::audit::AuditEntry;
use application::ports::participants::{ParticipantStore, StartOutcome};
use application::ports::passages::{NewPassage, PassageDeleted, PassageSaved, PassageStore};
use application::ports::question_packages::QuestionPackageStore;
use application::ports::questions::{
    NewQuestion, QuestionBody, QuestionDeleted, QuestionOption, QuestionQuery, QuestionSaved,
    QuestionStore,
};
use domain::audit::{Actor, AuditAction};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::question_bank::{
    PassageId, QuestionId, QuestionPackageId, QuestionPartId, QuestionType, QuestionWeight,
};
use domain::student::StudentId;
use domain::tenant::TenantId;
use infrastructure::postgres::{
    PgParticipants, PgPassages, PgQuestionPackages, PgQuestions, connect_pool,
};
use sqlx::{Connection, PgConnection, PgPool};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001));

/// Waktu tunggu untuk memastikan transaksi lain tertahan kunci baris.
const BLOCKED: Duration = Duration::from_millis(500);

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
        connect_pool(&self.url("ezcbt_app"), 4, 0)
            .await
            .expect("pool")
    }

    /// Koneksi `ezcbt_app` di dalam transaksi tenant `tenant` yang dibuka dengan `BEGIN`.
    async fn app_tx(&self, tenant: TenantId) -> PgConnection {
        let mut conn = PgConnection::connect(&self.url("ezcbt_app"))
            .await
            .expect("koneksi app");
        sqlx::raw_sql("BEGIN")
            .execute(&mut conn)
            .await
            .expect("begin");
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant.as_uuid().to_string())
            .execute(&mut conn)
            .await
            .expect("tenant");
        conn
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

/// Paket, ujian yang memakainya, dan satu siswa di tenant A; `n` membedakan kode dan username.
struct Fixture {
    guru: UserId,
    package: QuestionPackageId,
    exam: ExamId,
    student: StudentId,
    student_user: UserId,
}

async fn fixture(db: &Db, n: u32) -> Fixture {
    let [
        subject,
        exam_type,
        package,
        exam,
        class,
        student,
        guru,
        siswa,
    ] = std::array::from_fn(|_| Uuid::now_v7());
    let mut su = db.su().await;
    let statements: [(String, Vec<Uuid>); 8] = [
        (
            format!(
                "INSERT INTO users (tenant_id, id, username, password_hash, role)
                 VALUES ($1, $2, 'guru-{n}', NULL, 'guru')"
            ),
            vec![guru],
        ),
        (
            format!(
                "INSERT INTO users (tenant_id, id, username, password_hash, role)
                 VALUES ($1, $2, 'siswa-{n}', NULL, 'siswa')"
            ),
            vec![siswa],
        ),
        (
            format!(
                "INSERT INTO subjects (tenant_id, id, code, name) VALUES ($1, $2, 'M{n}', 'Mapel')"
            ),
            vec![subject],
        ),
        (
            format!(
                "INSERT INTO exam_types (tenant_id, id, code, name) VALUES ($1, $2, 'J{n}', 'Jenis')"
            ),
            vec![exam_type],
        ),
        (
            format!(
                "INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                                exam_type_id, owner_id)
                 VALUES ($1, $2, 'M{n}-X-J{n}-001', 'Paket', $3, 10, $4, $5)"
            ),
            vec![package, subject, exam_type, guru],
        ),
        (
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by)
             VALUES ($1, $2, 'PSAT', $3, $4, $5, 90, 75, '123456', $6)"
                .to_owned(),
            vec![exam, subject, exam_type, package, guru],
        ),
        (
            format!(
                "INSERT INTO classes (tenant_id, id, class_code, grade_level) VALUES ($1, $2, 'X-{n}', 10)"
            ),
            vec![class],
        ),
        (
            "INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
             VALUES ($1, $2, $3, 'Siswa Sintetis', $4, decode(repeat('00', 32), 'hex'))"
                .to_owned(),
            vec![student, siswa, class],
        ),
    ];
    for (sql, binds) in statements {
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.clone())).bind(A.as_uuid());
        for id in binds {
            query = query.bind(id);
        }
        query.execute(&mut su).await.expect(&sql);
    }
    Fixture {
        guru: UserId::from_uuid(guru),
        package: QuestionPackageId::from_uuid(package),
        exam: ExamId::from_uuid(exam),
        student: StudentId::from_uuid(student),
        student_user: UserId::from_uuid(siswa),
    }
}

fn audit(action: AuditAction) -> AuditEntry {
    AuditEntry::new(Actor::System, action, None)
}

fn body(options: &[bool]) -> QuestionBody {
    QuestionBody {
        passage_id: None,
        content: "Soal sintetis".to_owned(),
        explanation: None,
        weight: QuestionWeight::DEFAULT,
        options: options
            .iter()
            .enumerate()
            .map(|(i, &is_correct)| QuestionOption {
                id: QuestionPartId::from_uuid(Uuid::now_v7()),
                content: format!("Opsi {i}"),
                is_correct,
            })
            .collect(),
        statements: Vec::new(),
        pairs: Vec::new(),
    }
}

fn new_question(f: &Fixture, kind: QuestionType, options: &[bool]) -> NewQuestion {
    NewQuestion {
        id: QuestionId::from_uuid(Uuid::now_v7()),
        package_id: f.package,
        kind,
        body: body(options),
        created_by: f.guru,
    }
}

fn new_passage(f: &Fixture) -> NewPassage {
    NewPassage {
        id: PassageId::from_uuid(Uuid::now_v7()),
        package_id: f.package,
        title: "Wacana".to_owned(),
        content: "Teks bacaan".to_owned(),
        created_by: f.guru,
    }
}

async fn start(participants: &PgParticipants, f: &Fixture) -> StartOutcome {
    let id = participants
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");
    participants
        .start(A, id, f.student_user)
        .await
        .expect("start")
}

#[tokio::test]
async fn paket_terkunci_setelah_peserta_mulai_termasuk_ujian_dihapus() {
    let db = postgres().await;
    let pool = db.pool().await;
    let questions = PgQuestions::new(pool.clone());
    let passages = PgPassages::new(pool.clone());
    let packages = PgQuestionPackages::new(pool.clone());
    let participants = PgParticipants::new(pool);
    let f = fixture(&db, 1).await;

    let question = new_question(&f, QuestionType::MultipleChoice, &[true, false]);
    let saved = questions
        .create(A, &question, &audit(AuditAction::QuestionCreate))
        .await
        .expect("buat soal");
    assert!(matches!(saved, QuestionSaved::Saved(_)));
    let passage = new_passage(&f);
    let saved = passages
        .create(A, &passage, &audit(AuditAction::PassageCreate))
        .await
        .expect("buat wacana");
    assert!(matches!(saved, PassageSaved::Saved(_)));
    let found = packages
        .find(A, f.package)
        .await
        .expect("paket")
        .expect("ada");
    assert!(!found.locked, "belum ada peserta mulai");

    assert!(matches!(
        start(&participants, &f).await,
        StartOutcome::Started { .. }
    ));

    let other = new_question(&f, QuestionType::TrueFalse, &[true, false]);
    let outcomes = [
        questions
            .create(A, &other, &audit(AuditAction::QuestionCreate))
            .await
            .expect("buat"),
        questions
            .update(
                A,
                f.package,
                question.id,
                &body(&[false, true]),
                &audit(AuditAction::QuestionUpdate),
            )
            .await
            .expect("ubah"),
    ];
    assert_eq!(outcomes, [QuestionSaved::Locked, QuestionSaved::Locked]);
    assert_eq!(
        questions
            .delete(
                A,
                f.package,
                question.id,
                &audit(AuditAction::QuestionDelete)
            )
            .await
            .expect("hapus"),
        QuestionDeleted::Locked
    );
    let outcomes = [
        passages
            .create(A, &new_passage(&f), &audit(AuditAction::PassageCreate))
            .await
            .expect("buat wacana"),
        passages
            .update(
                A,
                passage.id,
                "Judul",
                "Isi",
                &audit(AuditAction::PassageUpdate),
            )
            .await
            .expect("ubah wacana"),
    ];
    assert_eq!(outcomes, [PassageSaved::Locked, PassageSaved::Locked]);
    assert_eq!(
        passages
            .delete(A, passage.id, &audit(AuditAction::PassageDelete))
            .await
            .expect("hapus wacana"),
        PassageDeleted::Locked
    );
    // Soal tetap utuh.
    let kept = questions
        .find(A, f.package, question.id)
        .await
        .expect("cari")
        .expect("ada");
    assert!(kept.body.options[0].is_correct);

    let found = packages
        .find(A, f.package)
        .await
        .expect("paket")
        .expect("ada");
    assert!(found.locked);

    // Menghapus ujian tidak melepas kunci.
    db.exec("UPDATE exams SET deleted_at = now()").await;
    let found = packages
        .find(A, f.package)
        .await
        .expect("paket")
        .expect("ada");
    assert!(found.locked, "kunci permanen");

    // Paket lain di tenant yang sama tidak ikut terkunci.
    let g = fixture(&db, 2).await;
    let saved = questions
        .create(
            A,
            &new_question(&g, QuestionType::Essay, &[]),
            &audit(AuditAction::QuestionCreate),
        )
        .await
        .expect("buat di paket lain");
    assert!(matches!(saved, QuestionSaved::Saved(_)));

    // Fungsi berjalan dengan RLS pemanggil: dari tenant B paket A tidak terlihat terkunci.
    let mut conn = db.app_tx(B).await;
    let locked: bool = sqlx::query_scalar("SELECT question_package_locked($1, $2)")
        .bind(A.as_uuid())
        .bind(f.package.as_uuid())
        .fetch_one(&mut conn)
        .await
        .expect("fungsi");
    assert!(!locked);
}

#[tokio::test]
async fn mulai_dan_mutasi_saling_menunggu_lewat_kunci_paket() {
    let db = postgres().await;
    let pool = db.pool().await;
    let questions = PgQuestions::new(pool.clone());
    let participants = PgParticipants::new(pool);

    // Peserta mulai (FOR SHARE paket, `started_at` terisi) belum commit: mutasi menunggu, lalu
    // melihat `started_at` yang baru di-commit dan ditolak.
    let f = fixture(&db, 1).await;
    let participant = participants
        .ensure(A, f.exam, f.student)
        .await
        .expect("ensure")
        .expect("peserta");
    let mut starting = db.app_tx(A).await;
    sqlx::query("SELECT id FROM question_packages WHERE tenant_id = $1 AND id = $2 FOR SHARE")
        .bind(A.as_uuid())
        .bind(f.package.as_uuid())
        .execute(&mut starting)
        .await
        .expect("kunci paket");
    sqlx::query(
        "UPDATE exam_participants SET status = 'berlangsung', started_at = now()
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(A.as_uuid())
    .bind(participant.as_uuid())
    .execute(&mut starting)
    .await
    .expect("mulai");
    let question = new_question(&f, QuestionType::MultipleChoice, &[true, false]);
    let pending = tokio::spawn({
        let questions = questions.clone();
        async move {
            questions
                .create(A, &question, &audit(AuditAction::QuestionCreate))
                .await
        }
    });
    tokio::time::sleep(BLOCKED).await;
    assert!(!pending.is_finished(), "mutasi menunggu peserta yang mulai");
    sqlx::raw_sql("COMMIT")
        .execute(&mut starting)
        .await
        .expect("commit");
    let outcome = pending.await.expect("task").expect("buat");
    assert_eq!(outcome, QuestionSaved::Locked);

    // Mutasi (FOR UPDATE paket) belum commit: mulai menunggu sampai mutasi selesai.
    let g = fixture(&db, 2).await;
    let mut editing = db.app_tx(A).await;
    sqlx::query("SELECT id FROM question_packages WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
        .bind(A.as_uuid())
        .bind(g.package.as_uuid())
        .execute(&mut editing)
        .await
        .expect("kunci paket");
    let pending = tokio::spawn({
        let participants = participants.clone();
        let (exam, student, user) = (g.exam, g.student, g.student_user);
        async move {
            let id = participants
                .ensure(A, exam, student)
                .await
                .expect("ensure")
                .expect("peserta");
            participants.start(A, id, user).await
        }
    });
    tokio::time::sleep(BLOCKED).await;
    assert!(!pending.is_finished(), "mulai menunggu mutasi");
    sqlx::raw_sql("COMMIT")
        .execute(&mut editing)
        .await
        .expect("commit");
    let outcome = pending.await.expect("task").expect("start");
    assert!(matches!(outcome, StartOutcome::Started { .. }));
}

#[tokio::test]
async fn saringan_tipe_dan_tanpa_kunci_mempertahankan_nomor_dan_ringkasan() {
    let db = postgres().await;
    let questions = PgQuestions::new(db.pool().await);
    let f = fixture(&db, 1).await;
    let specs = [
        (QuestionType::MultipleChoice, vec![true, false]),
        (QuestionType::MultipleChoice, vec![false, true]),
        (QuestionType::TrueFalse, vec![true, false]),
        (QuestionType::Essay, vec![]),
    ];
    let mut ids = Vec::new();
    for (kind, options) in &specs {
        let question = new_question(&f, *kind, options);
        ids.push(question.id);
        questions
            .create(A, &question, &audit(AuditAction::QuestionCreate))
            .await
            .expect("buat");
    }
    // Soal kedua dihapus; soal Benar/Salah menjadi tanpa kunci (data lama).
    assert_eq!(
        questions
            .delete(A, f.package, ids[1], &audit(AuditAction::QuestionDelete))
            .await
            .expect("hapus"),
        QuestionDeleted::Deleted
    );
    sqlx::query("UPDATE question_options SET is_correct = false WHERE question_id = $1")
        .bind(ids[2].as_uuid())
        .execute(&mut db.su().await)
        .await
        .expect("hapus kunci");

    let list = |query: QuestionQuery| {
        let questions = questions.clone();
        async move {
            questions
                .list(A, f.package, &query)
                .await
                .expect("daftar")
                .into_iter()
                .map(|q| (q.id, q.number, q.missing_key()))
                .collect::<Vec<_>>()
        }
    };
    let all = QuestionQuery {
        fetch: 50,
        ..QuestionQuery::default()
    };
    assert_eq!(
        list(QuestionQuery {
            missing_key: Some(true),
            ..all
        })
        .await,
        [(ids[2], 2, true)]
    );
    assert_eq!(
        list(QuestionQuery {
            kind: Some(QuestionType::Essay),
            ..all
        })
        .await,
        [(ids[3], 3, false)]
    );
    let keyed = list(QuestionQuery {
        missing_key: Some(false),
        fetch: 1,
        ..all
    })
    .await;
    assert_eq!(keyed, [(ids[0], 1, false)]);
    let first = questions
        .find(A, f.package, ids[0])
        .await
        .expect("cari")
        .expect("ada");
    assert_eq!(
        list(QuestionQuery {
            after: Some(first.sort_order),
            missing_key: Some(false),
            fetch: 50,
            ..all
        })
        .await,
        [(ids[3], 3, false)],
        "cursor berlaku dalam saringan yang sama"
    );

    let summary = questions.summary(A, f.package).await.expect("ringkasan");
    assert_eq!((summary.total, summary.missing_key), (3, 1));
    let by_type: Vec<(QuestionType, u32)> = summary.by_type;
    assert_eq!(
        by_type,
        [
            (QuestionType::MultipleChoice, 1),
            (QuestionType::ComplexMultipleChoice, 0),
            (QuestionType::TrueFalse, 1),
            (QuestionType::MultipleTrueFalse, 0),
            (QuestionType::Matching, 0),
            (QuestionType::Essay, 1),
        ]
    );
    // Tenant lain tidak melihat soal paket ini.
    let other = questions.summary(B, f.package).await.expect("ringkasan B");
    assert_eq!(other.total, 0);
}
