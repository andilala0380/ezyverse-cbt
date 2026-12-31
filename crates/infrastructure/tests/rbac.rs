//! F0-12 dan F0-13: peran sistem, hierarki, `role_closure`, penugasan, dan batasan (SSD,
//! kardinalitas, prasyarat) dengan PostgreSQL 18 asli lewat testcontainers (peran `ezcbt_app`
//! dengan RLS). Tenant dari seed dev; pengguna sintetis.

use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::sync::Arc;

use application::ports::access::{AccessCatalog, AssignmentFilter, AssignmentKey};
use application::ports::audit::AuditEntry;
use application::ports::rbac::{
    AddParentOutcome, AssignOutcome, AssignmentValidity, NewAssignment, RbacStore, RevokeOutcome,
    SeedOutcome, SetMaxOutcome, SetPermissionsOutcome,
};
use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::{PERMISSIONS, SYSTEM_ROLES, effective_permissions};
use domain::authz::constraints::{AssignmentScope, ConstraintCode, SodKind};
use domain::authz::policy::PolicyMode;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::UserId;
use domain::tenant::TenantId;
use infrastructure::cedar::{CedarAccessCatalog, PolicyLibrary};
use infrastructure::postgres::{PgRbacStore, connect_pool};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));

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

    async fn store(&self) -> PgRbacStore {
        PgRbacStore::new(
            connect_pool(&self.url("ezcbt_app"), 4, 0)
                .await
                .expect("pool"),
        )
    }

    async fn catalog(&self) -> CedarAccessCatalog {
        CedarAccessCatalog::new(
            connect_pool(&self.url("ezcbt_app"), 4, 0)
                .await
                .expect("pool"),
            Arc::new(PolicyLibrary::embedded().expect("kebijakan")),
        )
    }

    async fn epoch(&self) -> i64 {
        sqlx::query_scalar("SELECT authz_epoch::bigint FROM tenants WHERE id = $1")
            .bind(A.as_uuid())
            .fetch_one(&mut self.su().await)
            .await
            .expect("epoch")
    }

    /// Izin langsung peran `key`, urut.
    async fn direct(&self, key: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT rp.permission_key FROM role_permissions rp
               JOIN roles r ON r.tenant_id = rp.tenant_id AND r.id = rp.role_id
              WHERE rp.tenant_id = $1 AND r.key = $2 ORDER BY 1",
        )
        .bind(A.as_uuid())
        .bind(key)
        .fetch_all(&mut self.su().await)
        .await
        .expect("izin langsung")
    }

    async fn role(&self, key: &str) -> RoleId {
        let id: Uuid = sqlx::query_scalar("SELECT id FROM roles WHERE tenant_id = $1 AND key = $2")
            .bind(A.as_uuid())
            .bind(key)
            .fetch_one(&mut self.su().await)
            .await
            .expect("peran");
        RoleId::from_uuid(id)
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(A.as_uuid())
            .fetch_one(&mut self.su().await)
            .await
            .expect("hitung")
    }
}

/// PostgreSQL dengan migrasi, katalog izin, dan tenant seed dev. Katalog diisi langsung dari
/// [`PERMISSIONS`] karena sinkronisasinya ada di crate `migrator` (diuji di sana).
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
    let mut su = db.su().await;
    for def in PERMISSIONS {
        let scopes: Vec<&str> = def.scopes.iter().map(|s| s.as_str()).collect();
        sqlx::query("INSERT INTO permissions (key, sensitivity, scopes) VALUES ($1, $2, $3)")
            .bind(def.key)
            .bind(def.sensitivity.as_str())
            .bind(scopes)
            .execute(&mut su)
            .await
            .expect("izin");
    }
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

fn audit(actor: Uuid) -> AuditEntry {
    AuditEntry::new(
        Actor::User(domain::identity::UserId::from_uuid(actor)),
        AuditAction::AccessManage,
        None,
    )
}

#[tokio::test]
async fn seed_idempoten_dan_izin_efektif_lewat_closure_sesuai_katalog() {
    let db = postgres().await;
    let guru = add_user(&db, "guru-1", "guru").await;
    add_user(&db, "admin-1", "admin_sekolah").await;
    add_user(&db, "siswa-1", "siswa").await;
    let store = db.store().await;

    let first = store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
    assert_eq!(
        first,
        SeedOutcome {
            roles_created: 8,
            assignments_created: 3,
            constraints_created: 8,
        }
    );
    let second = store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed ulang");
    assert_eq!(second, SeedOutcome::default());

    // Izin efektif = izin peran ∪ izin semua keturunan di role_closure (BE §9.2).
    let mut su = db.su().await;
    for def in SYSTEM_ROLES {
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT rp.permission_key
               FROM roles r
               JOIN role_closure c ON c.tenant_id = r.tenant_id AND c.ancestor_id = r.id
               JOIN role_permissions rp ON rp.tenant_id = c.tenant_id
                                       AND rp.role_id = c.descendant_id
              WHERE r.tenant_id = $1 AND r.key = $2",
        )
        .bind(A.as_uuid())
        .bind(def.key())
        .fetch_all(&mut su)
        .await
        .expect("izin efektif");
        let keys: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
        assert_eq!(keys, effective_permissions(def.role), "{}", def.key());
    }
    let locked: Vec<String> = sqlx::query_scalar(
        "SELECT key FROM roles WHERE tenant_id = $1 AND is_system AND is_locked ORDER BY key",
    )
    .bind(A.as_uuid())
    .fetch_all(&mut su)
    .await
    .expect("terkunci");
    assert_eq!(locked, ["admin_sekolah", "operator", "support"]);
    // Jalur terpendek Admin Sekolah → Guru: Admin → Operator → Koordinator → Guru.
    let depth = db
        .count(
            "SELECT depth::bigint FROM role_closure c
               JOIN roles a ON a.tenant_id = c.tenant_id AND a.id = c.ancestor_id
               JOIN roles d ON d.tenant_id = c.tenant_id AND d.id = c.descendant_id
              WHERE c.tenant_id = $1 AND a.key = 'admin_sekolah' AND d.key = 'guru'",
        )
        .await;
    assert_eq!(depth, 3);

    // Penugasan awal bercakupan tenant tanpa masa berlaku dan granted_by NULL (Q-056).
    let assignment: (String, String, bool, bool) = sqlx::query_as(
        "SELECT r.key, a.scope_type, a.valid_until IS NULL, a.granted_by IS NULL
           FROM user_role_assignments a JOIN roles r ON r.tenant_id = a.tenant_id AND r.id = a.role_id
          WHERE a.tenant_id = $1 AND a.user_id = $2",
    )
    .bind(A.as_uuid())
    .bind(guru)
    .fetch_one(&mut su)
    .await
    .expect("penugasan guru");
    assert_eq!(
        assignment,
        ("guru".to_owned(), "tenant".to_owned(), true, true)
    );

    // Setiap peran dan penugasan baru tercatat dengan pelaku sistem.
    let audited = db
        .count(
            "SELECT count(*) FROM audit_logs
              WHERE tenant_id = $1 AND action = 'access:manage' AND actor_kind = 'system'
                AND resource_type IN ('role', 'user_role_assignment', 'sod_constraint',
                                      'role_cardinality')",
        )
        .await;
    // 7 peran akun + peran support (Q-101), 3 penugasan, 6 SSD Siswa ↔ staf, 1 kardinalitas Admin
    // Sekolah, 1 SSD konflik kepentingan (Q-129).
    assert_eq!(audited, 8 + 3 + 6 + 1 + 1);
}

