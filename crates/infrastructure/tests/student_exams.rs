//! Daftar dan mulai ujian siswa (PRD STU-01, 04, EXM-03..08; Q-131 opsi a) dengan PostgreSQL asli:
//! siapa peserta (kelas, agama, sesi terjadwal, akun aktif, ujian belum dihapus), isi dan urutan
//! daftar, isolasi tenant, serta urutan soal dan opsi peserta yang dibuat sekali pada mulai pertama
//! dan tidak dibuat ulang oleh Keluarkan atau Buka Kembali. Paper peserta (Q-132 opsi a) mengikuti
//! urutan tersimpan: soal, opsi, pernyataan, sisi kiri dan kanan menjodohkan, dan wacana tanpa
//! duplikat. Jawaban berversi (Q-145 opsi a): versi lama, simpan bersamaan, status, batas waktu, isi
//! kiriman sync, dan isolasi tenant. Submit (Q-146 opsi a): nilai, idempotensi, balapan dengan simpan
//! jawaban, kegagalan memuat data penilaian, dan batas waktu. Teguran pengawas (Q-165 opsi a):
//! pelaku, urutan, konfirmasi pertama, status, dan isolasi tenant. Tambah waktu (Q-166 opsi a): sesi
//! yang mendapatnya, kunci idempoten, status, dan isolasi tenant. Buka blokir dan Buka Kembali
//! (Q-167 opsi a): sisa waktu, tambahan, strike, penanda pelanggaran, klik ganda, dan isolasi tenant.
//! Paksa Kumpul dan Keluarkan (Q-168 opsi a): nilai, balapan dengan submit, sesi yang dicabut,
//! jawaban terakhir, dan isolasi tenant. Tindakan massal (Q-170 opsi a): alasan yang dilewati, satu
//! peserta yang gagal, kunci idempoten, tindakan bersamaan, dan isolasi tenant.
//! Data sintetis.

use std::collections::BTreeSet;

use application::ports::job_runs::IdempotentRequest;
use application::ports::participants::{
    ParticipantStore, Report, StartOutcome, SubmitOutcome, TransitionOutcome, ViolationOutcome,
};
use application::ports::proctoring::{
    BulkDone, BulkOutcome, BulkRequest, ExtendOutcome, Extended, ExtensionTarget, KickOutcome,
    NewExtension, NewWarning, ProctorStore, ReopenOutcome, Reopening, SentWarning, WarnOutcome,
};
use application::ports::student_exams::{AnswerDraft, AnswerResult, SaveOutcome, StudentExamStore};
use domain::answer::AnswerValue;
use domain::anticheat::ViolationKind;
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::{SessionId, UserId};
use domain::participant::{
    BulkAction, BulkSkip, ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus,
};
use domain::question_bank::QuestionId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::warning::WarningId;
use infrastructure::postgres::{PgParticipants, PgProctoring, PgStudentExams, connect_pool};
use serde_json::{Value, json};
use shared::error::AppError;
use sqlx::{Connection, PgConnection, PgPool};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001));

/// ID sintetis yang mudah dibaca di pesan galat.
const fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x0193b000_0000_7000_8000_000000000000 + n)
}

const GURU: Uuid = id(1);
/// Pengguna siswa ke-n (1–6).
const fn user(n: u128) -> Uuid {
    id(10 + n)
}
/// Siswa ke-n (1–6).
const fn student(n: u128) -> Uuid {
    id(20 + n)
}
const KELAS_1: Uuid = id(31);
const KELAS_2: Uuid = id(32);
const SESI_1: Uuid = id(41);
const SESI_2: Uuid = id(42);
/// Agama Islam; acak soal dan opsi; token tampil; 5 soal (1 dihapus).
const UJIAN_1: Uuid = id(51);
/// Semua agama; token disembunyikan; dua kelas; tanpa soal; jendela lebih awal.
const UJIAN_2: Uuid = id(52);
/// Sudah dihapus.
const UJIAN_3: Uuid = id(53);
const PG: Uuid = id(61);
const BS: Uuid = id(62);
const JODOH: Uuid = id(63);
const URAIAN: Uuid = id(64);
const PG_DIHAPUS: Uuid = id(65);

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

/// Tiga ujian, enam siswa, dan soal ujian 1 di tenant A.
///
/// | Siswa | Kelas | Agama   | Sesi | Akun     | Ujian yang diikuti |
/// |-------|-------|---------|------|----------|--------------------|
/// | 1     | 1     | Islam   | 1    | aktif    | 2, 1               |
/// | 2     | 2     | Islam   | 1    | aktif    | 2                  |
/// | 3     | 1     | Kristen | 1    | aktif    | 2                  |
/// | 4     | 1     | Islam   | 2    | aktif    | —  (sesi 2 tidak dijadwalkan) |
/// | 5     | 1     | Islam   | —    | aktif    | —                  |
/// | 6     | 1     | Islam   | 1    | nonaktif | —                  |
async fn seed(db: &Db) {
    let a = A.as_uuid();
    let mut sql = format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ('{a}', '{GURU}', 'guru-1', NULL, 'guru');
         INSERT INTO subjects (tenant_id, id, code, name) VALUES ('{a}', '{s}', 'MTK', 'Matematika');
         INSERT INTO exam_types (tenant_id, id, code, name) VALUES ('{a}', '{t}', 'PAS', 'PAS');
         INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                        exam_type_id, owner_id)
         VALUES ('{a}', '{p}', 'MTK-X-PAS-001', 'Paket', '{s}', 10, '{t}', '{GURU}');
         INSERT INTO classes (tenant_id, id, class_code, grade_level)
         VALUES ('{a}', '{KELAS_1}', 'X-1', 10), ('{a}', '{KELAS_2}', 'X-2', 10);
         INSERT INTO exam_session_slots (tenant_id, id, name)
         VALUES ('{a}', '{SESI_1}', 'Sesi 1'), ('{a}', '{SESI_2}', 'Sesi 2');
         INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                            duration_minutes, kkm, token, created_by, religion_filter,
                            shuffle_questions, shuffle_options, hide_token, deleted_at)
         VALUES ('{a}', '{UJIAN_1}', 'PAS Matematika', '{s}', '{t}', '{p}', 90, 75, '123456',
                 '{GURU}', 'Islam', true, true, false, NULL),
                ('{a}', '{UJIAN_2}', 'Asesmen Semua', '{s}', '{t}', '{p}', 60, 70, '654321',
                 '{GURU}', NULL, false, false, true, NULL),
                ('{a}', '{UJIAN_3}', 'Terhapus', '{s}', '{t}', '{p}', 60, 70, '111111',
                 '{GURU}', NULL, false, false, false, now());
         INSERT INTO exam_classes (tenant_id, exam_id, class_id)
         VALUES ('{a}', '{UJIAN_1}', '{KELAS_1}'), ('{a}', '{UJIAN_2}', '{KELAS_1}'),
                ('{a}', '{UJIAN_2}', '{KELAS_2}'), ('{a}', '{UJIAN_3}', '{KELAS_1}');
         INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
         VALUES ('{a}', '{UJIAN_1}', '{SESI_1}', '2026-12-22 08:00Z', '2026-12-22 10:00Z'),
                ('{a}', '{UJIAN_2}', '{SESI_1}', '2026-12-22 07:00Z', '2026-12-22 08:00Z'),
                ('{a}', '{UJIAN_3}', '{SESI_1}', '2026-12-22 06:00Z', '2026-12-22 07:00Z');
         INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by,
                                deleted_at)
         VALUES ('{a}', '{PG}', '{p}', 'multiple_choice', 'PG', 1, '{GURU}', NULL),
                ('{a}', '{BS}', '{p}', 'true_false', 'BS', 2, '{GURU}', NULL),
                ('{a}', '{JODOH}', '{p}', 'matching', 'Jodoh', 3, '{GURU}', NULL),
                ('{a}', '{URAIAN}', '{p}', 'essay', 'Uraian', 4, '{GURU}', NULL),
                ('{a}', '{PG_DIHAPUS}', '{p}', 'multiple_choice', 'Dihapus', 5, '{GURU}', now());
         INSERT INTO question_options (tenant_id, id, question_id, sort_order, content, is_correct)
         VALUES ('{a}', '{o11}', '{PG}', 1, 'A', true), ('{a}', '{o12}', '{PG}', 2, 'B', false),
                ('{a}', '{o13}', '{PG}', 3, 'C', false), ('{a}', '{o21}', '{BS}', 1, 'Benar', true),
                ('{a}', '{o22}', '{BS}', 2, 'Salah', false);
         INSERT INTO question_pairs (tenant_id, id, question_id, sort_order, left_content,
                                     right_content)
         VALUES ('{a}', '{p31}', '{JODOH}', 1, 'a', '1'), ('{a}', '{p32}', '{JODOH}', 2, 'b', '2'),
                ('{a}', '{p33}', '{JODOH}', 3, 'c', '3');
         INSERT INTO exam_questions (tenant_id, exam_id, question_id, sort_order)
         VALUES ('{a}', '{UJIAN_1}', '{PG}', 1), ('{a}', '{UJIAN_1}', '{BS}', 2),
                ('{a}', '{UJIAN_1}', '{JODOH}', 3), ('{a}', '{UJIAN_1}', '{URAIAN}', 4),
                ('{a}', '{UJIAN_1}', '{PG_DIHAPUS}', 5);",
        s = id(2),
        t = id(3),
        p = id(4),
        o11 = id(611),
        o12 = id(612),
        o13 = id(613),
        o21 = id(621),
        o22 = id(622),
        p31 = id(631),
        p32 = id(632),
        p33 = id(633),
    );
    let students: [(u128, Uuid, &str, Option<Uuid>, &str); 6] = [
        (1, KELAS_1, "Islam", Some(SESI_1), "active"),
        (2, KELAS_2, "Islam", Some(SESI_1), "active"),
        (3, KELAS_1, "Kristen", Some(SESI_1), "active"),
        (4, KELAS_1, "Islam", Some(SESI_2), "active"),
        (5, KELAS_1, "Islam", None, "active"),
        (6, KELAS_1, "Islam", Some(SESI_1), "inactive"),
    ];
    for (n, class, religion, slot, status) in students {
        let slot = slot.map_or("NULL".to_owned(), |slot| format!("'{slot}'"));
        sql.push_str(&format!(
            "INSERT INTO users (tenant_id, id, username, password_hash, role, status)
             VALUES ('{a}', '{u}', 'siswa-{n}', NULL, 'siswa', '{status}');
             INSERT INTO students (tenant_id, id, user_id, name, religion, class_id,
                                   session_slot_id, card_password_enc)
             VALUES ('{a}', '{st}', '{u}', 'Siswa Sintetis {n}', '{religion}', '{class}', {slot},
                     decode(repeat('00', 32), 'hex'));",
            u = user(n),
            st = student(n),
        ));
    }
    db.exec(&sql).await;
}

