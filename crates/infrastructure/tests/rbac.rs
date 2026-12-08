//! F0-12: peran sistem, hierarki, `role_closure`, dan penugasan awal dengan PostgreSQL 18 asli
//! lewat testcontainers (peran `ezcbt_app` dengan RLS). Tenant dari seed dev; pengguna sintetis.

use std::collections::BTreeSet;

use application::ports::audit::AuditEntry;
use application::ports::rbac::{AddParentOutcome, RbacStore, SeedOutcome};
use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::catalog::{PERMISSIONS, SYSTEM_ROLES, effective_permissions};
use domain::tenant::TenantId;
use infrastructure::postgres::{PgRbacStore, connect_pool};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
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
            roles_created: 7,
            assignments_created: 3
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
    assert_eq!(locked, ["admin_sekolah", "operator"]);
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
                AND resource_type IN ('role', 'user_role_assignment')",
        )
        .await;
    assert_eq!(audited, 7 + 3);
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
            assignments_created: 1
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