#[tokio::test]
async fn seed_ulang_tidak_mengembalikan_izin_yang_dicabut_dan_menugaskan_pengguna_baru() {
    let db = postgres().await;
    let store = db.store().await;
    store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
    let guru = db.role("guru").await;
    sqlx::query("DELETE FROM role_permissions WHERE tenant_id = $1 AND role_id = $2 AND permission_key = 'exports:create'")
        .bind(A.as_uuid())
        .bind(guru.as_uuid())
        .execute(&mut db.su().await)
        .await
        .expect("cabut");
    add_user(&db, "pengawas-1", "pengawas").await;

    let again = store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed ulang");
    assert_eq!(
        again,
        SeedOutcome {
            roles_created: 0,
            assignments_created: 1,
            constraints_created: 0,
        }
    );
    let restored = db
        .count(
            "SELECT count(*) FROM role_permissions rp JOIN roles r
                 ON r.tenant_id = rp.tenant_id AND r.id = rp.role_id
              WHERE rp.tenant_id = $1 AND r.key = 'guru' AND rp.permission_key = 'exports:create'",
        )
        .await;
    assert_eq!(restored, 0);
}

/// SET-05, Q-142: seed menandai `admin_sekolah` tertua sebagai admin utama, sekali saja.
#[tokio::test]
async fn seed_menandai_satu_admin_utama_tertua_dan_tidak_berpindah() {
    let db = postgres().await;
    let newer = add_user(&db, "admin-baru", "admin_sekolah").await;
    let oldest = add_user(&db, "admin-lama", "admin_sekolah").await;
    let teacher = add_user(&db, "guru-tertua", "guru").await;
    let backdate = |user: Uuid, days: i32| {
        let db = &db;
        async move {
            sqlx::query(
                "UPDATE users SET created_at = now() - make_interval(days => $2) WHERE id = $1",
            )
            .bind(user)
            .bind(days)
            .execute(&mut db.su().await)
            .await
            .expect("mundurkan");
        }
    };
    backdate(oldest, 10).await;
    backdate(teacher, 20).await;
    let store = db.store().await;
    for round in 0..2 {
        store
            .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
            .await
            .expect("seed");
        let primary: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM users WHERE tenant_id = $1 AND is_primary")
                .bind(A.as_uuid())
                .fetch_all(&mut db.su().await)
                .await
                .expect("admin utama");
        assert_eq!(primary, [oldest], "putaran {round}");
        // Seed ulang tidak memindahkannya walau kini ada admin yang lebih tua.
        backdate(newer, 30).await;
    }
}

#[tokio::test]
async fn sisi_hierarki_yang_membentuk_siklus_ditolak() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let store = db.store().await;
    store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
    let (pengawas, proktor, guru, admin_role) = (
        db.role("pengawas").await,
        db.role("proktor").await,
        db.role("guru").await,
        db.role("admin_sekolah").await,
    );
    let entry = audit(admin);

    // Langsung: Pengawas mewarisi Proktor padahal Proktor mewarisi Pengawas.
    let direct = store.add_role_parent(A, pengawas, proktor, &entry).await;
    assert_eq!(direct.ok(), Some(AddParentOutcome::Cycle));
    // Diri sendiri.
    let own = store.add_role_parent(A, guru, guru, &entry).await;
    assert_eq!(own.ok(), Some(AddParentOutcome::Cycle));
    // Sisi baru yang sah, lalu siklus tak langsung lewat Admin → … → Pengawas → Guru.
    let added = store.add_role_parent(A, pengawas, guru, &entry).await;
    assert_eq!(added.ok(), Some(AddParentOutcome::Added));
    let indirect = store.add_role_parent(A, guru, admin_role, &entry).await;
    assert_eq!(indirect.ok(), Some(AddParentOutcome::Cycle));
    let repeated = store.add_role_parent(A, pengawas, guru, &entry).await;
    assert_eq!(repeated.ok(), Some(AddParentOutcome::AlreadyExists));
    let unknown = RoleId::from_uuid(Uuid::now_v7());
    let missing = store.add_role_parent(A, unknown, guru, &entry).await;
    assert_eq!(missing.ok(), Some(AddParentOutcome::RoleNotFound));

    // Closure diperbarui: Proktor kini mewarisi izin Guru lewat Pengawas, dengan depth 2.
    let depth = db
        .count(
            "SELECT depth::bigint FROM role_closure c
               JOIN roles a ON a.tenant_id = c.tenant_id AND a.id = c.ancestor_id
               JOIN roles d ON d.tenant_id = c.tenant_id AND d.id = c.descendant_id
              WHERE c.tenant_id = $1 AND a.key = 'proktor' AND d.key = 'guru'",
        )
        .await;
    assert_eq!(depth, 2);
    // Hanya sisi yang ditambahkan yang diaudit, dengan pelakunya.
    let audited: Vec<(String, Option<Uuid>, Option<String>)> = sqlx::query_as(
        "SELECT actor_kind, actor_id, resource_id FROM audit_logs
          WHERE tenant_id = $1 AND actor_kind = 'user'",
    )
    .bind(A.as_uuid())
    .fetch_all(&mut db.su().await)
    .await
    .expect("audit");
    assert_eq!(audited, [("user".to_owned(), Some(admin), None)]);
}