fn uid(n: u128) -> UserId {
    UserId::from_uuid(user(n))
}

async fn titles(store: &PgStudentExams, tenant: TenantId, n: u128) -> Vec<String> {
    store
        .list(tenant, uid(n))
        .await
        .expect("daftar")
        .into_iter()
        .map(|exam| exam.title)
        .collect()
}

#[tokio::test]
async fn peserta_menurut_kelas_agama_sesi_akun_aktif_dan_ujian_belum_dihapus() {
    let db = postgres().await;
    seed(&db).await;
    let store = PgStudentExams::new(db.pool().await);

    let exams = store.list(A, uid(1)).await.expect("daftar");
    assert_eq!(
        exams.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
        vec!["Asesmen Semua", "PAS Matematika"],
        "urut awal jendela"
    );
    let pas = &exams[1];
    assert_eq!(pas.id, ExamId::from_uuid(UJIAN_1));
    assert_eq!(pas.student, StudentId::from_uuid(student(1)));
    assert_eq!(pas.student_name, "Siswa Sintetis 1");
    assert_eq!(pas.student_photo, None);
    assert_eq!(
        (pas.subject_name.as_str(), pas.exam_type_name.as_str()),
        ("Matematika", "PAS")
    );
    assert_eq!(pas.duration_minutes, 90);
    assert_eq!(pas.question_count, 4, "soal terhapus tidak dihitung");
    assert_eq!(pas.religion_filter.as_deref(), Some("Islam"));
    assert_eq!(pas.session_slot_name, "Sesi 1");
    assert_eq!(pas.starts_at.hour(), 8);
    assert_eq!(pas.ends_at.hour(), 10);
    assert_eq!(pas.status, ParticipantStatus::Terjadwal);
    assert!(!pas.hide_token);
    assert_eq!(pas.token.as_str(), "123456");
    assert_eq!(pas.created_by, UserId::from_uuid(GURU));
    assert!(exams[0].hide_token);
    assert_eq!(exams[0].question_count, 0);

    assert_eq!(
        titles(&store, A, 2).await,
        vec!["Asesmen Semua"],
        "kelas lain"
    );
    assert_eq!(
        titles(&store, A, 3).await,
        vec!["Asesmen Semua"],
        "agama lain"
    );
    for n in [4, 5, 6] {
        assert!(titles(&store, A, n).await.is_empty(), "siswa {n}");
    }
    assert!(titles(&store, B, 1).await.is_empty(), "tenant lain");

    let found = |n, exam| {
        let store = store.clone();
        async move {
            store
                .find(A, uid(n), ExamId::from_uuid(exam))
                .await
                .expect("cari")
                .map(|e| e.id.as_uuid())
        }
    };
    assert_eq!(found(1, UJIAN_1).await, Some(UJIAN_1));
    assert_eq!(found(2, UJIAN_1).await, None);
    assert_eq!(found(1, UJIAN_3).await, None, "ujian terhapus");

    // Status mengikuti baris peserta setelah ada.
    let participants = PgParticipants::new(db.pool().await);
    let participant = participants
        .ensure(
            A,
            ExamId::from_uuid(UJIAN_1),
            StudentId::from_uuid(student(1)),
        )
        .await
        .expect("ensure")
        .expect("peserta");
    participants
        .start(A, participant, uid(1))
        .await
        .expect("mulai");
    let exams = store.list(A, uid(1)).await.expect("daftar");
    assert_eq!(exams[1].status, ParticipantStatus::Berlangsung);
    assert_eq!(exams[0].status, ParticipantStatus::Terjadwal);
}

#[tokio::test]
async fn paper_mengikuti_urutan_tersimpan_peserta() {
    let db = postgres().await;
    seed(&db).await;
    let a = A.as_uuid();
    let (p, mtf, wacana) = (id(4), id(66), id(71));
    // Soal Benar/Salah Majemuk dan satu wacana yang dirujuk dua soal.
    db.exec(&format!(
        "INSERT INTO passages (tenant_id, id, package_id, title, content, created_by)
         VALUES ('{a}', '{wacana}', '{p}', 'Teks', 'Isi wacana', '{GURU}');
         UPDATE questions SET passage_id = '{wacana}' WHERE id IN ('{PG}', '{URAIAN}');
         INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by)
         VALUES ('{a}', '{mtf}', '{p}', 'multiple_true_false', 'BSM', 6, '{GURU}');
         INSERT INTO question_statements (tenant_id, id, question_id, sort_order, content, is_true)
         VALUES ('{a}', '{s2}', '{mtf}', 2, 'Kedua', false),
                ('{a}', '{s1}', '{mtf}', 1, 'Pertama', true);
         INSERT INTO exam_questions (tenant_id, exam_id, question_id, sort_order)
         VALUES ('{a}', '{UJIAN_1}', '{mtf}', 6);",
        s1 = id(661),
        s2 = id(662),
    ))
    .await;
    let participants = PgParticipants::new(db.pool().await);
    let participant = participants
        .ensure(
            A,
            ExamId::from_uuid(UJIAN_1),
            StudentId::from_uuid(student(1)),
        )
        .await
        .expect("ensure")
        .expect("peserta");
    participants
        .start(A, participant, uid(1))
        .await
        .expect("mulai");
    let rows = orders(&db, participant).await;
    let store = PgStudentExams::new(db.pool().await);
    let paper = store.paper(A, participant).await.expect("paper");

    assert_eq!(
        paper
            .questions
            .iter()
            .map(|q| q.id.as_uuid())
            .collect::<Vec<_>>(),
        rows.iter().map(|o| o.0).collect::<Vec<_>>(),
        "urut posisi tersimpan"
    );
    assert_eq!(
        paper
            .questions
            .iter()
            .map(|q| q.position)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5]
    );
    for (question, row) in paper.questions.iter().zip(&rows) {
        let option_ids: Vec<Uuid> = question.options.iter().map(|o| o.id.as_uuid()).collect();
        assert_eq!(option_ids, row.2, "opsi urut option_ids");
        match question.id.as_uuid() {
            PG => {
                assert_eq!(question.passage_id.map(|p| p.as_uuid()), Some(wacana));
                let content =
                    |option: Uuid| ["A", "B", "C"][(option.as_u128() - id(611).as_u128()) as usize];
                for option in &question.options {
                    assert_eq!(option.content, content(option.id.as_uuid()));
                }
            }
            JODOH => {
                assert_eq!(
                    question
                        .left
                        .iter()
                        .map(|l| (l.id.as_uuid(), l.content.as_str()))
                        .collect::<Vec<_>>(),
                    vec![(id(631), "a"), (id(632), "b"), (id(633), "c")],
                    "kiri urut sort_order"
                );
                let expected: Vec<String> = row
                    .3
                    .iter()
                    .map(|pair| (pair.as_u128() - id(630).as_u128()).to_string())
                    .collect();
                assert_eq!(question.right, expected, "kanan urut pair_ids peserta");
                assert!(question.options.is_empty() && question.statements.is_empty());
            }
            q if q == mtf => {
                assert_eq!(
                    question
                        .statements
                        .iter()
                        .map(|s| s.content.as_str())
                        .collect::<Vec<_>>(),
                    vec!["Pertama", "Kedua"]
                );
            }
            _ => {
                assert!(question.left.is_empty() && question.right.is_empty());
            }
        }
    }
    assert_eq!(paper.passages.len(), 1, "wacana tanpa duplikat");
    assert_eq!(
        (
            paper.passages[0].id.as_uuid(),
            paper.passages[0].title.as_str()
        ),
        (wacana, "Teks")
    );

    // Data peserta di `find` untuk state, dan isolasi tenant.
    let exam = store
        .find(A, uid(1), ExamId::from_uuid(UJIAN_1))
        .await
        .expect("cari")
        .expect("peserta");
    assert_eq!(exam.participant, Some(participant));
    assert!(exam.started_at.is_some());
    assert!(!exam.late_cut);
    assert_eq!(
        store.paper(B, participant).await.expect("paper B"),
        Default::default()
    );
}

/// (soal, posisi, opsi, pasangan) urut posisi.
type OrderRow = (Uuid, i32, Vec<Uuid>, Vec<Uuid>);

async fn orders(db: &Db, participant: ParticipantId) -> Vec<OrderRow> {
    sqlx::query_as(
        "SELECT question_id, position, option_ids, pair_ids
           FROM participant_question_orders
          WHERE tenant_id = $1 AND participant_id = $2 ORDER BY position",
    )
    .bind(A.as_uuid())
    .bind(participant.as_uuid())
    .fetch_all(&mut db.su().await)
    .await
    .expect("urutan")
}

fn sorted(ids: &[Uuid]) -> Vec<Uuid> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids
}

async fn history_len(db: &Db, participant: ParticipantId) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM participant_status_history
          WHERE tenant_id = $1 AND participant_id = $2",
    )
    .bind(A.as_uuid())
    .bind(participant.as_uuid())
    .fetch_one(&mut db.su().await)
    .await
    .expect("jejak")
}

