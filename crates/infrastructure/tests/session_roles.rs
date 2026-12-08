//! F0-16: aktivasi peran sesi (`session_active_roles`), DSD, `sessions.authz_epoch`, audit
//! `auth:switch_roles`, dan dampaknya pada `CedarAuthorizer` dengan PostgreSQL 18 asli lewat
//! testcontainers (peran `ezcbt_app` dengan RLS). Tenant dari seed dev; pengguna sintetis.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

use application::ports::audit::AuditEntry;
use application::ports::authz::{
    Action, Authorizer, EffectivePermissions, Principal, Resource, SessionRoleStore, SessionRoles,
    SetRolesOutcome,
};
use application::ports::rbac::RbacStore;
use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::catalog::{PERMISSIONS, SYSTEM_ROLES, permission};
use domain::identity::{SessionId, UserId, UserRole};
use domain::tenant::TenantId;
use infrastructure::cedar::{CedarAuthorizer, GrantCache, PolicyLibrary};
use infrastructure::postgres::{PgRbacStore, PgSessionRoleStore, connect_pool};
use sqlx::{Connection, PgConnection, PgPool};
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

    async fn session_epoch(&self, session: SessionId) -> i64 {
        sqlx::query_scalar("SELECT authz_epoch FROM sessions WHERE tenant_id = $1 AND id = $2")
            .bind(A.as_uuid())
            .bind(session.as_uuid())
            .fetch_one(&mut self.su().await)
            .await
            .expect("epoch sesi")
    }
}

/// PostgreSQL dengan migrasi, katalog izin, tenant seed dev, dan peran sistem tenant A.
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
    PgRbacStore::new(db.app().await)
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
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

async fn add_session(db: &Db, user: UserId) -> SessionId {
    let id = SessionId::from_uuid(Uuid::now_v7());
    sqlx::query(
        "INSERT INTO sessions (tenant_id, id, user_id, refresh_token_hash, expires_at)
         VALUES ($1, $2, $3, 'hash-sintetis', now() + interval '7 days')",
    )
    .bind(A.as_uuid())
    .bind(id.as_uuid())
    .bind(user.as_uuid())
    .execute(&mut db.su().await)
    .await
    .expect("sesi");
    id
}

/// Penugasan bercakupan tenant langsung lewat superuser (SSD bukan pokok uji ini).
async fn assign(db: &Db, user: UserId, role: RoleId) {
    sqlx::query(
        "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type, valid_from)
         VALUES ($1, gen_random_uuid(), $2, $3, 'tenant', now())",
    )
    .bind(A.as_uuid())
    .bind(user.as_uuid())
    .bind(role.as_uuid())
    .execute(&mut db.su().await)
    .await
    .expect("penugasan");
}

/// Aturan DSD: paling banyak satu dari `roles` aktif dalam satu sesi. Belum ada aturan DSD
/// bawaan (Auditor P1, impersonasi F0-18), jadi dibuat lewat superuser.
async fn dsd(db: &Db, roles: [RoleId; 2]) -> Uuid {
    let id = Uuid::now_v7();
    let ids: Vec<Uuid> = roles.iter().map(|role| role.as_uuid()).collect();
    sqlx::query(
        "INSERT INTO sod_constraints (tenant_id, id, kind, role_ids, max_count)
         VALUES ($1, $2, 'dsd', $3, 1)",
    )
    .bind(A.as_uuid())
    .bind(id)
    .bind(ids)
    .execute(&mut db.su().await)
    .await
    .expect("dsd");
    id
}

fn principal(user: UserId, session: SessionId) -> Principal {
    Principal {
        tenant: A,
        user,
        session,
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
    }
}

fn action(key: &str) -> Action {
    permission(key).expect("izin katalog")
}

fn tenant() -> Resource {
    Resource::tenant(A)
}

fn audit(user: UserId) -> AuditEntry {
    AuditEntry::new(Actor::User(user), AuditAction::AuthSwitchRoles, None)
}

fn library() -> Arc<PolicyLibrary> {
    Arc::new(PolicyLibrary::embedded().expect("kebijakan"))
}

fn active(roles: &SessionRoles) -> Vec<(&str, bool)> {
    roles
        .roles
        .iter()
        .map(|role| (role.key.as_str(), role.active))
        .collect()
}

fn grants(perms: &EffectivePermissions, key: &str) -> bool {
    perms.grants.iter().any(|grant| grant.permission == key)
}

fn set_of(roles: &[RoleId]) -> BTreeSet<RoleId> {
    roles.iter().copied().collect()
}

#[derive(Default)]
struct MemoryCache(Mutex<Option<EffectivePermissions>>);

impl GrantCache for &MemoryCache {
    async fn get(&self, _tenant: TenantId, _session: SessionId) -> Option<EffectivePermissions> {
        self.0.lock().expect("kunci").clone()
    }

    async fn put(
        &self,
        _tenant: TenantId,
        _session: SessionId,
        permissions: &EffectivePermissions,
    ) {
        *self.0.lock().expect("kunci") = Some(permissions.clone());
    }
}