#[tokio::test]
async fn dua_sisi_berlawanan_bersamaan_tidak_membentuk_siklus() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let store = db.store().await;
    store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
    let (pengawas, guru) = (db.role("pengawas").await, db.role("guru").await);
    let entry = audit(admin);
    for _ in 0..5 {
        let (one, two) = tokio::join!(
            store.add_role_parent(A, pengawas, guru, &entry),
            store.add_role_parent(A, guru, pengawas, &entry),
        );
        let mut outcomes = [one.expect("satu"), two.expect("dua")];
        outcomes.sort_by_key(|o| format!("{o:?}"));
        assert!(
            outcomes == [AddParentOutcome::Added, AddParentOutcome::Cycle]
                || outcomes == [AddParentOutcome::AlreadyExists, AddParentOutcome::Cycle],
            "{outcomes:?}"
        );
    }
    let cycles = db
        .count(
            "SELECT count(*) FROM role_closure
              WHERE tenant_id = $1 AND ancestor_id = descendant_id AND depth > 0",
        )
        .await;
    assert_eq!(cycles, 0);
    let edges = db
        .count("SELECT count(*) FROM role_hierarchy WHERE tenant_id = $1")
        .await;
    // 5 sisi peran sistem + 1 sisi baru.
    assert_eq!(edges, 6);
}

#[tokio::test]
async fn kolom_referensi_penugasan_harus_cocok_dengan_cakupan() {
    let db = postgres().await;
    let user = add_user(&db, "pengawas-1", "pengawas").await;
    db.store()
        .await
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
    let role = db.role("pengawas").await;
    let insert = |scope: &'static str, exam: Option<Uuid>, room: Option<Uuid>| {
        let db = &db;
        async move {
            sqlx::query(
                "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type,
                                                    exam_id, room_id)
                 VALUES ($1, gen_random_uuid(), $2, $3, $4, $5, $6)",
            )
            .bind(A.as_uuid())
            .bind(user)
            .bind(role.as_uuid())
            .bind(scope)
            .bind(exam)
            .bind(room)
            .execute(&mut db.su().await)
            .await
        }
    };
    let id = Some(Uuid::now_v7());
    assert!(insert("exam_room", id, id).await.is_ok());
    assert!(insert("exam", id, None).await.is_ok());
    for (scope, exam, room) in [
        ("exam_room", id, None),
        ("exam", None, None),
        ("tenant", id, None),
        ("exam", id, id),
    ] {
        let err = insert(scope, exam, room).await.expect_err(scope);
        let constraint = err
            .as_database_error()
            .and_then(|e| e.constraint().map(str::to_owned));
        assert_eq!(
            constraint.as_deref(),
            Some("user_role_assignments_scope_check"),
            "{scope}"
        );
    }
}

// --- F0-13: batasan -------------------------------------------------------------------------

/// Entri audit seperti yang dibuat use case: pelaku, jenis dan ID sumber daya.
fn audit_on(actor: Uuid, resource_type: &str, resource_id: String) -> AuditEntry {
    let mut entry = audit(actor);
    entry.resource_type = Some(resource_type.to_owned());
    entry.resource_id = Some(resource_id);
    entry
}

/// Tenant A dengan peran dan batasan sistem, ditambah satu admin agar ada pelaku.
async fn seeded() -> (Db, PgRbacStore, Uuid) {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let store = db.store().await;
    store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
    (db, store, admin)
}

fn assignment(user: Uuid, role: RoleId, scope: AssignmentScope) -> NewAssignment {
    let validity = AssignmentValidity::new(OffsetDateTime::now_utc(), None).expect("masa berlaku");
    NewAssignment {
        id: RoleAssignmentId::from_uuid(Uuid::now_v7()),
        user_id: UserId::from_uuid(user),
        role_id: role,
        scope,
        validity,
        granted_by: None,
    }
}

async fn assign(store: &PgRbacStore, admin: Uuid, a: NewAssignment) -> AssignOutcome {
    store
        .assign_role(A, &a, &audit(admin))
        .await
        .expect("assign_role")
}

/// Ujian dengan paket milik `owner`, satu sesi terjadwal, satu kelas peserta, dan satu siswa aktif
/// beragama Islam di ruang `room` (Q-129).
struct ExamFixture {
    exam: Uuid,
    subject: Uuid,
    class: Uuid,
    slot: Uuid,
    other_slot: Uuid,
    room: Uuid,
    other_room: Uuid,
}

async fn exam_fixture(db: &Db, owner: Uuid) -> ExamFixture {
    let ids: [Uuid; 10] = std::array::from_fn(|_| Uuid::now_v7());
    let [
        subject,
        exam_type,
        package,
        exam,
        slot,
        other_slot,
        room,
        other_room,
        class,
        student,
    ] = ids;
    let siswa = add_user(db, "siswa-ruang", "siswa").await;
    let tenant = A.as_uuid();
    let mut su = db.su().await;
    let statements: [(&str, Vec<Uuid>); 9] = [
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
            vec![package, subject, exam_type, owner],
        ),
        (
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by)
             VALUES ($1, $2, 'PSAT', $3, $4, $5, 90, 75, '123456', $6)",
            vec![exam, subject, exam_type, package, owner],
        ),
        (
            "INSERT INTO exam_session_slots (tenant_id, id, name)
             VALUES ($1, $2, 'Sesi 1'), ($1, $3, 'Sesi 2')",
            vec![slot, other_slot],
        ),
        (
            "INSERT INTO rooms (tenant_id, id, name) VALUES ($1, $2, 'Ruang 1'), ($1, $3, 'Ruang 2')",
            vec![room, other_room],
        ),
        (
            "INSERT INTO classes (tenant_id, id, class_code, grade_level) VALUES ($1, $2, 'X-1', 10)",
            vec![class],
        ),
        (
            "INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at)
             VALUES ($1, $2, $3, now(), now() + interval '90 minutes')",
            vec![exam, slot],
        ),
        (
            "INSERT INTO exam_classes (tenant_id, exam_id, class_id) VALUES ($1, $2, $3)",
            vec![exam, class],
        ),
    ];
    for (sql, binds) in statements {
        let mut query = sqlx::query(sql).bind(tenant);
        for id in binds {
            query = query.bind(id);
        }
        query.execute(&mut su).await.expect(sql);
    }
    sqlx::query(
        "INSERT INTO students (tenant_id, id, user_id, name, religion, class_id, room_id,
                               card_password_enc)
         VALUES ($1, $2, $3, 'Siswa Sintetis', 'Islam', $4, $5, $6)",
    )
    .bind(tenant)
    .bind(student)
    .bind(siswa)
    .bind(class)
    .bind(room)
    .bind(vec![0u8; 32])
    .execute(&mut su)
    .await
    .expect("siswa");
    ExamFixture {
        exam,
        subject,
        class,
        slot,
        other_slot,
        room,
        other_room,
    }
}

