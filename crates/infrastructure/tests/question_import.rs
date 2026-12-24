//! Import soal massal (PRD QB-09, 6.4; Q-136 opsi a) dengan PostgreSQL asli: duplikat dicek
//! terhadap isi paket di dalam transaksi menurut `duplicate_mode`; soal disimpan urut berkas
//! beserta audit dan `exam_questions`; dua import bersamaan berkas yang sama menghasilkan tepat satu
//! salinan; paket terkunci, paket tidak ada, wacana tidak tersedia, dan isolasi tenant.

use std::time::Duration;

use application::ports::audit::AuditEntry;
use application::ports::participants::{ParticipantStore, StartOutcome};
use application::ports::passages::{NewPassage, PassageDeleted, PassageSaved, PassageStore};
use application::ports::questions::{
    ImportItem, ImportSaved, NewQuestion, QuestionBody, QuestionOption, QuestionSaved,
    QuestionStore,
};
use domain::audit::{Actor, AuditAction};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::question_bank::{
    PassageId, QuestionId, QuestionPackageId, QuestionPartId, QuestionType, QuestionWeight,
};
use domain::question_import::{Duplicate, DuplicateMatch, DuplicateMode, DuplicateOf};
use domain::student::StudentId;
use domain::tenant::TenantId;
use infrastructure::postgres::{PgParticipants, PgPassages, PgQuestions, connect_pool};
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

/// Soal PG import berisi `content` (kunci di opsi pertama) beserta auditnya untuk job `job`.
fn item(f: &Fixture, content: &str, job: Uuid) -> ImportItem {
    let mut question = new_question(f, QuestionType::MultipleChoice, &[true, false]);
    question.body.content = content.to_owned();
    let mut audit = AuditEntry::new(Actor::User(f.guru), AuditAction::QuestionCreate, None);
    audit.resource_type = Some("question".to_owned());
    audit.resource_id = Some(question.id.to_string());
    audit.details.insert(
        "import_job_id".to_owned(),
        serde_json::json!(job.to_string()),
    );
    ImportItem { question, audit }
}

async fn import(
    questions: &PgQuestions,
    tenant: TenantId,
    package: QuestionPackageId,
    items: &[ImportItem],
    mode: DuplicateMode,
) -> ImportSaved {
    questions
        .import(tenant, package, items, mode)
        .await
        .expect("import")
}

async fn count(db: &Db, sql: &str, bind: String) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .bind(bind)
        .fetch_one(&mut db.su().await)
        .await
        .expect(sql)
}

#[tokio::test]
async fn import_menurut_mode_urut_berkas_dengan_audit_dan_exam_questions() {
    let db = postgres().await;
    let pool = db.pool().await;
    let questions = PgQuestions::new(pool.clone());
    let passages = PgPassages::new(pool);
    let f = fixture(&db, 1).await;

    let existing = new_question(&f, QuestionType::MultipleChoice, &[true, false]);
    let saved = questions
        .create(A, &existing, &audit(AuditAction::QuestionCreate))
        .await
        .expect("buat soal");
    assert!(matches!(saved, QuestionSaved::Saved(_)));
    let passage = new_passage(&f);
    let saved = passages
        .create(A, &passage, &audit(AuditAction::PassageCreate))
        .await
        .expect("buat wacana");
    assert!(matches!(saved, PassageSaved::Saved(_)));

    let job = Uuid::now_v7();
    // Soal 2 *Sama persis* dengan soal paket nomor 1; soal 3 merujuk wacana paket.
    let batch = || {
        let mut third = item(&f, "Soal impor 3", job);
        third.question.body.passage_id = Some(passage.id);
        vec![
            item(&f, "Soal impor 1", job),
            item(&f, "Soal sintetis", job),
            third,
        ]
    };
    let duplicate = Duplicate {
        number: 2,
        matched: DuplicateMatch::Exact,
        of: DuplicateOf::Existing {
            id: existing.id,
            number: 1,
        },
    };

    // Mode kosong: duplikat menolak seluruh berkas.
    let outcome = import(&questions, A, f.package, &batch(), DuplicateMode::Reject).await;
    assert_eq!(outcome, ImportSaved::Rejected(vec![duplicate]));
    assert_eq!(questions.all(A, f.package).await.expect("isi").len(), 1);

    // `skip`: duplikat dilewati, sisanya disimpan urut berkas setelah soal yang ada.
    let items = batch();
    let outcome = import(&questions, A, f.package, &items, DuplicateMode::Skip).await;
    assert_eq!(
        outcome,
        ImportSaved::Saved {
            created: 2,
            skipped: vec![duplicate],
        }
    );
    let all = questions.all(A, f.package).await.expect("isi");
    let ids: Vec<QuestionId> = all.iter().map(|q| q.id).collect();
    assert_eq!(
        ids,
        [existing.id, items[0].question.id, items[2].question.id]
    );
    let numbers: Vec<u32> = all.iter().map(|q| q.number).collect();
    assert_eq!(numbers, [1, 2, 3]);
    assert_eq!(all[2].body.passage_id, Some(passage.id));
    assert_eq!(all[1].body, items[0].question.body);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM exam_questions WHERE exam_id = $1::uuid",
            f.exam.as_uuid().to_string()
        )
        .await,
        3,
        "soal baru masuk ujian yang memakai paket (Q-128)"
    );
    let audit_sql = "SELECT count(*) FROM audit_logs
                      WHERE action = 'question:create' AND details ->> 'import_job_id' = $1";
    assert_eq!(count(&db, audit_sql, job.to_string()).await, 2);

    // `all`: semua disimpan, termasuk duplikat.
    let outcome = import(&questions, A, f.package, &batch(), DuplicateMode::All).await;
    assert_eq!(
        outcome,
        ImportSaved::Saved {
            created: 3,
            skipped: Vec::new(),
        }
    );
    assert_eq!(questions.all(A, f.package).await.expect("isi").len(), 6);
    assert_eq!(count(&db, audit_sql, job.to_string()).await, 5);
}

