//! F0-17: `CedarAccessReview` (tinjauan akses simetris, simulasi, divergensi) dengan PostgreSQL 18
//! asli lewat testcontainers (peran `ezcbt_app` dengan RLS). Tenant dari seed dev; pengguna
//! sintetis. Tes properti: "siapa bisa X" dan "Y bisa apa" konsisten untuk matriks peran sistem.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use application::ports::audit::AuditEntry;
use application::ports::authz::{Action, PolicyModeStore, Principal, Resource};
use application::ports::rbac::RbacStore;
use application::ports::review::{AccessReview, DivergenceFilter, DivergenceKey, HolderKey};
use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::catalog::{PERMISSIONS, SYSTEM_ROLES, permission};
use domain::authz::constraints::AssignmentScope;
use domain::authz::policy::PolicyMode;
use domain::identity::{SessionId, UserId, UserRole};
use domain::tenant::TenantId;
use infrastructure::cedar::library::{DEFAULTS_FILE, POLICY_FILES, SCHEMA_FILE};
use infrastructure::cedar::{CedarAccessReview, PolicyLibrary};
use infrastructure::postgres::{PgPolicyModeStore, PgRbacStore, connect_pool};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestRunner};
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

    async fn app(&self) -> PgPool {
        connect_pool(&self.url("ezcbt_app"), 4, 0)
            .await
            .expect("pool")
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

/// PostgreSQL dengan migrasi, katalog izin, dan tenant seed dev.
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

async fn add_user(db: &Db, username: &str, role: &str) -> UserId {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ($1, gen_random_uuid(), $2, NULL, $3) RETURNING id",
    )
    .bind(A.as_uuid())
    .bind(username)
    .bind(role)
    .fetch_one(&mut db.su().await)
    .await
    .expect("tambah pengguna");
    UserId::from_uuid(id)
}

/// Peran sistem tenant A, beserta penugasan dasar pengguna yang sudah ada.
async fn seed(db: &Db) {
    PgRbacStore::new(db.app().await)
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
}

/// Penugasan langsung lewat superuser, sehingga masa berlaku di masa lalu dapat dibuat.
async fn insert_assignment(
    db: &Db,
    user: UserId,
    role: RoleId,
    exam: Option<Uuid>,
    valid_from: OffsetDateTime,
    valid_until: Option<OffsetDateTime>,
) {
    sqlx::query(
        "INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, exam_id, valid_from, valid_until)
         VALUES ($1, gen_random_uuid(), $2, $3, $4, $5, $6, $7)",
    )
    .bind(A.as_uuid())
    .bind(user.as_uuid())
    .bind(role.as_uuid())
    .bind(if exam.is_some() { "exam" } else { "tenant" })
    .bind(exam)
    .bind(valid_from)
    .bind(valid_until)
    .execute(&mut db.su().await)
    .await
    .expect("penugasan");
}

fn embedded() -> Arc<PolicyLibrary> {
    Arc::new(PolicyLibrary::embedded().expect("kebijakan"))
}

fn principal(user: UserId) -> Principal {
    Principal {
        tenant: A,
        user,
        session: SessionId::from_uuid(Uuid::now_v7()),
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
    }
}

fn action(key: &str) -> Action {
    permission(key).expect("izin katalog")
}

fn keys(path: &[&str]) -> Vec<String> {
    path.iter().map(|key| (*key).to_owned()).collect()
}