/// ID penugasan peran `role_key` milik `user` (dari seed).
async fn assignment_of(db: &Db, user: Uuid, role_key: &str) -> RoleAssignmentId {
    let id: Uuid = sqlx::query_scalar(
        "SELECT a.id FROM user_role_assignments a
           JOIN roles r ON r.tenant_id = a.tenant_id AND r.id = a.role_id
          WHERE a.tenant_id = $1 AND a.user_id = $2 AND r.key = $3",
    )
    .bind(A.as_uuid())
    .bind(user)
    .bind(role_key)
    .fetch_one(&mut db.su().await)
    .await
    .expect("penugasan");
    RoleAssignmentId::from_uuid(id)
}

#[tokio::test]
async fn ssd_siswa_dan_staf_ditolak_tetapi_dua_peran_staf_boleh() {
    let (db, store, admin) = seeded().await;
    let siswa = add_user(&db, "siswa-1", "siswa").await;
    let guru = add_user(&db, "guru-1", "guru").await;
    let mantan = add_user(&db, "mantan-siswa", "siswa").await;
    store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("penugasan awal");
    let (guru_role, proktor, siswa_role) = (
        db.role("guru").await,
        db.role("proktor").await,
        db.role("siswa").await,
    );

    // Siswa ↔ staf ditolak dua arah, dengan ID baris SSD yang memuat kedua peran.
    let hit = assign(
        &store,
        admin,
        assignment(siswa, guru_role, AssignmentScope::Tenant),
    )
    .await;
    let AssignOutcome::Ssd { constraint_id } = hit else {
        panic!("SSD diharapkan: {hit:?}");
    };
    let pair: Vec<Uuid> = sqlx::query_scalar(
        "SELECT unnest(role_ids) FROM sod_constraints WHERE tenant_id = $1 AND id = $2 ORDER BY 1",
    )
    .bind(A.as_uuid())
    .bind(constraint_id)
    .fetch_all(&mut db.su().await)
    .await
    .expect("baris SSD");
    let mut expected = vec![siswa_role.as_uuid(), guru_role.as_uuid()];
    expected.sort();
    assert_eq!(pair, expected);
    let reverse = assign(
        &store,
        admin,
        assignment(guru, siswa_role, AssignmentScope::Tenant),
    )
    .await;
    assert!(matches!(reverse, AssignOutcome::Ssd { .. }), "{reverse:?}");

    // Dua peran staf, dan cakupan kedua untuk peran yang sama, boleh.
    let staff = assign(
        &store,
        admin,
        assignment(guru, proktor, AssignmentScope::Tenant),
    )
    .await;
    assert_eq!(staff, AssignOutcome::Assigned);
    // Cakupan kelas merujuk kelas yang ada (Q-140).
    let class_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO classes (tenant_id, id, class_code, grade_level) VALUES ($1, $2, 'X-2', 10)",
    )
    .bind(A.as_uuid())
    .bind(class_id)
    .execute(&mut db.su().await)
    .await
    .expect("kelas");
    let class = AssignmentScope::Class { class_id };
    let second = assign(&store, admin, assignment(guru, guru_role, class)).await;
    assert_eq!(second, AssignOutcome::Assigned);

    // Penugasan yang sudah kedaluwarsa tidak dihitung SSD.
    sqlx::query(
        "UPDATE user_role_assignments
            SET valid_from = now() - interval '2 days', valid_until = now() - interval '1 day'
          WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(A.as_uuid())
    .bind(mantan)
    .execute(&mut db.su().await)
    .await
    .expect("kedaluwarsakan");
    let after_expiry = assign(
        &store,
        admin,
        assignment(mantan, guru_role, AssignmentScope::Tenant),
    )
    .await;
    assert_eq!(after_expiry, AssignOutcome::Assigned);

    // Penolakan tidak meninggalkan baris; penugasan berhasil diaudit dengan pelaku.
    let rejected = db
        .count(
            "SELECT count(*) FROM user_role_assignments a JOIN users u
                 ON u.tenant_id = a.tenant_id AND u.id = a.user_id
              WHERE a.tenant_id = $1 AND u.username = 'siswa-1'",
        )
        .await;
    assert_eq!(rejected, 1);
    let audited = db
        .count(
            "SELECT count(*) FROM audit_logs
              WHERE tenant_id = $1 AND actor_kind = 'user' AND action = 'access:manage'",
        )
        .await;
    assert_eq!(audited, 3);
}

#[tokio::test]
async fn prasyarat_cakupan_ruang_dan_sesi_hanya_untuk_staf_aktif() {
    let (db, store, admin) = seeded().await;
    let aktif = add_user(&db, "guru-aktif", "guru").await;
    let nonaktif = add_user(&db, "guru-nonaktif", "guru").await;
    let siswa = add_user(&db, "siswa-1", "siswa").await;
    sqlx::query("UPDATE users SET status = 'inactive' WHERE tenant_id = $1 AND id = $2")
        .bind(A.as_uuid())
        .bind(nonaktif)
        .execute(&mut db.su().await)
        .await
        .expect("nonaktifkan");
    let pengawas = db.role("pengawas").await;
    let fixture = exam_fixture(&db, admin).await;
    let room = AssignmentScope::ExamRoom {
        exam_id: fixture.exam,
        room_id: fixture.room,
    };
    let session = AssignmentScope::ExamSession {
        exam_id: fixture.exam,
        session_slot_id: fixture.slot,
    };
    for (user, scope) in [(nonaktif, room), (siswa, room), (nonaktif, session)] {
        let outcome = assign(&store, admin, assignment(user, pengawas, scope)).await;
        assert_eq!(outcome, AssignOutcome::NotActiveStaff, "{scope:?}");
    }
    assert_eq!(
        assign(&store, admin, assignment(aktif, pengawas, room)).await,
        AssignOutcome::Assigned
    );
    // Cakupan lain tidak memerlukan staf aktif.
    let exam = AssignmentScope::Exam {
        exam_id: fixture.exam,
    };
    assert_eq!(
        assign(&store, admin, assignment(nonaktif, pengawas, exam)).await,
        AssignOutcome::Assigned
    );
    let unknown = Uuid::now_v7();
    assert_eq!(
        assign(&store, admin, assignment(unknown, pengawas, exam)).await,
        AssignOutcome::UserNotFound
    );
    let no_role = RoleId::from_uuid(Uuid::now_v7());
    assert_eq!(
        assign(&store, admin, assignment(aktif, no_role, exam)).await,
        AssignOutcome::RoleNotFound
    );
}