#[tokio::test]
async fn urutan_dibuat_sekali_pada_mulai_pertama_dan_tidak_dibuat_ulang() {
    let db = postgres().await;
    seed(&db).await;
    let participants = PgParticipants::new(db.pool().await);
    let exam = ExamId::from_uuid(UJIAN_1);
    let participant = participants
        .ensure(A, exam, StudentId::from_uuid(student(1)))
        .await
        .expect("ensure")
        .expect("peserta");

    let StartOutcome::Started { started_at } = participants
        .start(A, participant, uid(1))
        .await
        .expect("mulai")
    else {
        panic!("mulai pertama berpindah");
    };
    let first = orders(&db, participant).await;
    assert_eq!(
        first.iter().map(|o| o.1).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(
        first.iter().map(|o| o.0).collect::<BTreeSet<_>>(),
        BTreeSet::from([PG, BS, JODOH, URAIAN]),
        "soal terhapus tidak masuk"
    );
    for (question, _, options, pairs) in &first {
        match *question {
            PG => {
                assert_eq!(sorted(options), vec![id(611), id(612), id(613)]);
                assert!(pairs.is_empty());
            }
            BS => {
                assert_eq!(options, &vec![id(621), id(622)], "Benar-Salah tetap urut");
                assert!(pairs.is_empty());
            }
            JODOH => {
                assert!(options.is_empty());
                assert_eq!(sorted(pairs), vec![id(631), id(632), id(633)]);
            }
            _ => assert!(options.is_empty() && pairs.is_empty()),
        }
    }
    let history: Vec<(String, String, String, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT from_status, to_status, event, actor_type, actor_id
           FROM participant_status_history WHERE tenant_id = $1 AND participant_id = $2",
    )
    .bind(A.as_uuid())
    .bind(participant.as_uuid())
    .fetch_all(&mut db.su().await)
    .await
    .expect("jejak");
    assert_eq!(
        history,
        vec![(
            "terjadwal".to_owned(),
            "berlangsung".to_owned(),
            "start".to_owned(),
            "user".to_owned(),
            Some(user(1))
        )]
    );

    // Memuat ulang: dilanjutkan tanpa perpindahan.
    assert_eq!(
        participants
            .start(A, participant, uid(1))
            .await
            .expect("lanjut"),
        StartOutcome::Resumed { started_at }
    );
    assert_eq!(history_len(&db, participant).await, 1);

    // Keluarkan lalu mulai lagi: berpindah, `started_at` tetap, urutan tidak dibuat ulang.
    let guru = ParticipantActor::User(UserId::from_uuid(GURU));
    participants
        .transition(A, participant, ParticipantEvent::Kick, guru)
        .await
        .expect("keluarkan");
    assert_eq!(
        participants
            .start(A, participant, uid(1))
            .await
            .expect("mulai lagi"),
        StartOutcome::Started { started_at }
    );
    // Selesai lalu Buka Kembali: urutan tetap.
    participants
        .transition(A, participant, ParticipantEvent::ForceSubmit, guru)
        .await
        .expect("paksa kumpul");
    assert_eq!(
        participants
            .start(A, participant, uid(1))
            .await
            .expect("selesai"),
        StartOutcome::Invalid {
            from: ParticipantStatus::Selesai
        }
    );
    participants
        .transition(A, participant, ParticipantEvent::Reopen, guru)
        .await
        .expect("buka kembali");
    assert_eq!(
        participants
            .start(A, participant, uid(1))
            .await
            .expect("lanjut"),
        StartOutcome::Resumed { started_at }
    );
    assert_eq!(
        orders(&db, participant).await,
        first,
        "urutan sama di mana pun"
    );
    assert_eq!(history_len(&db, participant).await, 5);

    assert_eq!(
        participants
            .start(A, ParticipantId::from_uuid(id(999)), uid(1))
            .await
            .expect("tidak ada"),
        StartOutcome::NotFound
    );
    assert_eq!(
        participants
            .start(B, participant, uid(1))
            .await
            .expect("tenant lain"),
        StartOutcome::NotFound
    );
}

#[tokio::test]
async fn tanpa_acak_urutan_mengikuti_ujian_dan_app_tidak_dapat_mengubah_urutan() {
    let db = postgres().await;
    seed(&db).await;
    db.exec(&format!(
        "UPDATE exams SET shuffle_questions = false, shuffle_options = false WHERE id = '{UJIAN_1}'"
    ))
    .await;
    let participants = PgParticipants::new(db.pool().await);
    let participant = participants
        .ensure(
            A,
            ExamId::from_uuid(UJIAN_1),
            StudentId::from_uuid(student(3)),
        )
        .await
        .expect("ensure")
        .expect("peserta");
    participants
        .start(A, participant, uid(3))
        .await
        .expect("mulai");
    let rows = orders(&db, participant).await;
    assert_eq!(
        rows.iter().map(|o| o.0).collect::<Vec<_>>(),
        vec![PG, BS, JODOH, URAIAN]
    );
    assert_eq!(rows[0].2, vec![id(611), id(612), id(613)]);
    assert_eq!(sorted(&rows[2].3), vec![id(631), id(632), id(633)]);

    // Urutan tidak pernah diubah atau dihapus oleh app.
    let mut conn = PgConnection::connect(&db.url("ezcbt_app"))
        .await
        .expect("koneksi app");
    for sql in [
        "UPDATE participant_question_orders SET position = position
          WHERE tenant_id = $1 AND participant_id = $2",
        "DELETE FROM participant_question_orders WHERE tenant_id = $1 AND participant_id = $2",
    ] {
        let mut tx = conn.begin().await.expect("transaksi");
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(A.as_uuid().to_string())
            .execute(&mut *tx)
            .await
            .expect("tenant");
        let err = sqlx::query(sql)
            .bind(A.as_uuid())
            .bind(participant.as_uuid())
            .execute(&mut *tx)
            .await
            .expect_err("ditolak")
            .to_string();
        assert!(err.contains("permission denied"), "{err}");
    }
}

/// Siswa ke-1 yang sedang mengerjakan ujian 1.
struct Running {
    db: Db,
    store: PgStudentExams,
    participants: PgParticipants,
    participant: ParticipantId,
    started_at: OffsetDateTime,
}

impl Running {
    async fn new() -> Self {
        let db = postgres().await;
        seed(&db).await;
        let participants = PgParticipants::new(db.pool().await);
        let participant = participants
            .ensure(
                A,
                ExamId::from_uuid(UJIAN_1),
                StudentId::from_uuid(student(1)),
            )
            .await
            .expect("ensure")
            .expect("peserta");
        let StartOutcome::Started { started_at } = participants
            .start(A, participant, uid(1))
            .await
            .expect("mulai")
        else {
            panic!("mulai pertama berpindah");
        };
        Self {
            store: PgStudentExams::new(db.pool().await),
            db,
            participants,
            participant,
            started_at,
        }
    }

    /// Jendela terbuka 1 jam ke dua arah; durasi 30 menit sejak mulai.
    fn time(&self) -> ExamTime {
        ExamTime {
            starts_at: self.started_at - Duration::hours(1),
            ends_at: self.started_at + Duration::hours(1),
            duration_minutes: 30,
            late_cut: false,
            extension_minutes: 0,
        }
    }

    async fn save_at(&self, now: OffsetDateTime, answers: Vec<AnswerDraft>) -> SaveOutcome {
        self.store
            .save_answers(A, self.participant, self.time(), now, answers)
            .await
            .expect("simpan")
    }

    async fn save(&self, answers: Vec<AnswerDraft>) -> Vec<AnswerResult> {
        match self.save_at(self.started_at, answers).await {
            SaveOutcome::Done(results) => results,
            other => panic!("tersimpan: {other:?}"),
        }
    }

    /// (soal, versi, isi, ragu-ragu) seperti dibaca siswa.
    async fn stored(&self) -> Vec<(Uuid, i64, Value, bool)> {
        let mut rows: Vec<_> = self
            .store
            .answers(A, self.participant)
            .await
            .expect("jawaban")
            .into_iter()
            .map(|a| (a.question.as_uuid(), a.version, a.value.0, a.doubtful))
            .collect();
        rows.sort_by_key(|row| row.0);
        rows
    }
}

fn draft(question: Uuid, version: i64, value: Value) -> AnswerDraft {
    AnswerDraft {
        question: QuestionId::from_uuid(question),
        version,
        value: AnswerValue(value),
        doubtful: false,
    }
}

/// ID bagian soal ke-n seperti di JSON jawaban.
fn id_text(n: u128) -> Value {
    json!(id(n).to_string())
}

const fn saved(applied: bool, version: i64) -> AnswerResult {
    AnswerResult::Saved { applied, version }
}

#[tokio::test]
async fn jawaban_berversi_hanya_digantikan_versi_yang_lebih_baru() {
    let run = Running::new().await;
    assert!(run.stored().await.is_empty());

    assert_eq!(
        run.save(vec![draft(URAIAN, 3, json!("tiga"))]).await,
        [saved(true, 3)]
    );
    // Versi sama atau lebih lama: diabaikan, versi tersimpan dikembalikan.
    for version in [3, 2] {
        assert_eq!(
            run.save(vec![draft(URAIAN, version, json!("lama"))]).await,
            [saved(false, 3)]
        );
    }
    assert_eq!(
        run.stored().await,
        [(URAIAN, 3, json!("tiga"), false)],
        "isi tidak berubah"
    );
    // Dikosongkan: baris tetap ada, versi naik, dan tanda ragu-ragu ikut versi itu.
    let mut cleared = draft(URAIAN, 4, Value::Null);
    cleared.doubtful = true;
    assert_eq!(run.save(vec![cleared]).await, [saved(true, 4)]);
    assert_eq!(run.stored().await, [(URAIAN, 4, Value::Null, true)]);

    // Paper membawa versi per soal; 0 bila belum pernah dijawab.
    let paper = run.store.paper(A, run.participant).await.expect("paper");
    for question in paper.questions {
        let expected = if question.id.as_uuid() == URAIAN {
            4
        } else {
            0
        };
        assert_eq!(question.version, expected);
    }

    // Partisi mengikuti `started_at` peserta, bukan waktu simpan.
    let created_at: OffsetDateTime =
        sqlx::query_scalar("SELECT created_at FROM answers WHERE participant_id = $1")
            .bind(run.participant.as_uuid())
            .fetch_one(&mut run.db.su().await)
            .await
            .expect("created_at");
    assert_eq!(created_at, run.started_at);
}

#[tokio::test]
async fn sync_melewati_item_tidak_sah_dan_memakai_versi_tertinggi_soal_kembar() {
    let run = Running::new().await;
    let results = run
        .save(vec![
            draft(PG, 1, id_text(612)),
            // Opsi milik soal lain.
            draft(BS, 1, id_text(612)),
            draft(JODOH, 1, json!({ (id(631).to_string()): 2 })),
            draft(URAIAN, 2, json!("dua")),
            draft(URAIAN, 5, json!("lima")),
            draft(URAIAN, 4, json!("empat")),
            // Dihapus sebelum peserta mulai, dan soal yang tidak ada.
            draft(PG_DIHAPUS, 1, Value::Null),
            draft(id(999), 1, Value::Null),
        ])
        .await;
    assert_eq!(
        results,
        [
            saved(true, 1),
            AnswerResult::InvalidValue,
            saved(true, 1),
            saved(false, 5),
            saved(true, 5),
            saved(false, 5),
            AnswerResult::UnknownQuestion,
            AnswerResult::UnknownQuestion,
        ]
    );
    assert_eq!(
        run.stored().await,
        [
            (PG, 1, id_text(612), false),
            (JODOH, 1, json!({ (id(631).to_string()): 2 }), false),
            (URAIAN, 5, json!("lima"), false),
        ]
    );

    // Kiriman yang diulang karena jaringan putus tidak mengubah apa pun.
    assert_eq!(
        run.save(vec![
            draft(PG, 1, id_text(611)),
            draft(URAIAN, 6, json!("enam")),
        ])
        .await,
        [saved(false, 1), saved(true, 6)]
    );

    // Soal yang dihapus sesudah peserta mulai tidak dapat dijawab lagi.
    run.db
        .exec(&format!(
            "UPDATE questions SET deleted_at = now() WHERE id = '{PG}'"
        ))
        .await;
    assert_eq!(
        run.save(vec![draft(PG, 2, id_text(611))]).await,
        [AnswerResult::UnknownQuestion]
    );
}

#[tokio::test]
async fn simpan_bersamaan_menyisakan_versi_tertinggi() {
    let run = std::sync::Arc::new(Running::new().await);
    let mut tasks = tokio::task::JoinSet::new();
    for version in 1..=20i64 {
        let run = run.clone();
        // Urutan soal berselang-seling: penulisan urut soal mencegah deadlock.
        let mut answers = vec![
            draft(URAIAN, version, json!(version.to_string())),
            draft(PG, version, id_text(611)),
            draft(BS, version, id_text(621)),
        ];
        if version % 2 == 0 {
            answers.reverse();
        }
        tasks.spawn(async move { run.save(answers).await });
    }
    while let Some(results) = tasks.join_next().await {
        for result in results.expect("tanpa panik") {
            assert!(matches!(result, AnswerResult::Saved { .. }), "{result:?}");
        }
    }
    assert_eq!(
        run.stored().await,
        [
            (PG, 20, id_text(611), false),
            (BS, 20, id_text(621), false),
            (URAIAN, 20, json!("20"), false),
        ]
    );
}

#[tokio::test]
async fn simpan_menunggu_perpindahan_status_lalu_ditolak() {
    let run = std::sync::Arc::new(Running::new().await);
    run.save(vec![draft(URAIAN, 1, json!("awal"))]).await;

    // Submit yang belum di-commit memegang baris peserta.
    let mut su = run.db.su().await;
    let mut tx = su.begin().await.expect("tx");
    sqlx::query(
        "UPDATE exam_participants SET status = 'selesai', finished_at = now() WHERE id = $1",
    )
    .bind(run.participant.as_uuid())
    .execute(&mut *tx)
    .await
    .expect("selesai");
    let saving = tokio::spawn({
        let run = run.clone();
        async move {
            run.save_at(run.started_at, vec![draft(URAIAN, 2, json!("telat"))])
                .await
        }
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!saving.is_finished(), "menunggu kunci peserta");
    tx.commit().await.expect("commit");
    assert_eq!(
        saving.await.expect("tugas"),
        SaveOutcome::Invalid {
            from: ParticipantStatus::Selesai
        }
    );
    assert_eq!(run.stored().await, [(URAIAN, 1, json!("awal"), false)]);
}

#[tokio::test]
async fn simpan_menurut_batas_waktu_toleransi_status_dan_tenant() {
    let run = Running::new().await;
    let answer = |version| vec![draft(URAIAN, version, json!("isi"))];
    // Tenggat 30 menit sesudah mulai, ditambah toleransi bawaan 5 menit.
    let limit = run.started_at + Duration::minutes(35);
    let ok = |version| SaveOutcome::Done(vec![saved(true, version)]);
    assert_eq!(run.save_at(limit, answer(1)).await, ok(1));
    assert_eq!(
        run.save_at(limit + Duration::seconds(1), answer(2)).await,
        SaveOutcome::TimeOver
    );
    run.db
        .exec(&format!(
            "INSERT INTO tenant_settings (tenant_id, answer_grace_minutes) VALUES ('{}', 10)
             ON CONFLICT (tenant_id) DO UPDATE SET answer_grace_minutes = 10",
            A.as_uuid()
        ))
        .await;
    assert_eq!(
        run.save_at(limit + Duration::minutes(5), answer(2)).await,
        ok(2),
        "toleransi tenant"
    );

    // Tenant lain tidak melihat peserta maupun jawabannya.
    assert_eq!(
        run.store
            .save_answers(B, run.participant, run.time(), run.started_at, answer(3))
            .await
            .expect("tenant B"),
        SaveOutcome::NotFound
    );
    assert!(
        run.store
            .answers(B, run.participant)
            .await
            .expect("tenant B")
            .is_empty()
    );

    // Diblokir: ditolak, jawaban tersimpan tetap terbaca.
    run.participants
        .transition(
            A,
            run.participant,
            ParticipantEvent::Block,
            ParticipantActor::User(UserId::from_uuid(GURU)),
        )
        .await
        .expect("blokir");
    assert_eq!(
        run.save_at(run.started_at, answer(3)).await,
        SaveOutcome::Invalid {
            from: ParticipantStatus::Diblokir
        }
    );
    assert_eq!(run.stored().await, [(URAIAN, 2, json!("isi"), false)]);
}

/// Kunci idempoten ke-n untuk submit ujian ber-hash `exam`.
const fn submit_key(n: u128, exam: u8) -> IdempotentRequest {
    IdempotentRequest {
        key: id(9000 + n),
        user: UserId::from_uuid(user(1)),
        route: "POST /student/exams/{id}/submit",
        request_hash: [exam; 32],
    }
}

impl Running {
    async fn submit_at(&self, now: OffsetDateTime, request: &IdempotentRequest) -> SubmitOutcome {
        self.participants
            .submit(A, self.participant, self.time(), now, request)
            .await
            .expect("submit")
    }

    async fn submit(&self, n: u128) -> SubmitOutcome {
        self.submit_at(self.started_at, &submit_key(n, 1)).await
    }

    async fn event(&self, event: ParticipantEvent) {
        let outcome = self
            .participants
            .transition(
                A,
                self.participant,
                event,
                ParticipantActor::User(UserId::from_uuid(GURU)),
            )
            .await
            .expect("perpindahan");
        assert!(
            matches!(outcome, TransitionOutcome::Changed { .. }),
            "{outcome:?}"
        );
    }

    /// (status, sudah selesai, nilai) seperti tersimpan.
    async fn result(&self) -> (String, bool, Option<f64>) {
        sqlx::query_as(
            "SELECT status, finished_at IS NOT NULL, final_score
               FROM exam_participants WHERE id = $1",
        )
        .bind(self.participant.as_uuid())
        .fetch_one(&mut self.db.su().await)
        .await
        .expect("peserta")
    }

    async fn submit_history(&self) -> i64 {
        history_len(&self.db, self.participant).await
    }

    /// Jawaban menjodohkan yang semuanya benar menurut urutan sisi kanan peserta.
    async fn all_pairs(&self) -> Value {
        let rows = orders(&self.db, self.participant).await;
        let right = &rows.iter().find(|row| row.0 == JODOH).expect("jodoh").3;
        Value::Object(
            right
                .iter()
                .enumerate()
                .map(|(index, pair)| (pair.to_string(), json!(index)))
                .collect(),
        )
    }
}

#[tokio::test]
async fn submit_menilai_sekali_dan_kunci_yang_sama_mengembalikan_hasil_pertama() {
    let run = Running::new().await;
    // PG benar, BS salah, menjodohkan benar semua, uraian belum dikoreksi: 2 dari 4 soal berbobot 1.
    run.save(vec![
        draft(PG, 1, id_text(611)),
        draft(BS, 1, id_text(622)),
        draft(JODOH, 1, run.all_pairs().await),
        draft(URAIAN, 1, json!("jawaban")),
    ])
    .await;
    let before = run.submit_history().await;
    let SubmitOutcome::Submitted(first) = run.submit(1).await else {
        panic!("submit pertama");
    };
    assert_eq!(first.final_score, 50.0);
    assert_eq!(run.result().await, ("selesai".into(), true, Some(50.0)));
    assert_eq!(run.submit_history().await, before + 1);

    // Kirim ulang: hasil yang sama persis, tanpa jejak baru. Kunci lain: sudah selesai.
    assert_eq!(run.submit(1).await, SubmitOutcome::Replayed(first));
    assert_eq!(
        run.submit(2).await,
        SubmitOutcome::Invalid {
            from: ParticipantStatus::Selesai
        }
    );
    // Kunci yang sama untuk ujian lain.
    assert_eq!(
        run.submit_at(run.started_at, &submit_key(1, 2)).await,
        SubmitOutcome::KeyConflict
    );
    assert_eq!(run.submit_history().await, before + 1);

    // Buka Kembali mengosongkan nilai; kiriman ulang yang terlambat tidak menutup ujian lagi.
    run.event(ParticipantEvent::Reopen).await;
    assert_eq!(run.result().await, ("berlangsung".into(), false, None));
    assert_eq!(run.submit(1).await, SubmitOutcome::Replayed(first));
    assert_eq!(run.result().await, ("berlangsung".into(), false, None));

    run.save(vec![draft(BS, 2, id_text(621))]).await;
    let SubmitOutcome::Submitted(second) = run.submit(3).await else {
        panic!("submit sesudah dibuka kembali");
    };
    assert_eq!(second.final_score, 75.0);

    // Selesai lewat jalur lain (Paksa Selesai) juga dinilai.
    run.event(ParticipantEvent::Reopen).await;
    run.save(vec![draft(PG, 2, id_text(612))]).await;
    run.event(ParticipantEvent::ForceSubmit).await;
    assert_eq!(run.result().await, ("selesai".into(), true, Some(50.0)));
}

#[tokio::test]
async fn nilai_selalu_sesuai_jawaban_tersimpan_walau_submit_dan_simpan_bersamaan() {
    let run = std::sync::Arc::new(Running::new().await);
    let mut version = 0i64;
    for round in 0..15u128 {
        let mut saves = tokio::task::JoinSet::new();
        for _ in 0..8 {
            version += 1;
            // Versi ganjil benar, versi genap salah.
            let option = if version % 2 == 1 { 611 } else { 612 };
            let answer = vec![draft(PG, version, id_text(option))];
            let run = run.clone();
            saves.spawn(async move { run.save_at(run.started_at, answer).await });
        }
        let SubmitOutcome::Submitted(submission) = run.submit(round).await else {
            panic!("submit putaran {round}");
        };
        while let Some(outcome) = saves.join_next().await {
            let outcome = outcome.expect("tanpa panik");
            assert!(
                matches!(
                    outcome,
                    SaveOutcome::Done(_)
                        | SaveOutcome::Invalid {
                            from: ParticipantStatus::Selesai
                        }
                ),
                "{outcome:?}"
            );
        }
        let right = run
            .stored()
            .await
            .iter()
            .any(|(question, _, value, _)| *question == PG && *value == id_text(611));
        let expected = if right { 25.0 } else { 0.0 };
        assert_eq!(submission.final_score, expected, "putaran {round}");
        assert_eq!(
            run.result().await,
            ("selesai".into(), true, Some(expected)),
            "putaran {round}"
        );
        run.event(ParticipantEvent::Reopen).await;
    }
}

#[tokio::test]
async fn gagal_memuat_data_penilaian_membatalkan_submit_dan_bisa_diulang() {
    let run = Running::new().await;
    run.save(vec![draft(PG, 1, id_text(611))]).await;
    let before = run.submit_history().await;
    run.db
        .exec("REVOKE SELECT ON question_options FROM ezcbt_app")
        .await;
    let request = submit_key(1, 1);
    let failed = run
        .participants
        .submit(A, run.participant, run.time(), run.started_at, &request)
        .await;
    assert!(failed.is_err(), "bukan nilai 0: {failed:?}");
    assert_eq!(run.result().await, ("berlangsung".into(), false, None));
    assert_eq!(run.submit_history().await, before);

    run.db
        .exec("GRANT SELECT ON question_options TO ezcbt_app")
        .await;
    assert!(
        matches!(run.submit(1).await, SubmitOutcome::Submitted(s) if s.final_score == 25.0),
        "kunci yang sama dapat dipakai lagi"
    );
}

#[tokio::test]
async fn submit_menurut_batas_waktu_tenant_dan_kiriman_kembar() {
    let run = std::sync::Arc::new(Running::new().await);
    let outcome = run
        .participants
        .submit(
            B,
            run.participant,
            run.time(),
            run.started_at,
            &submit_key(1, 1),
        )
        .await
        .expect("tenant B");
    assert_eq!(outcome, SubmitOutcome::NotFound);

    // Sampai 15 menit sesudah jendela ujian berakhir.
    let limit = run.time().ends_at + Duration::minutes(15);
    assert_eq!(
        run.submit_at(limit + Duration::seconds(1), &submit_key(1, 1))
            .await,
        SubmitOutcome::TimeOver
    );
    assert_eq!(run.result().await, ("berlangsung".into(), false, None));
    assert!(matches!(
        run.submit_at(limit, &submit_key(1, 1)).await,
        SubmitOutcome::Submitted(_)
    ));

    // Dua kiriman bersamaan: tepat satu yang mengumpulkan.
    for (round, same_key) in [(10, true), (20, false)] {
        run.event(ParticipantEvent::Reopen).await;
        let before = run.submit_history().await;
        let other = if same_key { round } else { round + 1 };
        let (a, b) = tokio::join!(run.submit(round), run.submit(other));
        let (first, second) = match a {
            SubmitOutcome::Submitted(first) => (first, b),
            _ => match b {
                SubmitOutcome::Submitted(first) => (first, a),
                other => panic!("tidak ada yang mengumpulkan: {a:?}, {other:?}"),
            },
        };
        let expected = if same_key {
            SubmitOutcome::Replayed(first)
        } else {
            SubmitOutcome::Invalid {
                from: ParticipantStatus::Selesai,
            }
        };
        assert_eq!(second, expected);
        assert_eq!(run.submit_history().await, before + 1);
    }
}

fn warning(participant: ParticipantId, message: &str) -> NewWarning {
    NewWarning {
        exam: ExamId::from_uuid(UJIAN_1),
        participant,
        message: message.to_owned(),
        by: UserId::from_uuid(GURU),
    }
}

impl Running {
    async fn proctor(&self) -> PgProctoring {
        PgProctoring::new(self.db.pool().await)
    }

    async fn pending(&self) -> Vec<(WarningId, String)> {
        self.store
            .pending_warnings(A, self.participant)
            .await
            .expect("teguran")
            .into_iter()
            .map(|warning| (warning.id, warning.message))
            .collect()
    }

    async fn ack(&self, tenant: TenantId, warning: WarningId) -> Option<OffsetDateTime> {
        self.store
            .acknowledge_warning(tenant, self.participant, warning)
            .await
            .expect("konfirmasi")
    }
}

async fn warned(proctor: &PgProctoring, warning: &NewWarning) -> SentWarning {
    match proctor.warn(A, warning).await.expect("teguran") {
        WarnOutcome::Sent(sent) => sent,
        other => panic!("terkirim: {other:?}"),
    }
}

#[tokio::test]
async fn teguran_mencatat_pelaku_dan_konfirmasi_pertama() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let first = warned(&proctor, &warning(run.participant, "Fokus.")).await;
    let second = warned(&proctor, &warning(run.participant, "Simpan ponsel.")).await;
    assert!(first.sent_at <= second.sent_at);
    let (by, message): (Uuid, String) =
        sqlx::query_as("SELECT created_by, message FROM exam_warnings WHERE id = $1")
            .bind(first.id.as_uuid())
            .fetch_one(&mut run.db.su().await)
            .await
            .expect("tercatat");
    assert_eq!((by, message.as_str()), (GURU, "Fokus."));
    assert_eq!(
        run.pending().await,
        [
            (first.id, "Fokus.".to_owned()),
            (second.id, "Simpan ponsel.".to_owned())
        ]
    );

    // Kiriman bersamaan dan ulang mendapat waktu konfirmasi yang sama.
    let acknowledged = run.ack(A, first.id).await.expect("teguran sendiri");
    assert!(acknowledged >= first.sent_at);
    let (left, right) = tokio::join!(run.ack(A, second.id), run.ack(A, second.id));
    assert!(left.is_some());
    assert_eq!(left, right);
    assert_eq!(run.ack(A, first.id).await, Some(acknowledged));
    assert_eq!(run.pending().await, []);

    // Hanya konfirmasinya yang dapat diubah aplikasi.
    let pool = run.db.pool().await;
    for sql in [
        "UPDATE exam_warnings SET message = 'x'",
        "DELETE FROM exam_warnings",
    ] {
        let err = sqlx::query(sql).execute(&pool).await.expect_err("ditolak");
        assert!(err.to_string().contains("permission denied"), "{err}");
    }
}

#[tokio::test]
async fn teguran_menurut_status_ujian_pemilik_dan_tenant() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let blocked = |from| WarnOutcome::Invalid { from };
    let sent = warned(&proctor, &warning(run.participant, "Fokus.")).await;

    // Siswa ke-3 belum mulai dan bukan pemilik teguran itu.
    let other = run
        .participants
        .ensure(
            A,
            ExamId::from_uuid(UJIAN_1),
            StudentId::from_uuid(student(3)),
        )
        .await
        .expect("ensure")
        .expect("peserta");
    assert_eq!(
        run.store
            .acknowledge_warning(A, other, sent.id)
            .await
            .expect("bukan pemilik"),
        None
    );
    assert_eq!(run.ack(B, sent.id).await, None);
    assert_eq!(run.pending().await.len(), 1, "tidak ikut terkonfirmasi");
    assert_eq!(
        proctor.warn(A, &warning(other, "Fokus.")).await.expect("-"),
        blocked(ParticipantStatus::Terjadwal)
    );

    // Peserta dicari di ujian dan tenantnya sendiri.
    let exam = ExamId::from_uuid(UJIAN_1);
    let found = proctor
        .participants(A, exam, &[run.participant])
        .await
        .expect("cari")
        .remove(&run.participant)
        .expect("peserta");
    assert_eq!(
        (found.user, found.session_slot, found.room, found.class),
        (uid(1), Some(SESI_1), None, KELAS_1)
    );
    for (tenant, exam) in [(B, exam), (A, ExamId::from_uuid(UJIAN_2))] {
        assert_eq!(
            proctor
                .participants(tenant, exam, &[run.participant])
                .await
                .expect("cari")
                .len(),
            0
        );
        let elsewhere = NewWarning {
            exam,
            ..warning(run.participant, "Fokus.")
        };
        assert_eq!(
            proctor.warn(tenant, &elsewhere).await.expect("-"),
            WarnOutcome::NotFound
        );
    }

    run.event(ParticipantEvent::Block).await;
    warned(&proctor, &warning(run.participant, "Saat diblokir.")).await;
    run.event(ParticipantEvent::Unblock).await;
    run.submit(1).await;
    assert_eq!(
        proctor
            .warn(A, &warning(run.participant, "Terlambat."))
            .await
            .expect("-"),
        blocked(ParticipantStatus::Selesai)
    );
    // Konfirmasi dari antrean offline tetap tercatat setelah ujian dikumpulkan.
    assert!(run.ack(A, sent.id).await.is_some());
}