#[tokio::test]
async fn siapa_bisa_x_membawa_asal_jalur_cakupan_dan_halaman() {
    let db = postgres().await;
    add_user(&db, "admin-1", "admin_sekolah").await;
    let guru = add_user(&db, "guru-1", "guru").await;
    add_user(&db, "proktor-1", "proktor").await;
    let lampau = add_user(&db, "guru-2", "guru").await;
    let nanti = add_user(&db, "guru-3", "guru").await;
    seed(&db).await;
    let pengawas = db.role("pengawas").await;
    let exam = Uuid::now_v7();
    let now = OffsetDateTime::now_utc();
    insert_assignment(&db, guru, pengawas, Some(exam), now, None).await;
    insert_assignment(
        &db,
        lampau,
        pengawas,
        None,
        now - Duration::hours(2),
        Some(now - Duration::hours(1)),
    )
    .await;
    insert_assignment(&db, nanti, pengawas, None, now + Duration::hours(1), None).await;
    let review = CedarAccessReview::new(db.app().await, embedded());

    let holders = review
        .holders(A, "exams:monitor", None, 50)
        .await
        .expect("pemegang");
    let summary: Vec<_> = holders
        .iter()
        .map(|h| {
            (
                h.user.username.as_str(),
                h.assigned_role.key.as_str(),
                h.source_role.key.as_str(),
                h.path.clone(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "admin-1",
                "admin_sekolah",
                "pengawas",
                keys(&["admin_sekolah", "operator", "proktor", "pengawas"])
            ),
            ("guru-1", "pengawas", "pengawas", keys(&["pengawas"])),
            (
                "proktor-1",
                "proktor",
                "pengawas",
                keys(&["proktor", "pengawas"])
            ),
        ]
    );
    assert_eq!(holders[1].scope, AssignmentScope::Exam { exam_id: exam });
    assert_eq!(holders[0].scope, AssignmentScope::Tenant);
    assert_eq!(holders[1].user.role, UserRole::Guru);

    // Dua halaman tanpa duplikasi.
    let first = review
        .holders(A, "exams:monitor", None, 2)
        .await
        .expect("halaman 1");
    assert_eq!(first, holders[..2]);
    let after = HolderKey::of(&first[1]);
    let second = review
        .holders(A, "exams:monitor", Some(&after), 2)
        .await
        .expect("halaman 2");
    assert_eq!(second, holders[2..]);

    // Izin yang hanya dimiliki Siswa: tidak ada pemegang di sini.
    assert!(
        review
            .holders(A, "exams:take", None, 50)
            .await
            .expect("kosong")
            .is_empty()
    );
}

/// Pustaka tertanam ditambah `TEST-SHADOW` (bawaan `shadow`) yang membatasi semua action.
fn library_with_shadow_policy() -> Arc<PolicyLibrary> {
    let texts: Vec<&str> = POLICY_FILES
        .iter()
        .map(|(_, text)| *text)
        .chain([
            "@id(\"TEST-SHADOW\") forbid (principal, action, resource) when { context.rbac_granted };",
        ])
        .collect();
    let defaults = format!("{DEFAULTS_FILE}\"TEST-SHADOW\" = \"shadow\"\n");
    Arc::new(PolicyLibrary::from_sources(SCHEMA_FILE, &texts, &defaults).expect("pustaka uji"))
}

#[tokio::test]
async fn kebijakan_pembatas_mengikuti_mode_tenant() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    seed(&db).await;
    let pool = db.app().await;
    let library = library_with_shadow_policy();
    let review = CedarAccessReview::new(pool.clone(), Arc::clone(&library));
    let mode_of = |policies: Vec<application::ports::review::RestrictingPolicy>| {
        policies
            .into_iter()
            .find(|policy| policy.id == "TEST-SHADOW")
            .map(|policy| policy.mode)
    };

    let before = review
        .restricting(A, action("users:view"))
        .await
        .expect("pembatas");
    assert_eq!(mode_of(before), Some(PolicyMode::Shadow));

    let audit = AuditEntry::new(Actor::User(admin), AuditAction::AccessManage, None);
    PgPolicyModeStore::new(pool, library)
        .set_mode(A, "TEST-SHADOW", PolicyMode::Off, &audit)
        .await
        .expect("set_mode");
    let after = review
        .restricting(A, action("users:view"))
        .await
        .expect("pembatas");
    assert_eq!(mode_of(after), Some(PolicyMode::Off));
}

#[tokio::test]
async fn y_bisa_apa_mengelompokkan_izin_per_penugasan() {
    let db = postgres().await;
    let guru = add_user(&db, "guru-1", "guru").await;
    let proktor = add_user(&db, "proktor-1", "proktor").await;
    seed(&db).await;
    let exam = Uuid::now_v7();
    insert_assignment(
        &db,
        guru,
        db.role("pengawas").await,
        Some(exam),
        OffsetDateTime::now_utc(),
        None,
    )
    .await;
    let review = CedarAccessReview::new(db.app().await, embedded());

    let access = review
        .user_access(A, guru)
        .await
        .expect("akses")
        .expect("ada");
    assert_eq!(access.user.username, "guru-1");
    let roles: Vec<_> = access
        .assignments
        .iter()
        .map(|a| a.role.key.as_str())
        .collect();
    assert_eq!(roles, ["guru", "pengawas"]);
    let pengawas = &access.assignments[1];
    assert_eq!(pengawas.scope, AssignmentScope::Exam { exam_id: exam });
    let monitor = pengawas
        .permissions
        .iter()
        .find(|p| p.key == "exams:monitor")
        .expect("exams:monitor");
    assert_eq!(monitor.source_role.key, "pengawas");
    assert_eq!(monitor.path, keys(&["pengawas"]));
    let sorted: Vec<_> = pengawas.permissions.iter().map(|p| &p.key).collect();
    assert!(sorted.windows(2).all(|w| w[0] < w[1]), "urut key izin");

    let proktor_access = review
        .user_access(A, proktor)
        .await
        .expect("akses")
        .expect("ada");
    let inherited = proktor_access.assignments[0]
        .permissions
        .iter()
        .find(|p| p.key == "exams:monitor")
        .expect("warisan");
    assert_eq!(inherited.path, keys(&["proktor", "pengawas"]));

    let missing = UserId::from_uuid(Uuid::now_v7());
    assert_eq!(review.user_access(A, missing).await.expect("cari"), None);
    assert!(!review.user_exists(A, missing).await.expect("cari"));
    assert!(review.user_exists(A, guru).await.expect("cari"));
}