#[tokio::test]
async fn prasyarat_ujian_sesi_ruang_dan_ssd_konflik_kepentingan() {
    let (db, store, admin) = seeded().await;
    let pembuat = add_user(&db, "guru-pembuat", "guru").await;
    let lain = add_user(&db, "guru-lain", "guru").await;
    let pengawas = db.role("pengawas").await;
    let guru = db.role("guru").await;
    let fixture = exam_fixture(&db, pembuat).await;
    let exam = fixture.exam;
    let session = |slot| AssignmentScope::ExamSession {
        exam_id: exam,
        session_slot_id: slot,
    };
    let room = |room| AssignmentScope::ExamRoom {
        exam_id: exam,
        room_id: room,
    };

    // Ujian harus ada dan belum dihapus.
    let missing = AssignmentScope::Exam {
        exam_id: Uuid::now_v7(),
    };
    assert_eq!(
        assign(&store, admin, assignment(lain, pengawas, missing)).await,
        AssignOutcome::ExamNotFound
    );
    // Sesi harus ada di jadwal ujian; ruang harus ditempati siswa aktif di kelas peserta.
    for scope in [session(fixture.other_slot), room(fixture.other_room)] {
        assert_eq!(
            assign(&store, admin, assignment(lain, pengawas, scope)).await,
            AssignOutcome::PrerequisiteScope,
            "{scope:?}"
        );
    }
    for scope in [session(fixture.slot), room(fixture.room)] {
        assert_eq!(
            assign(&store, admin, assignment(lain, pengawas, scope)).await,
            AssignOutcome::Assigned,
            "{scope:?}"
        );
    }
    // Siswa yang tidak memenuhi filter agama tidak dihitung menempati ruang.
    let mut su = db.su().await;
    sqlx::query("UPDATE exams SET religion_filter = 'Kristen' WHERE tenant_id = $1 AND id = $2")
        .bind(A.as_uuid())
        .bind(exam)
        .execute(&mut su)
        .await
        .expect("filter agama");
    assert_eq!(
        assign(
            &store,
            admin,
            assignment(lain, pengawas, room(fixture.room))
        )
        .await,
        AssignOutcome::PrerequisiteScope
    );

    // SSD konflik kepentingan bawaan mati: pembuat paket boleh menjadi Pengawas ujiannya.
    let as_exam = AssignmentScope::Exam { exam_id: exam };
    assert_eq!(
        assign(&store, admin, assignment(pembuat, pengawas, as_exam)).await,
        AssignOutcome::Assigned
    );
    let rule: Uuid = sqlx::query_scalar(
        "UPDATE sod_constraints c SET enabled = true
          WHERE c.tenant_id = $1 AND c.is_system
            AND NOT EXISTS (SELECT 1 FROM roles s WHERE s.tenant_id = c.tenant_id
                                                     AND s.key = 'siswa' AND s.id = ANY(c.role_ids))
         RETURNING c.id",
    )
    .bind(A.as_uuid())
    .fetch_one(&mut su)
    .await
    .expect("nyalakan SSD");
    assert_eq!(
        assign(
            &store,
            admin,
            assignment(pembuat, pengawas, session(fixture.slot))
        )
        .await,
        AssignOutcome::ConflictOfInterest {
            constraint_id: rule
        }
    );
    // Hanya peran Pengawas pada ujian itu yang dibatasi.
    assert_eq!(
        assign(&store, admin, assignment(pembuat, guru, as_exam)).await,
        AssignOutcome::Assigned
    );
    assert_eq!(
        assign(&store, admin, assignment(lain, pengawas, as_exam)).await,
        AssignOutcome::Assigned
    );
}

#[tokio::test]
async fn cakupan_kelas_dan_mapel_merujuk_master_tenant_yang_belum_dihapus() {
    let (db, store, admin) = seeded().await;
    let pembuat = add_user(&db, "guru-pembuat", "guru").await;
    let wali = add_user(&db, "guru-wali", "guru").await;
    let guru = db.role("guru").await;
    let fixture = exam_fixture(&db, pembuat).await;
    let class = |class_id| AssignmentScope::Class { class_id };
    let subject = |subject_id| AssignmentScope::Subject { subject_id };

    assert_eq!(
        assign(&store, admin, assignment(wali, guru, class(fixture.class))).await,
        AssignOutcome::Assigned
    );
    assert_eq!(
        assign(
            &store,
            admin,
            assignment(wali, guru, subject(fixture.subject))
        )
        .await,
        AssignOutcome::Assigned
    );
    let missing = Uuid::now_v7();
    assert_eq!(
        assign(&store, admin, assignment(wali, guru, class(missing))).await,
        AssignOutcome::ClassNotFound
    );
    assert_eq!(
        assign(&store, admin, assignment(wali, guru, subject(missing))).await,
        AssignOutcome::SubjectNotFound
    );

    // Kelas dan mapel milik tenant lain tidak terlihat (RLS); yang sudah dihapus tidak dirujuk.
    let (other_class, other_subject) = (Uuid::now_v7(), Uuid::now_v7());
    let tenant_b = Uuid::from_u128(0x0193a000_0000_7000_8000_00000000b001);
    let mut su = db.su().await;
    for (sql, id) in [
        (
            "INSERT INTO classes (tenant_id, id, class_code, grade_level) VALUES ($1, $2, 'VII-1', 7)",
            other_class,
        ),
        (
            "INSERT INTO subjects (tenant_id, id, code, name) VALUES ($1, $2, 'MTK', 'Matematika')",
            other_subject,
        ),
    ] {
        sqlx::query(sql)
            .bind(tenant_b)
            .bind(id)
            .execute(&mut su)
            .await
            .expect(sql);
    }
    for (sql, id) in [
        (
            "UPDATE classes SET deleted_at = now() WHERE tenant_id = $1 AND id = $2",
            fixture.class,
        ),
        (
            "UPDATE subjects SET deleted_at = now() WHERE tenant_id = $1 AND id = $2",
            fixture.subject,
        ),
    ] {
        sqlx::query(sql)
            .bind(A.as_uuid())
            .bind(id)
            .execute(&mut su)
            .await
            .expect(sql);
    }
    for (scope, expected) in [
        (class(other_class), AssignOutcome::ClassNotFound),
        (subject(other_subject), AssignOutcome::SubjectNotFound),
        (class(fixture.class), AssignOutcome::ClassNotFound),
        (subject(fixture.subject), AssignOutcome::SubjectNotFound),
    ] {
        assert_eq!(
            assign(&store, admin, assignment(wali, guru, scope)).await,
            expected,
            "{scope:?}"
        );
    }
}