#[tokio::test]
async fn teguran_menunggu_submit_lalu_ditolak() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let mut su = run.db.su().await;
    let mut tx = su.begin().await.expect("tx");
    sqlx::query(
        "UPDATE exam_participants SET status = 'selesai', finished_at = now() WHERE id = $1",
    )
    .bind(run.participant.as_uuid())
    .execute(&mut *tx)
    .await
    .expect("selesai");
    let participant = run.participant;
    let warning =
        tokio::spawn(async move { proctor.warn(A, &warning(participant, "Fokus.")).await });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!warning.is_finished(), "menunggu kunci peserta");
    tx.commit().await.expect("commit");
    assert_eq!(
        warning.await.expect("tugas").expect("-"),
        WarnOutcome::Invalid {
            from: ParticipantStatus::Selesai
        }
    );
    assert_eq!(run.pending().await, []);
}

const fn extend_key(n: u128, minutes: u8) -> IdempotentRequest {
    IdempotentRequest {
        key: id(9500 + n),
        user: UserId::from_uuid(GURU),
        route: "POST /admin/exams/{id}/extend-time",
        request_hash: [minutes; 32],
    }
}

fn extension(target: ExtensionTarget, minutes: i32) -> NewExtension {
    NewExtension {
        exam: ExamId::from_uuid(UJIAN_1),
        target,
        minutes,
        reason: None,
    }
}