#[tokio::test]
async fn simulasi_mengikuti_policyset_enforce_tanpa_log() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let siswa = add_user(&db, "siswa-1", "siswa").await;
    seed(&db).await;
    let review = CedarAccessReview::new(db.app().await, embedded());
    let tenant = Resource::tenant(A);

    let allowed = review
        .simulate(&principal(admin), action("users:view"), &tenant)
        .await
        .expect("simulasi");
    assert!(allowed.allowed && allowed.rbac_granted);
    assert!(!allowed.policy_ids.is_empty());

    let no_grant = review
        .simulate(&principal(siswa), action("users:view"), &tenant)
        .await
        .expect("simulasi");
    assert!(!no_grant.allowed && !no_grant.rbac_granted);
    assert!(no_grant.policy_ids.is_empty());

    db.exec(
        "UPDATE tenants SET status = 'suspended'
          WHERE id = '0193a000-0000-7000-8000-00000000a001'",
    )
    .await;
    let forbid = review
        .simulate(&principal(admin), action("users:manage"), &tenant)
        .await
        .expect("simulasi");
    assert!(!forbid.allowed && forbid.rbac_granted);
    assert_eq!(forbid.policy_ids, ["ABAC-03"]);

    assert_eq!(
        db.count("SELECT count(*) FROM authz_decision_logs WHERE tenant_id = $1")
            .await,
        0
    );
    assert_eq!(
        db.count("SELECT count(*) FROM authz_divergences WHERE tenant_id = $1")
            .await,
        0
    );
}

async fn insert_divergence(db: &Db, user: UserId, at: OffsetDateTime, action: &str, policy: &str) {
    sqlx::query(
        "INSERT INTO authz_divergences
             (tenant_id, id, created_at, user_id, session_id, action, resource_type, resource_id,
              enforce_decision, shadow_decision, policy_ids)
         VALUES ($1, $2, $3, $4, $5, $6, 'Tenant', NULL, 'allow', 'deny', ARRAY[$7])",
    )
    .bind(A.as_uuid())
    .bind(Uuid::now_v7())
    .bind(at)
    .bind(user.as_uuid())
    .bind(Uuid::now_v7())
    .bind(action)
    .bind(policy)
    .execute(&mut db.su().await)
    .await
    .expect("divergensi");
}

#[tokio::test]
async fn divergensi_terbaru_dulu_difilter_dan_dipaginasi() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    seed(&db).await;
    // Partisi tersedia untuk bulan berjalan dan sesudahnya; waktu sedikit di depan.
    let base = OffsetDateTime::now_utc() + Duration::minutes(1);
    insert_divergence(&db, admin, base, "users:view", "P-1").await;
    insert_divergence(
        &db,
        admin,
        base + Duration::minutes(1),
        "users:manage",
        "P-2",
    )
    .await;
    insert_divergence(&db, admin, base + Duration::minutes(2), "exams:view", "P-1").await;
    let review = CedarAccessReview::new(db.app().await, embedded());
    let all = DivergenceFilter::default();

    let first = review
        .divergences(A, &all, None, 2)
        .await
        .expect("halaman 1");
    let actions: Vec<_> = first.iter().map(|d| d.action.as_str()).collect();
    assert_eq!(actions, ["exams:view", "users:manage"]);
    assert_eq!(first[0].username, "admin-1");
    assert!(first[0].enforce_allowed && !first[0].shadow_allowed);
    let after = DivergenceKey::of(&first[1]);
    let second = review
        .divergences(A, &all, Some(&after), 2)
        .await
        .expect("halaman 2");
    let actions: Vec<_> = second.iter().map(|d| d.action.as_str()).collect();
    assert_eq!(actions, ["users:view"]);

    let by_policy = review
        .divergences(
            A,
            &DivergenceFilter {
                policy_id: Some("P-1".to_owned()),
                ..DivergenceFilter::default()
            },
            None,
            10,
        )
        .await
        .expect("filter kebijakan");
    assert_eq!(by_policy.len(), 2);

    let window = review
        .divergences(
            A,
            &DivergenceFilter {
                from: Some(base + Duration::seconds(30)),
                to: Some(base + Duration::minutes(2)),
                policy_id: None,
            },
            None,
            10,
        )
        .await
        .expect("filter waktu");
    let actions: Vec<_> = window.iter().map(|d| d.action.as_str()).collect();
    assert_eq!(actions, ["users:manage"]);
}