#[tokio::test]
async fn admin_sekolah_terakhir_tidak_dapat_dicabut() {
    let (db, store, admin) = seeded().await;
    let admin_role = db.role("admin_sekolah").await;
    let first = assignment_of(&db, admin, "admin_sekolah").await;
    let revoke = |id: RoleAssignmentId| {
        let store = &store;
        async move {
            let mut entry = audit_on(admin, "user_role_assignment", id.to_string());
            entry
                .details
                .insert("operation".to_owned(), serde_json::json!("revoke"));
            store.revoke_role(A, id, &entry).await.expect("revoke_role")
        }
    };
    assert_eq!(revoke(first).await, RevokeOutcome::MinActive);

    // Admin bermasa berlaku tidak dihitung untuk minimum (Q-062).
    let sementara = add_user(&db, "admin-sementara", "guru").await;
    let mut temporary = assignment(sementara, admin_role, AssignmentScope::Tenant);
    temporary.validity = AssignmentValidity::new(
        OffsetDateTime::now_utc(),
        Some(OffsetDateTime::now_utc() + Duration::days(30)),
    )
    .expect("masa berlaku");
    assert_eq!(
        assign(&store, admin, temporary).await,
        AssignOutcome::Assigned
    );
    assert_eq!(revoke(first).await, RevokeOutcome::MinActive);

    // Admin tetap kedua: admin pertama kini boleh dicabut.
    let kedua = add_user(&db, "admin-2", "guru").await;
    let permanent = assignment(kedua, admin_role, AssignmentScope::Tenant);
    assert_eq!(
        assign(&store, admin, permanent).await,
        AssignOutcome::Assigned
    );
    assert_eq!(revoke(first).await, RevokeOutcome::Revoked);
    assert_eq!(revoke(first).await, RevokeOutcome::NotFound);
    let snapshot: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT details->>'user_id', details->>'scope_type' FROM audit_logs
          WHERE tenant_id = $1 AND resource_id = $2 AND details->>'operation' = 'revoke'",
    )
    .bind(A.as_uuid())
    .bind(first.to_string())
    .fetch_one(&mut db.su().await)
    .await
    .expect("audit pencabutan");
    assert_eq!(
        snapshot,
        (Some(admin.to_string()), Some("tenant".to_owned()))
    );
}

#[tokio::test]
async fn penugasan_bersamaan_tidak_melewati_max_active() {
    let (db, store, admin) = seeded().await;
    let pengawas = db.role("pengawas").await;
    let max = |n| NonZeroU32::new(n);
    let cardinality = |role: RoleId| audit_on(admin, "role_cardinality", role.to_string());
    let set = store
        .set_role_max_active(A, pengawas, max(1), &cardinality(pengawas))
        .await;
    assert_eq!(set.ok(), Some(SetMaxOutcome::Updated));
    for round in 0..3 {
        let one = add_user(&db, &format!("guru-a{round}"), "guru").await;
        let two = add_user(&db, &format!("guru-b{round}"), "guru").await;
        let (first, second) = tokio::join!(
            assign(
                &store,
                admin,
                assignment(one, pengawas, AssignmentScope::Tenant)
            ),
            assign(
                &store,
                admin,
                assignment(two, pengawas, AssignmentScope::Tenant)
            ),
        );
        let outcomes = [first, second];
        if round == 0 {
            assert_eq!(
                outcomes
                    .iter()
                    .filter(|o| **o == AssignOutcome::Assigned)
                    .count(),
                1,
                "{outcomes:?}"
            );
        } else {
            assert_eq!(outcomes, [AssignOutcome::MaxActive; 2]);
        }
    }
    let holders = db
        .count(
            "SELECT count(*) FROM user_role_assignments a JOIN roles r
                 ON r.tenant_id = a.tenant_id AND r.id = a.role_id
              WHERE a.tenant_id = $1 AND r.key = 'pengawas'",
        )
        .await;
    assert_eq!(holders, 1);

    // Batas baru di bawah jumlah saat ini, atau di bawah min_active, ditolak.
    let admin_role = db.role("admin_sekolah").await;
    let kedua = add_user(&db, "admin-2", "guru").await;
    let permanent = assignment(kedua, admin_role, AssignmentScope::Tenant);
    assert_eq!(
        assign(&store, admin, permanent).await,
        AssignOutcome::Assigned
    );
    let below = store
        .set_role_max_active(A, admin_role, max(1), &cardinality(admin_role))
        .await;
    assert_eq!(below.ok(), Some(SetMaxOutcome::BelowCurrent));
    sqlx::query("INSERT INTO role_cardinality (tenant_id, role_id, min_active) VALUES ($1, $2, 3)")
        .bind(A.as_uuid())
        .bind(db.role("proktor").await.as_uuid())
        .execute(&mut db.su().await)
        .await
        .expect("min proktor");
    let proktor = db.role("proktor").await;
    let under_min = store
        .set_role_max_active(A, proktor, max(2), &cardinality(proktor))
        .await;
    assert_eq!(under_min.ok(), Some(SetMaxOutcome::BelowMinimum));
    let unknown = RoleId::from_uuid(Uuid::now_v7());
    let missing = store
        .set_role_max_active(A, unknown, None, &cardinality(unknown))
        .await;
    assert_eq!(missing.ok(), Some(SetMaxOutcome::RoleNotFound));
    let cleared = store
        .set_role_max_active(A, pengawas, None, &cardinality(pengawas))
        .await;
    assert_eq!(cleared.ok(), Some(SetMaxOutcome::Updated));
    let audited = db
        .count(
            "SELECT count(*) FROM audit_logs
              WHERE tenant_id = $1 AND actor_kind = 'user' AND resource_type = 'role_cardinality'",
        )
        .await;
    // Hanya dua perubahan yang berhasil yang diaudit; yang ditolak ikut di-rollback.
    assert_eq!(audited, 2);
}