#[tokio::test]
async fn dsd_saat_login_lalu_ganti_peran_mengubah_keputusan_dan_diaudit() {
    let db = postgres().await;
    let user = add_user(&db, "guru-1", "guru").await;
    let guru = db.role("guru").await;
    let pengawas = db.role("pengawas").await;
    assign(&db, user, guru).await;
    assign(&db, user, pengawas).await;
    let rule = dsd(&db, [guru, pengawas]).await;
    let session = add_session(&db, user).await;
    let other = add_session(&db, user).await;
    let pool = db.app().await;
    let store = PgSessionRoleStore::new(pool.clone());
    let cache = MemoryCache::default();
    let authz = CedarAuthorizer::new(pool.clone(), &cache, library());
    let who = principal(user, session);

    // Junior sama banyak: urut key, Guru menang; Pengawas dilewati DSD (Q-072).
    let roles = store.resolve(A, user, session).await.expect("peran");
    assert_eq!(active(&roles), [("guru", true), ("pengawas", false)]);
    assert!(roles.role_switch_required);
    // `exams:create` (sumber daya tenant) hanya milik Guru.
    authz
        .authorize(&who, action("exams:create"), &tenant())
        .await
        .expect("izin Guru");
    let perms = authz.effective_permissions(&who).await.expect("izin");
    assert!(!grants(&perms, "administration:update"));
    let stale = cache
        .0
        .lock()
        .expect("kunci")
        .clone()
        .expect("cache terisi");
    assert_eq!(stale.session_epoch, 0);

    // Kedua peran sekaligus melanggar DSD; peran yang tidak dipegang tidak sah.
    assert_eq!(
        store
            .set(A, user, session, &set_of(&[guru, pengawas]), &audit(user))
            .await
            .expect("set"),
        SetRolesOutcome::Dsd {
            constraint_id: rule
        }
    );
    let operator = db.role("operator").await;
    assert_eq!(
        store
            .set(A, user, session, &set_of(&[operator]), &audit(user))
            .await
            .expect("set"),
        SetRolesOutcome::InvalidRole
    );
    assert_eq!(db.session_epoch(session).await, 0);

    // Sesi milik pengguna lain tidak dapat diubah.
    let stranger = add_user(&db, "guru-2", "guru").await;
    assert_eq!(
        store
            .set(A, stranger, session, &set_of(&[guru]), &audit(stranger))
            .await
            .expect("set"),
        SetRolesOutcome::SessionNotFound
    );

    let outcome = store
        .set(A, user, session, &set_of(&[pengawas]), &audit(user))
        .await
        .expect("set");
    let SetRolesOutcome::Updated(after) = outcome else {
        panic!("harus berhasil: {outcome:?}");
    };
    assert_eq!(active(&after), [("guru", false), ("pengawas", true)]);
    assert!(!after.role_switch_required);
    assert_eq!(db.session_epoch(session).await, 1);

    // Cache dengan epoch sesi lama diabaikan; keputusan mengikuti peran aktif baru.
    *cache.0.lock().expect("kunci") = Some(stale);
    assert!(
        authz
            .authorize(&who, action("exams:create"), &tenant())
            .await
            .is_err()
    );
    let fresh = authz.effective_permissions(&who).await.expect("izin");
    assert_eq!(fresh.session_epoch, 1);
    assert_eq!(fresh.roles, vec![pengawas]);
    assert!(grants(&fresh, "administration:update"));
    assert!(!grants(&fresh, "exams:create"));

    // Sesi lain pengguna yang sama tidak terpengaruh.
    let roles = store.resolve(A, user, other).await.expect("peran");
    assert_eq!(active(&roles), [("guru", true), ("pengawas", false)]);

    let (previous, current): (serde_json::Value, serde_json::Value) = sqlx::query_as(
        "SELECT details -> 'previous_roles', details -> 'roles' FROM audit_logs
          WHERE tenant_id = $1 AND action = 'auth:switch_roles'",
    )
    .bind(A.as_uuid())
    .fetch_one(&mut db.su().await)
    .await
    .expect("audit");
    assert_eq!(previous, serde_json::json!(["guru"]));
    assert_eq!(current, serde_json::json!(["pengawas"]));
}

#[tokio::test]
async fn peran_baru_otomatis_aktif_kecuali_bentrok_dsd() {
    let db = postgres().await;
    let user = add_user(&db, "guru-1", "guru").await;
    let guru = db.role("guru").await;
    let pengawas = db.role("pengawas").await;
    let operator = db.role("operator").await;
    assign(&db, user, guru).await;
    let session = add_session(&db, user).await;
    let store = PgSessionRoleStore::new(db.app().await);

    let outcome = store
        .set(A, user, session, &set_of(&[guru]), &audit(user))
        .await
        .expect("set");
    assert!(matches!(outcome, SetRolesOutcome::Updated(_)));

    // Peran yang ditugaskan setelah pilihan disimpan: aktif bila tidak bentrok (Q-074).
    assign(&db, user, operator).await;
    let roles = store.resolve(A, user, session).await.expect("peran");
    assert!(roles.roles.iter().all(|role| role.active));
    assert!(!roles.role_switch_required);

    dsd(&db, [guru, pengawas]).await;
    assign(&db, user, pengawas).await;
    let roles = store.resolve(A, user, session).await.expect("peran");
    let pengawas_row = roles
        .roles
        .iter()
        .find(|role| role.id == pengawas)
        .expect("pengawas");
    assert!(!pengawas_row.active);
    assert!(roles.role_switch_required);
}

#[tokio::test]
async fn akun_dibaca_untuk_auth_me() {
    let db = postgres().await;
    let user = add_user(&db, "guru-1", "guru").await;
    let store = PgSessionRoleStore::new(db.app().await);
    let account = store.account(A, user).await.expect("akun").expect("ada");
    assert_eq!(account.username, "guru-1");
    assert_eq!(account.role, UserRole::Guru);
    let missing = UserId::from_uuid(Uuid::now_v7());
    assert!(store.account(A, missing).await.expect("akun").is_none());
}