impl Running {
    /// Akhir jendela sesi 1, dalam menit dari sekarang; sesi 2 baru dibuka 2 jam lagi.
    async fn windows(&self, ends_in: i32) {
        self.db
            .exec(&format!(
                "DELETE FROM exam_session_windows WHERE exam_id = '{UJIAN_1}';
                 INSERT INTO exam_session_windows
                     (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
                 VALUES ('{a}', '{UJIAN_1}', '{SESI_1}', now() - interval '3 hours',
                         now() + interval '{ends_in} minutes'),
                        ('{a}', '{UJIAN_1}', '{SESI_2}', now() + interval '2 hours',
                         now() + interval '4 hours')",
                a = A.as_uuid()
            ))
            .await;
    }

    async fn ensure(&self, n: u128) -> ParticipantId {
        self.participants
            .ensure(
                A,
                ExamId::from_uuid(UJIAN_1),
                StudentId::from_uuid(student(n)),
            )
            .await
            .expect("ensure")
            .expect("peserta")
    }

    /// Tambahan waktu ujian 1 yang berlaku bagi siswa ke-n.
    async fn extension_of(&self, n: u128) -> u32 {
        self.store
            .find(A, uid(n), ExamId::from_uuid(UJIAN_1))
            .await
            .expect("ujian")
            .expect("peserta")
            .extension_minutes
    }
}

#[tokio::test]
async fn tambah_waktu_semua_hanya_untuk_sesi_yang_sedang_berjalan() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let later = run.ensure(4).await;
    let extend = |n, minutes: u8| {
        let proctor = proctor.clone();
        async move {
            let all = extension(ExtensionTarget::RunningSessions, i32::from(minutes));
            proctor
                .extend(A, &all, &extend_key(n, minutes))
                .await
                .expect("tambah waktu")
        }
    };
    let done = Extended {
        processed: vec![run.participant],
        finished: Vec::new(),
    };