/// Masa berlaku penugasan acak: tidak ada, berlaku, kedaluwarsa, atau belum mulai.
#[derive(Debug, Clone, Copy)]
enum Validity {
    None,
    Active,
    Expired,
    Future,
}

fn validity() -> impl Strategy<Value = Validity> {
    prop_oneof![
        Just(Validity::None),
        Just(Validity::Active),
        Just(Validity::Expired),
        Just(Validity::Future),
    ]
}

/// (pengguna, penugasan, izin, peran asal, jalur).
type Fact = (Uuid, Uuid, String, String, Vec<String>);

async fn consistent(
    db: &Db,
    review: &CedarAccessReview,
    roles: &[(RoleId, &'static str)],
    case: u32,
    users: &[Vec<Validity>],
) -> Result<(), TestCaseError> {
    let now = OffsetDateTime::now_utc();
    let prefix = format!("p{case:03}-");
    let mut created = Vec::new();
    for (index, plan) in users.iter().enumerate() {
        let user = add_user(db, &format!("{prefix}{index}"), "guru").await;
        for ((role, _), validity) in roles.iter().zip(plan) {
            let (from, until) = match validity {
                Validity::None => continue,
                Validity::Active => (now - Duration::minutes(1), None),
                Validity::Expired => (now - Duration::hours(2), Some(now - Duration::hours(1))),
                Validity::Future => (now + Duration::hours(1), None),
            };
            insert_assignment(db, user, *role, None, from, until).await;
        }
        created.push(user);
    }

    // "Y bisa apa" untuk setiap pengguna kasus ini.
    let mut by_user = BTreeSet::<Fact>::new();
    for user in &created {
        let access = review
            .user_access(A, *user)
            .await
            .map_err(|e| TestCaseError::fail(e.to_string()))?
            .ok_or_else(|| TestCaseError::fail("pengguna hilang"))?;
        for assignment in access.assignments {
            for source in assignment.permissions {
                by_user.insert((
                    user.as_uuid(),
                    assignment.id.as_uuid(),
                    source.key,
                    source.source_role.key,
                    source.path,
                ));
            }
        }
    }

    // "Siapa bisa X" untuk setiap izin katalog, dibatasi ke pengguna kasus ini.
    let mut by_permission = BTreeSet::<Fact>::new();
    for def in PERMISSIONS {
        for holder in review
            .holders(A, def.key, None, 1_000)
            .await
            .map_err(|e| TestCaseError::fail(e.to_string()))?
        {
            if holder.user.username.starts_with(&prefix) {
                by_permission.insert((
                    holder.user.id.as_uuid(),
                    holder.assignment.as_uuid(),
                    def.key.to_owned(),
                    holder.source_role.key,
                    holder.path,
                ));
            }
        }
    }
    prop_assert_eq!(by_user, by_permission);
    Ok(())
}

/// Satu kontainer untuk seluruh kasus; setiap kasus memakai pengguna baru.
#[test]
fn siapa_bisa_x_dan_y_bisa_apa_konsisten_untuk_matriks_peran_sistem() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    // Kontainer dibersihkan secara async saat `db` di-drop: butuh konteks runtime (dilepas
    // sesudah `db`, sebelum `runtime`).
    let _context = runtime.enter();
    let (db, review, roles) = runtime.block_on(async {
        let db = postgres().await;
        seed(&db).await;
        let mut roles = Vec::new();
        for def in SYSTEM_ROLES {
            roles.push((db.role(def.key()).await, def.key()));
        }
        let review = CedarAccessReview::new(db.app().await, embedded());
        (db, review, roles)
    });
    let cases = AtomicU32::new(0);
    let strategy =
        prop::collection::vec(prop::collection::vec(validity(), SYSTEM_ROLES.len()), 1..4);
    let mut runner = TestRunner::new(Config {
        cases: 24,
        failure_persistence: None,
        ..Config::default()
    });
    let result = runner.run(&strategy, |users| {
        let case = cases.fetch_add(1, Ordering::Relaxed);
        runtime.block_on(consistent(&db, &review, &roles, case, &users))
    });
    if let Err(failure) = result {
        panic!("{failure}");
    }
}