#[tokio::test]
async fn seed_batasan_sistem_idempoten() {
    let (db, store, _) = seeded().await;
    let again = store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed ulang");
    assert_eq!(again.constraints_created, 0);
    let ssd = db
        .count(
            "SELECT count(*) FROM sod_constraints
              WHERE tenant_id = $1 AND kind = 'ssd' AND is_system AND enabled AND max_count = 1",
        )
        .await;
    assert_eq!(ssd, 6);
    // SSD konflik kepentingan (Q-129): satu baris sistem {guru, pengawas}, bawaan mati.
    let conflict = db
        .count(
            "SELECT count(*) FROM sod_constraints c
              WHERE c.tenant_id = $1 AND c.kind = 'ssd' AND c.is_system AND NOT c.enabled
                AND c.max_count = 1
                AND c.role_ids @> ARRAY(SELECT id FROM roles
                                         WHERE tenant_id = $1 AND key IN ('guru', 'pengawas'))
                AND cardinality(c.role_ids) = 2",
        )
        .await;
    assert_eq!(conflict, 1);
    let admin_min = db
        .count(
            "SELECT min_active::bigint FROM role_cardinality c JOIN roles r
                 ON r.tenant_id = c.tenant_id AND r.id = c.role_id
              WHERE c.tenant_id = $1 AND r.key = 'admin_sekolah' AND c.max_active IS NULL",
        )
        .await;
    assert_eq!(admin_min, 1);
}

fn keys(keys: &[&'static str]) -> BTreeSet<&'static str> {
    keys.iter().copied().collect()
}

#[tokio::test]
async fn izin_langsung_diganti_dan_izin_terkunci_tidak_berubah() {
    let (db, store, admin) = seeded().await;
    let guru = db.role("guru").await;
    let entry = |role: RoleId| audit_on(admin, "role", role.to_string());
    let before = db.epoch().await;

    let updated = store
        .set_role_permissions(
            A,
            guru,
            &keys(&["exams:view", "results:view", "audit:view"]),
            &entry(guru),
        )
        .await
        .expect("ganti");
    let SetPermissionsOutcome::Updated { added, removed } = updated else {
        panic!("{updated:?}");
    };
    assert_eq!(added, ["audit:view"]);
    assert!(
        removed.contains(&"questions:view".to_owned()),
        "{removed:?}"
    );
    assert_eq!(
        db.direct("guru").await,
        ["audit:view", "exams:view", "results:view"]
    );
    assert_eq!(db.epoch().await, before + 1);
    let details: serde_json::Value = sqlx::query_scalar(
        "SELECT details FROM audit_logs
          WHERE tenant_id = $1 AND resource_type = 'role' AND actor_kind = 'user'",
    )
    .bind(A.as_uuid())
    .fetch_one(&mut db.su().await)
    .await
    .expect("audit");
    assert_eq!(details["added"], serde_json::json!(["audit:view"]));
    assert_eq!(details["removed"], serde_json::json!(removed));

    // Daftar yang sama: tidak ada yang ditulis.
    let same = store
        .set_role_permissions(
            A,
            guru,
            &keys(&["exams:view", "results:view", "audit:view"]),
            &entry(guru),
        )
        .await;
    assert_eq!(same.ok(), Some(SetPermissionsOutcome::Unchanged));
    assert_eq!(db.epoch().await, before + 1);

    // Izin terkunci tidak dapat dicabut atau ditambahkan; tidak ada yang tertulis.
    let operator = db.role("operator").await;
    let held = db.direct("operator").await;
    let mut without: BTreeSet<&'static str> = held
        .iter()
        .filter_map(|key| domain::authz::catalog::permission(key).map(|def| def.key))
        .collect();
    without.remove("credentials:decrypt");
    let revoked = store
        .set_role_permissions(A, operator, &without, &entry(operator))
        .await;
    assert_eq!(
        revoked.ok(),
        Some(SetPermissionsOutcome::LockedChanged {
            permission: "credentials:decrypt".to_owned()
        })
    );
    assert_eq!(db.direct("operator").await, held);
    let added_locked = store
        .set_role_permissions(
            A,
            guru,
            &keys(&["exams:view", "settings:security"]),
            &entry(guru),
        )
        .await;
    assert_eq!(
        added_locked.ok(),
        Some(SetPermissionsOutcome::LockedChanged {
            permission: "settings:security".to_owned()
        })
    );
    assert_eq!(
        db.direct("guru").await,
        ["audit:view", "exams:view", "results:view"]
    );

    let unknown = RoleId::from_uuid(Uuid::now_v7());
    let missing = store
        .set_role_permissions(A, unknown, &keys(&["exams:view"]), &entry(unknown))
        .await;
    assert_eq!(missing.ok(), Some(SetPermissionsOutcome::RoleNotFound));
    assert_eq!(db.epoch().await, before + 1);
    let audited = db
        .count(
            "SELECT count(*) FROM audit_logs
              WHERE tenant_id = $1 AND actor_kind = 'user' AND resource_type = 'role'",
        )
        .await;
    assert_eq!(audited, 1);
}

#[tokio::test]
async fn penggantian_izin_bersamaan_diserialkan() {
    let (db, store, admin) = seeded().await;
    let pengawas = db.role("pengawas").await;
    let entry = audit_on(admin, "role", pengawas.to_string());
    for _ in 0..3 {
        let one = keys(&["exams:view", "master:view"]);
        let two = keys(&["exams:view", "violations:view"]);
        let (first, second) = tokio::join!(
            store.set_role_permissions(A, pengawas, &one, &entry),
            store.set_role_permissions(A, pengawas, &two, &entry),
        );
        // Keduanya berhasil tanpa bentrok kunci. Mulai putaran kedua peran sudah memegang salah
        // satu daftar, jadi yang kebetulan berjalan lebih dulu boleh `Unchanged`; yang berjalan
        // kemudian selalu mengubah.
        let outcomes = [first, second];
        assert!(
            outcomes.iter().all(|outcome| matches!(
                outcome,
                Ok(SetPermissionsOutcome::Updated { .. } | SetPermissionsOutcome::Unchanged)
            )),
            "{outcomes:?}"
        );
        assert!(
            outcomes
                .iter()
                .any(|outcome| matches!(outcome, Ok(SetPermissionsOutcome::Updated { .. }))),
            "{outcomes:?}"
        );
        let direct = db.direct("pengawas").await;
        assert!(
            direct == ["exams:view", "master:view"] || direct == ["exams:view", "violations:view"],
            "{direct:?}"
        );
    }
}

#[tokio::test]
async fn katalog_peran_urut_prioritas_dengan_induk_dan_izin_warisan() {
    let (db, _store, _) = seeded().await;
    let roles = db.catalog().await.roles(A).await.expect("peran");
    let order: Vec<&str> = roles.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        order,
        [
            "admin_sekolah",
            "operator",
            "koordinator_kurikulum",
            "proktor",
            "guru",
            "pengawas",
            "siswa",
            // Peran impersonasi platform (Q-101): tanpa junior, seri menurut key.
            "support"
        ]
    );
    let operator = &roles[1];
    let parents: Vec<&str> = operator.parents.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(parents, ["koordinator_kurikulum", "proktor"]);
    assert_eq!(operator.permissions, db.direct("operator").await);
    assert!(
        operator
            .inherited_permissions
            .contains(&"exams:monitor".to_owned())
    );
    assert!(
        operator
            .inherited_permissions
            .contains(&"results:recalculate".to_owned())
    );
    assert!(
        operator
            .inherited_permissions
            .iter()
            .all(|key| !operator.permissions.contains(key))
    );
    let mut sorted = operator.inherited_permissions.clone();
    sorted.sort();
    assert_eq!(operator.inherited_permissions, sorted);
    let siswa = &roles[6];
    assert!(siswa.parents.is_empty() && siswa.inherited_permissions.is_empty());
    assert!(roles.iter().all(|r| r.is_system));
}

#[tokio::test]
async fn katalog_penugasan_tanpa_yang_kedaluwarsa_berhalaman() {
    let (db, store, admin) = seeded().await;
    let budi = add_user(&db, "budi", "guru").await;
    let ani = add_user(&db, "ani", "guru").await;
    store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed ulang");
    let pengawas = db.role("pengawas").await;
    let mut granted = assignment(budi, pengawas, AssignmentScope::Tenant);
    granted.granted_by = Some(UserId::from_uuid(admin));
    assert_eq!(
        assign(&store, admin, granted).await,
        AssignOutcome::Assigned
    );
    let expired = RoleAssignmentId::from_uuid(Uuid::now_v7());
    sqlx::query(
        "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type,
                                            valid_from, valid_until)
         VALUES ($1, $2, $3, $4, 'tenant', now() - interval '2 days', now() - interval '1 day')",
    )
    .bind(A.as_uuid())
    .bind(expired.as_uuid())
    .bind(ani)
    .bind(pengawas.as_uuid())
    .execute(&mut db.su().await)
    .await
    .expect("penugasan kedaluwarsa");

    let catalog = db.catalog().await;
    let all = catalog
        .assignments(A, AssignmentFilter::default(), None, 100)
        .await
        .expect("penugasan");
    let listed: Vec<(&str, &str)> = all
        .iter()
        .map(|a| (a.user.username.as_str(), a.role.key.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("admin-1", "admin_sekolah"),
            ("ani", "guru"),
            ("budi", "guru"),
            ("budi", "pengawas")
        ]
    );
    assert_eq!(
        all[3].granted_by.as_ref().map(|g| g.username.as_str()),
        Some("admin-1")
    );
    assert!(all[0].granted_by.is_none());
    assert_eq!(all[0].role_juniors, 5);

    // Halaman satu-satu menghasilkan urutan yang sama.
    let mut paged = Vec::new();
    let mut after: Option<AssignmentKey> = None;
    loop {
        let page = catalog
            .assignments(A, AssignmentFilter::default(), after.as_ref(), 1)
            .await
            .expect("halaman");
        let Some(row) = page.into_iter().next() else {
            break;
        };
        after = Some(AssignmentKey::of(&row));
        paged.push(row.id);
    }
    assert_eq!(paged, all.iter().map(|a| a.id).collect::<Vec<_>>());

    let filter = AssignmentFilter {
        user: Some(UserId::from_uuid(budi)),
        role: Some(pengawas),
    };
    let filtered = catalog
        .assignments(A, filter, None, 100)
        .await
        .expect("filter");
    assert_eq!(filtered.len(), 1);
    let ani_only = AssignmentFilter {
        user: Some(UserId::from_uuid(ani)),
        role: Some(pengawas),
    };
    assert!(
        catalog
            .assignments(A, ani_only, None, 100)
            .await
            .expect("filter")
            .is_empty()
    );
    let old = catalog.assignment(A, expired).await.expect("satu");
    assert_eq!(old.map(|a| a.id), Some(expired));
    let none = catalog
        .assignment(A, RoleAssignmentId::from_uuid(Uuid::now_v7()))
        .await
        .expect("satu");
    assert!(none.is_none());
}