    run.windows(60).await;
    assert_eq!(extend(1, 15).await, ExtendOutcome::Extended(done.clone()));
    assert_eq!(
        (run.extension_of(1).await, run.extension_of(4).await),
        (15, 0)
    );
    assert_eq!(extend(1, 15).await, ExtendOutcome::Replayed(done.clone()));
    assert_eq!(extend(1, 20).await, ExtendOutcome::KeyConflict);
    assert_eq!(run.extension_of(1).await, 15);

    // Submit diterima sampai 15 menit sesudah jendela yang sudah diperpanjang 15 menit.
    run.windows(-31).await;
    assert_eq!(extend(2, 5).await, ExtendOutcome::NotOpen);
    run.windows(-29).await;
    assert_eq!(extend(2, 5).await, ExtendOutcome::Extended(done));
    assert_eq!(run.extension_of(1).await, 20);

    // Tambahan pribadi dan yang sudah selesai.
    let one = extension(ExtensionTarget::Participant(later), 30);
    assert_eq!(
        proctor
            .extend(A, &one, &extend_key(3, 30))
            .await
            .expect("-"),
        ExtendOutcome::Extended(Extended {
            processed: vec![later],
            finished: Vec::new(),
        }),
        "yang belum mulai boleh ditambah"
    );
    assert_eq!(
        (run.extension_of(1).await, run.extension_of(4).await),
        (20, 30)
    );
    run.submit(1).await;
    assert_eq!(
        extend(4, 5).await,
        ExtendOutcome::Extended(Extended {
            processed: Vec::new(),
            finished: vec![run.participant],
        })
    );
    let slots: Vec<(Option<Uuid>, Uuid)> = sqlx::query_as(
        "SELECT session_slot_id, created_by FROM exam_time_extensions ORDER BY created_at",
    )
    .fetch_all(&mut run.db.su().await)
    .await
    .expect("tercatat");
    let slot = (Some(SESI_1), GURU);
    assert_eq!(slots, [slot, slot, (None, GURU), slot]);
}

#[tokio::test]
async fn tambah_waktu_peserta_sekali_per_kunci_dan_menurut_status() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    run.windows(60).await;
    let one = extension(ExtensionTarget::Participant(run.participant), 10);
    let done = Extended {
        processed: vec![run.participant],
        finished: Vec::new(),
    };

    // Klik ganda yang benar-benar bersamaan.
    let key = extend_key(1, 10);
    let (left, right) = tokio::join!(proctor.extend(A, &one, &key), proctor.extend(A, &one, &key));
    let outcomes = [left.expect("-"), right.expect("-")];
    assert!(outcomes.contains(&ExtendOutcome::Extended(done.clone())));
    assert!(
        outcomes.contains(&ExtendOutcome::Replayed(done)),
        "{outcomes:?}"
    );
    assert_eq!(run.extension_of(1).await, 10);

    for (tenant, exam) in [
        (B, ExamId::from_uuid(UJIAN_1)),
        (A, ExamId::from_uuid(UJIAN_2)),
    ] {
        let elsewhere = NewExtension {
            exam,
            ..one.clone()
        };
        assert_eq!(
            proctor
                .extend(tenant, &elsewhere, &extend_key(2, 10))
                .await
                .expect("-"),
            ExtendOutcome::NotFound
        );
    }
    let all = extension(ExtensionTarget::RunningSessions, 10);
    assert_eq!(
        proctor
            .extend(B, &all, &extend_key(3, 10))
            .await
            .expect("-"),
        ExtendOutcome::NotOpen
    );

    run.submit(1).await;
    assert_eq!(
        proctor
            .extend(A, &one, &extend_key(4, 10))
            .await
            .expect("-"),
        ExtendOutcome::Invalid {
            from: ParticipantStatus::Selesai
        }
    );
    assert_eq!(run.extension_of(1).await, 10);

    let pool = run.db.pool().await;
    for sql in [
        "UPDATE exam_time_extensions SET minutes = 120",
        "DELETE FROM exam_time_extensions",
    ] {
        let err = sqlx::query(sql).execute(&pool).await.expect_err("ditolak");
        assert!(err.to_string().contains("permission denied"), "{err}");
    }
}

fn reopening(participant: ParticipantId, minutes: i32) -> Reopening {
    Reopening {
        exam: ExamId::from_uuid(UJIAN_1),
        participant,
        minutes,
        by: UserId::from_uuid(GURU),
    }
}

impl Running {
    /// Durasi 90 menit yang dimulai `minutes` menit lalu, tanpa potong keterlambatan.
    async fn started_ago(&self, minutes: i32) {
        self.db
            .exec(&format!(
                "UPDATE exams SET duration_minutes = 90, late_cut = false WHERE id = '{UJIAN_1}';
                 UPDATE exam_participants SET started_at = now() - interval '{minutes} minutes'"
            ))
            .await;
    }

    /// Pelanggaran ke-n; mengembalikan strike dan status sesudahnya.
    async fn violate(&self, n: u128) -> (i64, ParticipantStatus) {
        let report = Report {
            client_event_id: id(9700 + n),
            kind: ViolationKind::TabHidden,
            occurred_at: self.started_at,
        };
        match self
            .participants
            .record_violation(A, self.participant, report)
            .await
            .expect("pelanggaran")
        {
            ViolationOutcome::Done {
                strikes, status, ..
            } => (strikes, status),
            other => panic!("tercatat: {other:?}"),
        }
    }

    async fn strike_limit(&self, limit: i32) {
        self.db
            .exec(&format!(
                "INSERT INTO tenant_settings (tenant_id, strike_limit) VALUES ('{}', {limit})
                 ON CONFLICT (tenant_id) DO UPDATE SET strike_limit = excluded.strike_limit",
                A.as_uuid()
            ))
            .await;
    }

    /// (pembuka blokir, penanda selesai) tiap pelanggaran, terlama lebih dulu.
    async fn marks(&self) -> Vec<(Option<Uuid>, Option<Uuid>)> {
        sqlx::query_as(
            "SELECT unblocked_by, resolved_by FROM exam_violations
              WHERE participant_id = $1 ORDER BY created_at",
        )
        .bind(self.participant.as_uuid())
        .fetch_all(&mut self.db.su().await)
        .await
        .expect("penanda")
    }
}

async fn unblocked(proctor: &PgProctoring, participant: ParticipantId) -> TransitionOutcome {
    proctor
        .unblock(
            A,
            ExamId::from_uuid(UJIAN_1),
            participant,
            UserId::from_uuid(GURU),
        )
        .await
        .expect("buka blokir")
}

#[tokio::test]
async fn buka_kembali_menurut_sisa_waktu_dan_sekali_walau_diklik_dua_kali() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let reopen = async |minutes| {
        proctor
            .reopen(A, &reopening(run.participant, minutes))
            .await
            .expect("buka kembali")
    };
    run.windows(60).await;
    assert_eq!(
        reopen(0).await,
        ReopenOutcome::Invalid {
            from: ParticipantStatus::Berlangsung
        }
    );

    // Durasinya habis 10 menit lalu, sedangkan jendelanya masih terbuka.
    run.submit(1).await;
    run.started_ago(100).await;
    for minutes in [0, 10] {
        assert_eq!(
            reopen(minutes).await,
            ReopenOutcome::NoTimeLeft { needed_minutes: 11 }
        );
    }
    let (status, finished, score) = run.result().await;
    assert_eq!((status.as_str(), finished), ("selesai", true));
    assert!(score.is_some());
    assert_eq!(run.extension_of(1).await, 0, "yang ditolak tidak tercatat");

    let (left, right) = tokio::join!(reopen(11), reopen(11));
    let outcomes = [left, right];
    assert!(outcomes.contains(&ReopenOutcome::Reopened), "{outcomes:?}");
    assert!(
        outcomes.contains(&ReopenOutcome::Invalid {
            from: ParticipantStatus::Berlangsung
        }),
        "{outcomes:?}"
    );
    assert_eq!(run.result().await, ("berlangsung".to_owned(), false, None));
    let extensions: Vec<(Option<Uuid>, i16, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT participant_id, minutes::int2, reason, created_by FROM exam_time_extensions",
    )
    .fetch_all(&mut run.db.su().await)
    .await
    .expect("tambahan");
    assert_eq!(
        extensions,
        [(Some(run.participant.as_uuid()), 11, None, GURU)]
    );

    // Jendela tutup 20 menit lalu + 11 menit tambahan, walaupun durasinya masih panjang.
    run.submit(2).await;
    run.started_ago(30).await;
    run.windows(-20).await;
    assert_eq!(
        reopen(0).await,
        ReopenOutcome::NoTimeLeft { needed_minutes: 10 }
    );
    run.windows(60).await;
    assert_eq!(reopen(0).await, ReopenOutcome::Reopened);
    assert_eq!(run.extension_of(1).await, 11, "tanpa tambahan baru");

    run.submit(3).await;
    for (tenant, exam) in [(B, UJIAN_1), (A, UJIAN_2)] {
        let elsewhere = Reopening {
            exam: ExamId::from_uuid(exam),
            ..reopening(run.participant, 0)
        };
        assert_eq!(
            proctor.reopen(tenant, &elsewhere).await.expect("-"),
            ReopenOutcome::NotFound
        );
    }
    run.db.exec("DELETE FROM exam_session_windows").await;
    assert_eq!(reopen(120).await, ReopenOutcome::NotOpen);
    assert_eq!(run.result().await.0, "selesai");
}