#[tokio::test]
async fn dua_import_bersamaan_berkas_sama_tepat_satu_salinan() {
    let db = postgres().await;
    let questions = PgQuestions::new(db.pool().await);
    let f = fixture(&db, 1).await;

    // Baris paket ditahan transaksi lain, sehingga kedua import menunggu bersamaan.
    let mut holder = db.app_tx(A).await;
    sqlx::query("SELECT id FROM question_packages WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
        .bind(A.as_uuid())
        .bind(f.package.as_uuid())
        .execute(&mut holder)
        .await
        .expect("kunci paket");
    let job = Uuid::now_v7();
    let spawn = |mode: DuplicateMode| {
        let questions = questions.clone();
        let items = vec![item(&f, "Soal 1", job), item(&f, "Soal 2", job)];
        let package = f.package;
        tokio::spawn(async move { import(&questions, A, package, &items, mode).await })
    };
    let first = spawn(DuplicateMode::Reject);
    let second = spawn(DuplicateMode::Skip);
    tokio::time::sleep(BLOCKED).await;
    assert!(!first.is_finished(), "import menunggu kunci paket");
    assert!(!second.is_finished(), "import menunggu kunci paket");
    sqlx::raw_sql("COMMIT")
        .execute(&mut holder)
        .await
        .expect("commit");

    let outcomes = [
        first.await.expect("import pertama"),
        second.await.expect("import kedua"),
    ];
    let saved = outcomes
        .iter()
        .filter(|outcome| {
            matches!(
                outcome,
                ImportSaved::Saved {
                    created: 2,
                    skipped
                } if skipped.is_empty()
            )
        })
        .count();
    assert_eq!(saved, 1, "tepat satu import menyimpan: {outcomes:?}");
    for outcome in &outcomes {
        match outcome {
            ImportSaved::Saved { created: 2, .. } => {}
            ImportSaved::Rejected(duplicates)
            | ImportSaved::Saved {
                created: 0,
                skipped: duplicates,
            } => {
                let numbers: Vec<u32> = duplicates.iter().map(|d| d.number).collect();
                assert_eq!(numbers, [1, 2]);
                assert!(duplicates.iter().all(|d| d.matched == DuplicateMatch::Exact
                    && matches!(d.of, DuplicateOf::Existing { .. })));
            }
            other => panic!("hasil tak terduga: {other:?}"),
        }
    }
    assert_eq!(questions.all(A, f.package).await.expect("isi").len(), 2);
}

#[tokio::test]
async fn wacana_tidak_tersedia_paket_tidak_ada_terkunci_dan_isolasi_tenant() {
    let db = postgres().await;
    let pool = db.pool().await;
    let questions = PgQuestions::new(pool.clone());
    let passages = PgPassages::new(pool.clone());
    let participants = PgParticipants::new(pool);
    let f = fixture(&db, 1).await;
    let job = Uuid::now_v7();

    // Wacana dihapus setelah request diterima: seluruh berkas batal.
    let passage = new_passage(&f);
    let saved = passages
        .create(A, &passage, &audit(AuditAction::PassageCreate))
        .await
        .expect("buat wacana");
    assert!(matches!(saved, PassageSaved::Saved(_)));
    let deleted = passages
        .delete(A, passage.id, &audit(AuditAction::PassageDelete))
        .await
        .expect("hapus wacana");
    assert_eq!(deleted, PassageDeleted::Deleted);
    let mut with_passage = item(&f, "Soal wacana", job);
    with_passage.question.body.passage_id = Some(passage.id);
    let outcome = import(
        &questions,
        A,
        f.package,
        &[item(&f, "Soal 1", job), with_passage],
        DuplicateMode::Reject,
    )
    .await;
    assert_eq!(outcome, ImportSaved::PassageUnavailable { number: 2 });
    assert!(questions.all(A, f.package).await.expect("isi").is_empty());

    // Paket tenant lain atau yang tidak ada.
    let outcome = import(
        &questions,
        B,
        f.package,
        &[item(&f, "Soal 1", job)],
        DuplicateMode::Reject,
    )
    .await;
    assert_eq!(outcome, ImportSaved::NotFound);
    let outcome = import(
        &questions,
        A,
        QuestionPackageId::from_uuid(Uuid::now_v7()),
        &[item(&f, "Soal 1", job)],
        DuplicateMode::Reject,
    )
    .await;
    assert_eq!(outcome, ImportSaved::NotFound);

    // Setelah peserta mulai, paket terkunci (QB-12).
    assert!(matches!(
        start(&participants, &f).await,
        StartOutcome::Started { .. }
    ));
    let outcome = import(
        &questions,
        A,
        f.package,
        &[item(&f, "Soal 1", job)],
        DuplicateMode::All,
    )
    .await;
    assert_eq!(outcome, ImportSaved::Locked);
    assert!(questions.all(A, f.package).await.expect("isi").is_empty());
}