#[tokio::test]
async fn katalog_batasan_dan_kebijakan() {
    let (db, _store, _) = seeded().await;
    let catalog = db.catalog().await;
    let constraints = catalog.constraints(A).await.expect("batasan");
    assert_eq!(constraints.sod.len(), 7);
    let (student_staff, conflict): (Vec<_>, Vec<_>) = constraints
        .sod
        .iter()
        .partition(|sod| sod.roles.iter().any(|r| r.key == "siswa"));
    assert_eq!(student_staff.len(), 6);
    for sod in student_staff {
        assert_eq!(sod.kind, SodKind::Ssd);
        assert_eq!(sod.constraint, ConstraintCode::SsdStudentStaff);
        assert!(sod.is_system && sod.enabled);
        assert_eq!(sod.max_count, 1);
    }
    let [conflict] = conflict.as_slice() else {
        panic!("satu SSD konflik kepentingan diharapkan: {conflict:?}");
    };
    assert_eq!(conflict.constraint, ConstraintCode::SsdPackageAuthorProctor);
    assert!(conflict.is_system && !conflict.enabled);
    let keys: Vec<&str> = conflict.roles.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["guru", "pengawas"]);
    assert_eq!(constraints.cardinality.len(), 1);
    let admin = &constraints.cardinality[0];
    assert_eq!(
        (
            admin.role.key.as_str(),
            admin.min_active,
            admin.max_active,
            admin.active_count
        ),
        ("admin_sekolah", 1, None, 1)
    );

    // Baris terkunci tetap enforce; params dari authz_policies.
    sqlx::query(
        "INSERT INTO authz_policies (tenant_id, policy_id, mode, params)
         VALUES ($1, 'ABAC-02', 'off', '{\"batas\": 3}')",
    )
    .bind(A.as_uuid())
    .execute(&mut db.su().await)
    .await
    .expect("kebijakan");
    let policies = catalog.policies(A).await.expect("kebijakan");
    let ids: Vec<&str> = policies.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "ABAC-02", "ABAC-03", "ABAC-04", "ABAC-05", "ABAC-06", "ABAC-07", "BASE"
        ]
    );
    for policy in &policies {
        let expected = match policy.id.as_str() {
            "ABAC-05" | "ABAC-06" => (false, PolicyMode::Shadow),
            "ABAC-07" => (false, PolicyMode::Off),
            _ => (true, PolicyMode::Enforce),
        };
        assert_eq!((policy.locked, policy.mode), expected, "{}", policy.id);
    }
    assert_eq!(policies[0].params.get("batas"), Some(&serde_json::json!(3)));
    assert!(policies[3].params.is_empty());
}