#[tokio::test]
async fn strike_dihitung_ulang_dan_pelanggaran_ditandai_tanpa_dihapus() {
    use ParticipantStatus::{Berlangsung, Diblokir};
    let run = Running::new().await;
    let proctor = run.proctor().await;
    run.windows(60).await;
    run.strike_limit(2).await;
    let exam = ExamId::from_uuid(UJIAN_1);
    let guru = UserId::from_uuid(GURU);
    assert_eq!(
        unblocked(&proctor, run.participant).await,
        TransitionOutcome::Invalid { from: Berlangsung }
    );

    assert_eq!(run.violate(1).await, (1, Berlangsung));
    assert_eq!(run.violate(2).await, (2, Diblokir));
    for (tenant, exam) in [(B, exam), (A, ExamId::from_uuid(UJIAN_2))] {
        assert_eq!(
            proctor
                .unblock(tenant, exam, run.participant, guru)
                .await
                .expect("-"),
            TransitionOutcome::NotFound
        );
    }
    assert_eq!(
        unblocked(&proctor, run.participant).await,
        TransitionOutcome::Changed {
            from: Diblokir,
            to: Berlangsung
        }
    );
    // Hanya penyebab blokirnya yang ditandai.
    assert_eq!(run.marks().await, [(None, None), (Some(GURU), None)]);

    // Diblokir lagi, lalu dikumpulkan paksa: Buka Kembali menandai sisanya dan strike mulai dari 0.
    assert_eq!(run.violate(3).await, (1, Berlangsung));
    assert_eq!(run.violate(4).await, (2, Diblokir));
    run.event(ParticipantEvent::ForceSubmit).await;
    assert_eq!(
        proctor
            .reopen(A, &reopening(run.participant, 0))
            .await
            .expect("buka kembali"),
        ReopenOutcome::Reopened
    );
    let resolved = Some(GURU);
    assert_eq!(
        run.marks().await,
        [
            (None, resolved),
            (Some(GURU), resolved),
            (None, resolved),
            (None, resolved),
        ]
    );
    assert_eq!(run.violate(5).await, (1, Berlangsung));
    assert_eq!(run.marks().await[4], (None, None));
}

/// Pelanggaran yang memblokir tercatat sesudah transaksi buka blokir dimulai, tetapi sebelum ia
/// mendapat kunci peserta.
#[tokio::test]
async fn buka_blokir_yang_menunggu_pelanggaran_tetap_mulai_dari_nol() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let mut su = run.db.su().await;
    let mut tx = su.begin().await.expect("tx");
    sqlx::query("SELECT 1 FROM exam_participants WHERE id = $1 FOR UPDATE")
        .bind(run.participant.as_uuid())
        .execute(&mut *tx)
        .await
        .expect("kunci");
    let participant = run.participant;
    let waiting = tokio::spawn(async move { unblocked(&proctor, participant).await });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "menunggu kunci peserta");
    sqlx::query(
        "INSERT INTO exam_violations (tenant_id, id, created_at, exam_id, participant_id,
                                      client_event_id, type, occurred_at)
         SELECT tenant_id, $2, clock_timestamp(), exam_id, id, $2, 'tab_hidden', now()
           FROM exam_participants WHERE id = $1",
    )
    .bind(participant.as_uuid())
    .bind(id(9799))
    .execute(&mut *tx)
    .await
    .expect("pelanggaran");
    sqlx::query("UPDATE exam_participants SET status = 'diblokir' WHERE id = $1")
        .bind(participant.as_uuid())
        .execute(&mut *tx)
        .await
        .expect("blokir");
    tx.commit().await.expect("commit");
    assert!(matches!(
        waiting.await.expect("tugas"),
        TransitionOutcome::Changed { .. }
    ));
    assert_eq!(run.violate(1).await.0, 1);
}

impl Running {
    async fn force_submit(&self, proctor: &PgProctoring) -> TransitionOutcome {
        proctor
            .force_submit(
                A,
                ExamId::from_uuid(UJIAN_1),
                self.participant,
                UserId::from_uuid(GURU),
            )
            .await
            .expect("paksa kumpul")
    }

    async fn kick(&self, proctor: &PgProctoring) -> KickOutcome {
        proctor
            .kick(
                A,
                ExamId::from_uuid(UJIAN_1),
                self.participant,
                UserId::from_uuid(GURU),
                async |_| Ok(()),
            )
            .await
            .expect("keluarkan")
    }

    /// (pelaku, status sebelumnya, alasan) tiap pengumpulan paksa, terlama lebih dulu.
    async fn force_submits(&self) -> Vec<(String, Option<Uuid>, String, Option<String>)> {
        sqlx::query_as(
            "SELECT actor_type, actor_id, previous_status, reason FROM exam_force_submits
              WHERE participant_id = $1 ORDER BY created_at",
        )
        .bind(self.participant.as_uuid())
        .fetch_all(&mut self.db.su().await)
        .await
        .expect("paksa kumpul")
    }

    async fn session(&self, n: u128) -> SessionId {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO sessions (tenant_id, id, user_id, refresh_token_hash, expires_at)
             VALUES ($1, $2, $3, 'hash-sintetis', now() + interval '7 days')",
        )
        .bind(A.as_uuid())
        .bind(id)
        .bind(user(n))
        .execute(&mut self.db.su().await)
        .await
        .expect("sesi");
        SessionId::from_uuid(id)
    }

    async fn live_sessions(&self) -> Vec<Uuid> {
        sqlx::query_scalar("SELECT id FROM sessions WHERE revoked_at IS NULL ORDER BY id")
            .fetch_all(&mut self.db.su().await)
            .await
            .expect("sesi")
    }
}

#[tokio::test]
async fn paksa_kumpul_dinilai_seperti_submit_dan_mencatat_pelakunya() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    run.save(vec![draft(PG, 1, id_text(611))]).await;
    let SubmitOutcome::Submitted(submission) = run.submit(1).await else {
        panic!("submit biasa");
    };
    run.event(ParticipantEvent::Reopen).await;
    for (tenant, exam) in [(B, UJIAN_1), (A, UJIAN_2)] {
        let outcome = proctor
            .force_submit(
                tenant,
                ExamId::from_uuid(exam),
                run.participant,
                UserId::from_uuid(GURU),
            )
            .await
            .expect("-");
        assert_eq!(outcome, TransitionOutcome::NotFound);
    }
    assert!(matches!(
        run.force_submit(&proctor).await,
        TransitionOutcome::Changed { .. }
    ));
    assert!(submission.final_score > 0.0);
    assert_eq!(
        run.result().await,
        ("selesai".into(), true, Some(submission.final_score))
    );
    assert_eq!(
        run.force_submit(&proctor).await,
        TransitionOutcome::Invalid {
            from: ParticipantStatus::Selesai
        }
    );

    // Yang diblokir juga, begitu pula kumpul otomatis oleh sistem (PRC-10).
    run.event(ParticipantEvent::Reopen).await;
    run.strike_limit(1).await;
    assert_eq!(run.violate(1).await.1, ParticipantStatus::Diblokir);
    run.force_submit(&proctor).await;
    run.event(ParticipantEvent::Reopen).await;
    run.participants
        .transition(
            A,
            run.participant,
            ParticipantEvent::AutoSubmit,
            ParticipantActor::System,
        )
        .await
        .expect("kumpul otomatis");
    let staff = |status: &str| ("staff".to_owned(), Some(GURU), status.to_owned(), None);
    assert_eq!(
        run.force_submits().await,
        [
            staff("berlangsung"),
            staff("diblokir"),
            (
                "system".to_owned(),
                None,
                "berlangsung".to_owned(),
                Some("time_over".to_owned())
            ),
        ]
    );

    let later = run.ensure(4).await;
    let outcome = proctor
        .force_submit(
            A,
            ExamId::from_uuid(UJIAN_1),
            later,
            UserId::from_uuid(GURU),
        )
        .await
        .expect("-");
    assert_eq!(
        outcome,
        TransitionOutcome::Invalid {
            from: ParticipantStatus::Terjadwal
        },
        "yang belum mulai tidak dikumpulkan"
    );
    let pool = run.db.pool().await;
    for sql in [
        "UPDATE exam_force_submits SET reason = NULL",
        "DELETE FROM exam_force_submits",
    ] {
        let err = sqlx::query(sql).execute(&pool).await.expect_err("ditolak");
        assert!(err.to_string().contains("permission denied"), "{err}");
    }
}

/// Submit siswa, Paksa Kumpul, dan Keluarkan yang benar-benar bersamaan: tepat satu yang berlaku,
/// tanpa deadlock antara baris peserta dan akunnya.
#[tokio::test]
async fn paksa_kumpul_dan_keluarkan_bersamaan_dengan_submit_hanya_satu_yang_berlaku() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    for round in 0..10u128 {
        let before = run.submit_history().await;
        let (submitted, forced, kicked) = tokio::join!(
            run.submit(round),
            run.force_submit(&proctor),
            run.kick(&proctor)
        );
        let winners = [
            matches!(submitted, SubmitOutcome::Submitted(_)),
            matches!(forced, TransitionOutcome::Changed { .. }),
            matches!(kicked, KickOutcome::Kicked(_)),
        ];
        assert_eq!(
            winners.iter().filter(|won| **won).count(),
            1,
            "putaran {round}: {submitted:?} {forced:?} {kicked:?}"
        );
        assert_eq!(run.submit_history().await, before + 1, "putaran {round}");
        if winners[2] {
            run.participants
                .start(A, run.participant, uid(1))
                .await
                .expect("mulai lagi");
        } else {
            run.event(ParticipantEvent::Reopen).await;
        }
    }
}

#[tokio::test]
async fn keluarkan_mencabut_semua_sesi_siswa_bersama_statusnya() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let (first, second) = (run.session(1).await, run.session(1).await);
    let other = run.session(4).await;
    let exam = ExamId::from_uuid(UJIAN_1);
    let guru = UserId::from_uuid(GURU);

    for (tenant, exam) in [(B, exam), (A, ExamId::from_uuid(UJIAN_2))] {
        let outcome = proctor
            .kick(tenant, exam, run.participant, guru, async |_| {
                panic!("tidak dilepas")
            })
            .await
            .expect("-");
        assert_eq!(outcome, KickOutcome::NotFound);
    }
    // Perangkat aktif gagal dilepas: status dan sesi tidak berubah.
    proctor
        .kick(A, exam, run.participant, guru, async |_| {
            Err(AppError::internal("dragonfly mati"))
        })
        .await
        .expect_err("gagal");
    assert_eq!(run.result().await.0, "berlangsung");
    assert_eq!(run.live_sessions().await.len(), 3);

    let released = std::sync::Mutex::new(None);
    let outcome = proctor
        .kick(A, exam, run.participant, guru, async |user| {
            *released.lock().unwrap() = Some(user);
            Ok(())
        })
        .await
        .expect("keluarkan");
    let KickOutcome::Kicked(sessions) = outcome else {
        panic!("dikeluarkan: {outcome:?}");
    };
    assert_eq!(
        BTreeSet::from_iter(sessions.iter().map(|id| id.as_uuid())),
        BTreeSet::from([first.as_uuid(), second.as_uuid()])
    );
    assert_eq!(*released.lock().unwrap(), Some(uid(1)));
    assert_eq!(run.live_sessions().await, [other.as_uuid()]);
    assert_eq!(run.result().await, ("terjadwal".into(), false, None));
    assert_eq!(
        run.kick(&proctor).await,
        KickOutcome::Invalid {
            from: ParticipantStatus::Terjadwal
        }
    );
    // Waktunya terus berjalan dari mulai yang pertama.
    assert_eq!(
        run.participants
            .start(A, run.participant, uid(1))
            .await
            .expect("mulai lagi"),
        StartOutcome::Started {
            started_at: run.started_at
        }
    );
}

#[tokio::test]
async fn keluarkan_masih_menerima_jawaban_terakhir_selama_lima_detik() {
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let refused = SaveOutcome::Invalid {
        from: ParticipantStatus::Terjadwal,
    };
    let answer = |version| vec![draft(PG, version, id_text(611))];
    run.save(answer(1)).await;
    run.kick(&proctor).await;
    assert!(matches!(
        run.save_at(run.started_at, answer(2)).await,
        SaveOutcome::Done(_)
    ));
    // Batas waktu ujian tetap berlaku.
    let late = run.started_at + Duration::hours(1);
    assert_eq!(run.save_at(late, answer(3)).await, SaveOutcome::TimeOver);
    run.db
        .exec(
            "UPDATE participant_status_history SET created_at = created_at - interval '5 seconds'
              WHERE event = 'kick'",
        )
        .await;
    assert_eq!(run.save_at(run.started_at, answer(3)).await, refused);

    // Dikeluarkan saat diblokir: jawabannya sudah dikirim saat diblokir.
    run.participants
        .start(A, run.participant, uid(1))
        .await
        .expect("mulai lagi");
    run.strike_limit(1).await;
    assert_eq!(run.violate(1).await.1, ParticipantStatus::Diblokir);
    run.kick(&proctor).await;
    assert_eq!(run.save_at(run.started_at, answer(3)).await, refused);
}

fn bulk_key(key: u128) -> IdempotentRequest {
    IdempotentRequest {
        key: Uuid::from_u128(0xb01c_0000 + key),
        user: UserId::from_uuid(GURU),
        route: "POST /uji/massal",
        request_hash: [0; 32],
    }
}

fn bulk(action: BulkAction, participants: &[ParticipantId]) -> BulkRequest {
    BulkRequest {
        exam: ExamId::from_uuid(UJIAN_1),
        action,
        participants: participants.to_vec(),
        skipped: Vec::new(),
    }
}

impl Running {
    /// Peserta siswa ke-n yang sudah melalui `events` sejak `terjadwal`.
    async fn moved(&self, n: u128, events: &[ParticipantEvent]) -> ParticipantId {
        let participant = self.ensure(n).await;
        for &event in events {
            let actor = ParticipantActor::User(UserId::from_uuid(GURU));
            let outcome = self
                .participants
                .transition(A, participant, event, actor)
                .await
                .expect("perpindahan");
            assert!(
                matches!(outcome, TransitionOutcome::Changed { .. }),
                "{outcome:?}"
            );
        }
        participant
    }

    async fn status_of(&self, participant: ParticipantId) -> String {
        sqlx::query_scalar("SELECT status FROM exam_participants WHERE id = $1")
            .bind(participant.as_uuid())
            .fetch_one(&mut self.db.su().await)
            .await
            .expect("peserta")
    }
}

#[tokio::test]
async fn tindakan_massal_melaporkan_yang_dilewati_dan_satu_gagal_tidak_membatalkan_yang_lain() {
    use ParticipantEvent::{Block, ForceSubmit, Start};
    let run = Running::new().await;
    let proctor = run.proctor().await;
    run.save(vec![draft(PG, 1, id_text(611))]).await;
    let finished = run.moved(2, &[Start, ForceSubmit]).await;
    let broken = run.moved(3, &[Start]).await;
    let blocked = run.moved(4, &[Start, Block]).await;
    let waiting = run.moved(5, &[]).await;
    let unknown = ParticipantId::from_uuid(Uuid::now_v7());
    let denied = ParticipantId::from_uuid(Uuid::now_v7());
    run.db
        .exec(&format!(
            "CREATE FUNCTION gagal() RETURNS trigger LANGUAGE plpgsql AS
                 $$ BEGIN RAISE EXCEPTION 'gangguan uji'; END $$;
             CREATE TRIGGER gagal BEFORE INSERT ON exam_force_submits FOR EACH ROW
                 WHEN (NEW.participant_id = '{}') EXECUTE FUNCTION gagal();",
            broken.as_uuid()
        ))
        .await;
    let before = history_len(&run.db, broken).await;

    let request = BulkRequest {
        skipped: vec![(denied, BulkSkip::Forbidden)],
        ..bulk(
            BulkAction::ForceSubmit,
            &[unknown, waiting, blocked, broken, finished, run.participant],
        )
    };
    let outcome = proctor.bulk(A, &request, &bulk_key(1)).await.expect("-");
    let BulkOutcome::Done(done) = outcome else {
        panic!("diproses: {outcome:?}");
    };
    let mut processed = vec![run.participant, blocked];
    processed.sort();
    let mut skipped = vec![
        (finished, BulkSkip::Finished),
        (broken, BulkSkip::Failed),
        (waiting, BulkSkip::NotRunning),
        (unknown, BulkSkip::NotFound),
        (denied, BulkSkip::Forbidden),
    ];
    skipped.sort_by_key(|(id, _)| *id);
    assert_eq!(done, BulkDone { processed, skipped });
    // Dinilai seperti submit; yang gagal utuh seperti semula, tanpa jejak.
    assert_eq!(run.result().await, ("selesai".into(), true, Some(25.0)));
    assert_eq!(run.status_of(blocked).await, "selesai");
    assert_eq!(run.status_of(broken).await, "berlangsung");
    assert_eq!(history_len(&run.db, broken).await, before);

    // Kiriman ulang: hasil pertama, walaupun gangguannya sudah hilang.
    run.db
        .exec("DROP TRIGGER gagal ON exam_force_submits")
        .await;
    assert_eq!(
        proctor.bulk(A, &request, &bulk_key(1)).await.expect("-"),
        BulkOutcome::Replayed(done)
    );
    assert_eq!(run.status_of(broken).await, "berlangsung");
    let other = IdempotentRequest {
        request_hash: [1; 32],
        ..bulk_key(1)
    };
    assert_eq!(
        proctor.bulk(A, &request, &other).await.expect("-"),
        BulkOutcome::KeyConflict
    );

    // Peserta dicari di ujian dan tenantnya sendiri.
    for (tenant, exam) in [(B, UJIAN_1), (A, UJIAN_2)] {
        let elsewhere = BulkRequest {
            exam: ExamId::from_uuid(exam),
            ..bulk(BulkAction::ForceSubmit, &[broken])
        };
        let request = IdempotentRequest {
            user: UserId::from_uuid(GURU),
            ..bulk_key(2)
        };
        if tenant == B {
            // Tanpa hasil yang tersimpan: pelakunya bukan pengguna tenant itu.
            assert!(proctor.bulk(tenant, &elsewhere, &request).await.is_err());
        } else {
            assert_eq!(
                proctor.bulk(tenant, &elsewhere, &request).await.expect("-"),
                BulkOutcome::Done(BulkDone {
                    processed: Vec::new(),
                    skipped: vec![(broken, BulkSkip::NotFound)],
                })
            );
        }
        assert_eq!(run.status_of(broken).await, "berlangsung");
    }
}

/// Klik ganda dan dua pengawas dengan pilihan yang sama tetapi berlawanan urutan: tiap peserta
/// berpindah tepat sekali, tanpa deadlock.
#[tokio::test]
async fn tindakan_massal_bersamaan_memindahkan_tiap_peserta_sekali() {
    use ParticipantEvent::{Block, Start};
    let run = Running::new().await;
    let proctor = run.proctor().await;
    let mut ids = vec![run.participant];
    run.event(Block).await;
    for n in 2..=5 {
        ids.push(run.moved(n, &[Start, Block]).await);
    }
    ids.sort();
    let mut reversed = ids.clone();
    reversed.reverse();
    let forward = bulk(BulkAction::Unblock, &ids);
    let backward = bulk(BulkAction::Unblock, &reversed);
    for round in 0..5u128 {
        let (first, second) = (bulk_key(10 + round * 2), bulk_key(11 + round * 2));
        let outcomes = tokio::join!(
            proctor.bulk(A, &forward, &first),
            proctor.bulk(A, &forward, &first),
            proctor.bulk(A, &backward, &second),
        );
        let outcomes = [
            outcomes.0.expect("-"),
            outcomes.1.expect("-"),
            outcomes.2.expect("-"),
        ];
        let (mut processed, mut replayed) = (Vec::new(), 0);
        for outcome in &outcomes {
            match outcome {
                BulkOutcome::Done(done) => {
                    processed.extend(done.processed.iter().copied());
                    assert!(
                        done.skipped
                            .iter()
                            .all(|(_, reason)| *reason == BulkSkip::NotBlocked),
                        "putaran {round}: {done:?}"
                    );
                    assert_eq!(done.processed.len() + done.skipped.len(), ids.len());
                }
                BulkOutcome::Replayed(_) => replayed += 1,
                BulkOutcome::KeyConflict => panic!("kunci yang sama, isi yang sama"),
            }
        }
        processed.sort();
        assert_eq!((processed, replayed), (ids.clone(), 1), "putaran {round}");
        for n in 1..=5 {
            run.moved(n, &[Block]).await;
        }
    }
}
