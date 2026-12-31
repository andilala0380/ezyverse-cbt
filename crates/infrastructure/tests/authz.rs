//! F0-14: `CedarAuthorizer`, izin efektif, `authz_epoch`, log keputusan dan divergensi, mode
//! kebijakan, dan job `assignment_expiry` dengan PostgreSQL 18 asli lewat testcontainers (peran
//! `ezcbt_app` dengan RLS). Tenant dari seed dev; pengguna sintetis. F0-15: `RouteGuard` (Q-079).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use application::ports::audit::AuditEntry;
use application::ports::authz::{
    Action, Authorizer, AuthzEpochs, EffectivePermissions, PolicyModeStore, Principal, Resource,
    RouteGuard, SetModeOutcome,
};
use application::ports::rbac::{
    AddParentOutcome, AssignOutcome, AssignmentValidity, NewAssignment, RbacStore, RevokeOutcome,
    SetMaxOutcome,
};
use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::{PERMISSIONS, SYSTEM_ROLES, permission};
use domain::authz::constraints::AssignmentScope;
use domain::authz::policy::PolicyMode;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use infrastructure::cedar::library::{DEFAULTS_FILE, POLICY_FILES, SCHEMA_FILE};
use infrastructure::cedar::{CedarAuthorizer, GrantCache, NoGrantCache, PolicyLibrary};
use infrastructure::postgres::{PgAuthzEpochs, PgPolicyModeStore, PgRbacStore, connect_pool};
use shared::error::{AppError, DenyReason};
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

    async fn epoch(&self) -> i64 {
        sqlx::query_scalar("SELECT authz_epoch FROM tenants WHERE id = $1")
            .bind(A.as_uuid())
            .fetch_one(&mut self.su().await)
            .await
            .expect("epoch")
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(A.as_uuid())
            .fetch_one(&mut self.su().await)
            .await
            .expect("hitung")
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

async fn seed(db: &Db) {
    PgRbacStore::new(db.app().await)
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed");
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

fn tenant() -> Resource {
    Resource::tenant(A)
}

fn audit(actor: UserId) -> AuditEntry {
    AuditEntry::new(Actor::User(actor), AuditAction::AccessManage, None)
}

fn authorizer(pool: PgPool) -> CedarAuthorizer<NoGrantCache> {
    CedarAuthorizer::new(
        pool,
        NoGrantCache,
        Arc::new(PolicyLibrary::embedded().expect("kebijakan")),
    )
}

/// Penugasan dari `valid_from` (dan sampai `valid_until`) langsung lewat superuser, sehingga masa
/// berlaku di masa lalu dapat dibuat.
async fn insert_assignment(
    db: &Db,
    user: UserId,
    role: RoleId,
    valid_from: OffsetDateTime,
    valid_until: Option<OffsetDateTime>,
) {
    sqlx::query(
        "INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, valid_from, valid_until)
         VALUES ($1, gen_random_uuid(), $2, $3, 'tenant', $4, $5)",
    )
    .bind(A.as_uuid())
    .bind(user.as_uuid())
    .bind(role.as_uuid())
    .bind(valid_from)
    .bind(valid_until)
    .execute(&mut db.su().await)
    .await
    .expect("penugasan");
}

/// Ujian nyata berpaket milik `owner`: penugasan bercakupan ujian mensyaratkannya (Q-129).
async fn exam_of(db: &Db, owner: UserId) -> Uuid {
    let [subject, exam_type, package, exam] = std::array::from_fn(|_| Uuid::now_v7());
    let statements: [(&str, Vec<Uuid>); 4] = [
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
            vec![package, subject, exam_type, owner.as_uuid()],
        ),
        (
            "INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id,
                                duration_minutes, kkm, token, created_by)
             VALUES ($1, $2, 'PSAT', $3, $4, $5, 90, 75, '123456', $6)",
            vec![exam, subject, exam_type, package, owner.as_uuid()],
        ),
    ];
    let mut su = db.su().await;
    for (sql, ids) in statements {
        let mut query = sqlx::query(sql).bind(A.as_uuid());
        for id in ids {
            query = query.bind(id);
        }
        query.execute(&mut su).await.expect("ujian");
    }
    exam
}

#[tokio::test]
async fn izin_efektif_membawa_cakupan_dan_cabang_peran() {
    let db = postgres().await;
    let guru = add_user(&db, "guru-1", "guru").await;
    let koordinator = add_user(&db, "koord-1", "koordinator_kurikulum").await;
    let operator = add_user(&db, "operator-1", "operator").await;
    seed(&db).await;
    let exam = exam_of(&db, koordinator).await;
    let pengawas = db.role("pengawas").await;
    let assigned = PgRbacStore::new(db.app().await)
        .assign_role(
            A,
            &NewAssignment {
                id: RoleAssignmentId::from_uuid(Uuid::now_v7()),
                user_id: guru,
                role_id: pengawas,
                scope: AssignmentScope::Exam { exam_id: exam },
                validity: AssignmentValidity::new(OffsetDateTime::now_utc(), None)
                    .expect("masa berlaku"),
                granted_by: None,
            },
            &audit(operator),
        )
        .await
        .expect("assign");
    assert_eq!(assigned, AssignOutcome::Assigned);

    let authz = authorizer(db.app().await);
    let of = |user| {
        let authz = &authz;
        async move {
            authz
                .effective_permissions(&principal(user))
                .await
                .expect("izin efektif")
        }
    };

    let guru_perms = of(guru).await;
    assert_eq!(guru_perms.epoch, db.epoch().await);
    assert_eq!(guru_perms.roles.len(), 2);
    assert!(
        guru_perms
            .grants
            .iter()
            .all(|grant| !grant.via_admin_branch && !grant.via_curriculum_branch)
    );
    let monitor: Vec<_> = guru_perms
        .grants
        .iter()
        .filter(|grant| grant.role == pengawas && grant.permission == "exams:monitor")
        .collect();
    assert_eq!(monitor.len(), 1);
    assert_eq!(monitor[0].scope, AssignmentScope::Exam { exam_id: exam });

    let koordinator_perms = of(koordinator).await;
    assert!(
        koordinator_perms
            .grants
            .iter()
            .all(|grant| grant.via_curriculum_branch && !grant.via_admin_branch)
    );

    let operator_perms = of(operator).await;
    assert!(!operator_perms.grants.is_empty());
    assert!(
        operator_perms
            .grants
            .iter()
            .all(|grant| grant.via_curriculum_branch && grant.via_admin_branch)
    );
}

#[tokio::test]
async fn penugasan_kedaluwarsa_dan_belum_mulai_tidak_berlaku() {
    let db = postgres().await;
    let guru = add_user(&db, "guru-1", "guru").await;
    seed(&db).await;
    let proktor = db.role("proktor").await;
    let pengawas = db.role("pengawas").await;
    let now = OffsetDateTime::now_utc();
    insert_assignment(
        &db,
        guru,
        proktor,
        now - Duration::hours(2),
        Some(now - Duration::hours(1)),
    )
    .await;
    let starts = now + Duration::hours(1);
    insert_assignment(&db, guru, pengawas, starts, None).await;

    let perms = authorizer(db.app().await)
        .effective_permissions(&principal(guru))
        .await
        .expect("izin efektif");
    assert_eq!(perms.roles, [db.role("guru").await]);
    assert!(
        perms
            .grants
            .iter()
            .all(|grant| grant.role != proktor && grant.role != pengawas)
    );
    // Batas berikutnya = mulainya penugasan Pengawas; cache tidak boleh dipakai sesudahnya.
    let until = perms.valid_until.expect("batas");
    assert!((until - starts).abs() < Duration::milliseconds(1));
}

#[tokio::test]
async fn setiap_mutasi_rbac_menaikkan_authz_epoch() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let guru = add_user(&db, "guru-1", "guru").await;
    let before_seed = db.epoch().await;
    seed(&db).await;
    let mut epoch = db.epoch().await;
    assert_eq!(epoch, before_seed + 1);
    let store = PgRbacStore::new(db.app().await);

    // Seed ulang tanpa perubahan tidak menaikkan epoch.
    store
        .seed_system_roles(A, SYSTEM_ROLES, Actor::System)
        .await
        .expect("seed ulang");
    assert_eq!(db.epoch().await, epoch);

    let pengawas = db.role("pengawas").await;
    let id = RoleAssignmentId::from_uuid(Uuid::now_v7());
    let new = NewAssignment {
        id,
        user_id: guru,
        role_id: pengawas,
        scope: AssignmentScope::Tenant,
        validity: AssignmentValidity::new(OffsetDateTime::now_utc(), None).expect("masa berlaku"),
        granted_by: Some(admin),
    };
    let outcome = store
        .assign_role(A, &new, &audit(admin))
        .await
        .expect("assign");
    assert_eq!(outcome, AssignOutcome::Assigned);
    epoch += 1;
    assert_eq!(db.epoch().await, epoch);

    // Penolakan tidak menaikkan epoch.
    let missing = NewAssignment {
        id: RoleAssignmentId::from_uuid(Uuid::now_v7()),
        role_id: RoleId::from_uuid(Uuid::now_v7()),
        ..new
    };
    let outcome = store
        .assign_role(A, &missing, &audit(admin))
        .await
        .expect("assign");
    assert_eq!(outcome, AssignOutcome::RoleNotFound);
    assert_eq!(db.epoch().await, epoch);

    let outcome = store
        .revoke_role(A, id, &audit(admin))
        .await
        .expect("revoke");
    assert_eq!(outcome, RevokeOutcome::Revoked);
    epoch += 1;
    assert_eq!(db.epoch().await, epoch);

    let outcome = store
        .set_role_max_active(A, pengawas, NonZeroU32::new(9), &audit(admin))
        .await
        .expect("max");
    assert_eq!(outcome, SetMaxOutcome::Updated);
    epoch += 1;
    assert_eq!(db.epoch().await, epoch);

    // Proktor ⊇ Pengawas sudah ada di hierarki sistem: tidak ada perubahan, epoch tetap.
    let proktor = db.role("proktor").await;
    let outcome = store
        .add_role_parent(A, proktor, pengawas, &audit(admin))
        .await
        .expect("induk");
    assert_eq!(outcome, AddParentOutcome::AlreadyExists);
    assert_eq!(db.epoch().await, epoch);

    let guru_role = db.role("guru").await;
    let outcome = store
        .add_role_parent(A, guru_role, pengawas, &audit(admin))
        .await
        .expect("induk");
    assert_eq!(outcome, AddParentOutcome::Added);
    epoch += 1;
    assert_eq!(db.epoch().await, epoch);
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
async fn cache_hanya_dipakai_pada_epoch_yang_sama_dan_sebelum_batas() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let guru = add_user(&db, "guru-1", "guru").await;
    seed(&db).await;
    let pool = db.app().await;
    let library = Arc::new(PolicyLibrary::embedded().expect("kebijakan"));
    let cache = MemoryCache::default();
    let authz = CedarAuthorizer::new(pool.clone(), &cache, Arc::clone(&library));
    let who = principal(guru);
    let manage = action("users:manage");

    // Izin Admin Sekolah yang ditaruh di cache sesi Guru: dipakai bila epoch sama, sehingga
    // terbukti bahwa cache dibaca.
    let admin_perms = authz
        .effective_permissions(&principal(admin))
        .await
        .expect("izin admin");
    assert!(
        admin_perms
            .grants
            .iter()
            .any(|grant| grant.permission == "users:manage")
    );
    *cache.0.lock().expect("kunci") = Some(admin_perms.clone());
    authz
        .authorize(&who, manage, &tenant())
        .await
        .expect("cache pada epoch sama dipakai");

    // Batas masa berlaku lewat: cache diabaikan dan izin dihitung ulang.
    *cache.0.lock().expect("kunci") = Some(EffectivePermissions {
        valid_until: Some(OffsetDateTime::now_utc() - Duration::seconds(1)),
        ..admin_perms.clone()
    });
    assert!(authz.authorize(&who, manage, &tenant()).await.is_err());

    // Epoch naik (mutasi RBAC): cache epoch lama diabaikan.
    *cache.0.lock().expect("kunci") = Some(admin_perms);
    let pengawas = db.role("pengawas").await;
    PgRbacStore::new(pool)
        .set_role_max_active(A, pengawas, NonZeroU32::new(3), &audit(admin))
        .await
        .expect("max");
    assert!(authz.authorize(&who, manage, &tenant()).await.is_err());
    let stored = cache.0.lock().expect("kunci").clone().expect("isi cache");
    assert_eq!(stored.epoch, db.epoch().await);
    assert!(
        stored
            .grants
            .iter()
            .all(|grant| grant.permission != "users:manage")
    );
}

#[tokio::test]
async fn log_keputusan_untuk_tolak_dan_izin_sensitif() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let guru = add_user(&db, "guru-1", "guru").await;
    seed(&db).await;
    let authz = authorizer(db.app().await);

    // Izin normal yang diizinkan tidak dicatat.
    authz
        .authorize(&principal(admin), action("users:view"), &tenant())
        .await
        .expect("users:view");
    assert_eq!(
        db.count("SELECT count(*) FROM authz_decision_logs WHERE tenant_id = $1")
            .await,
        0
    );

    // Izin terkunci yang diizinkan dicatat.
    authz
        .authorize(&principal(admin), action("access:manage"), &tenant())
        .await
        .expect("access:manage");
    // Penolakan RBAC dicatat tanpa kebijakan penentu.
    let denied = authz
        .authorize(&principal(guru), action("users:manage"), &tenant())
        .await
        .expect_err("guru tanpa users:manage");
    match denied {
        AppError::Forbidden { reason, details } => {
            assert_eq!(reason, DenyReason::Forbidden);
            assert_eq!(details["permission"], "users:manage");
            assert!(details.get("policy_id").is_none());
        }
        other => panic!("{other:?}"),
    }

    /// Pengguna, action, keputusan, rbac_granted, kebijakan penentu, mode, jumlah peran aktif.
    type LogRow = (Uuid, String, String, bool, Vec<String>, String, i32);
    let rows: Vec<LogRow> = sqlx::query_as(
        "SELECT user_id, action, decision, rbac_granted, policy_ids, mode,
                cardinality(active_role_ids)
           FROM authz_decision_logs WHERE tenant_id = $1 ORDER BY created_at, action",
    )
    .bind(A.as_uuid())
    .fetch_all(&mut db.su().await)
    .await
    .expect("log");
    assert_eq!(
        rows,
        [
            (
                admin.as_uuid(),
                "access:manage".to_owned(),
                "allow".to_owned(),
                true,
                vec!["BASE".to_owned()],
                "enforce".to_owned(),
                1
            ),
            (
                guru.as_uuid(),
                "users:manage".to_owned(),
                "deny".to_owned(),
                false,
                vec![],
                "enforce".to_owned(),
                1
            ),
        ]
    );
}

#[tokio::test]
async fn pemeriksaan_rute_lolos_pada_cakupan_apa_pun_dan_mencatat_penolakan() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    let guru = add_user(&db, "guru-1", "guru").await;
    seed(&db).await;
    // Guru menjadi pengawas satu ujian saja: `exams:monitor` hanya bercakupan ujian.
    let pengawas = db.role("pengawas").await;
    sqlx::query(
        "INSERT INTO user_role_assignments
             (tenant_id, id, user_id, role_id, scope_type, exam_id, valid_from)
         VALUES ($1, gen_random_uuid(), $2, $3, 'exam', $4, now())",
    )
    .bind(A.as_uuid())
    .bind(guru.as_uuid())
    .bind(pengawas.as_uuid())
    .bind(Uuid::now_v7())
    .execute(&mut db.su().await)
    .await
    .expect("penugasan ujian");
    let authz = authorizer(db.app().await);

    authz
        .permit_route(&principal(admin), action("access:review"))
        .await
        .expect("admin punya access:review");
    authz
        .permit_route(&principal(guru), action("exams:monitor"))
        .await
        .expect("grant bercakupan ujian cukup di tingkat rute");
    assert_eq!(
        db.count("SELECT count(*) FROM authz_decision_logs WHERE tenant_id = $1")
            .await,
        0,
        "rute yang lolos tidak dicatat"
    );

    let guru_principal = principal(guru);
    let denied = authz
        .permit_route(&guru_principal, action("access:review"))
        .await
        .expect_err("guru tanpa access:review");
    match denied {
        AppError::Forbidden { reason, details } => {
            assert_eq!(reason, DenyReason::Forbidden);
            assert_eq!(
                details,
                serde_json::json!({ "permission": "access:review" })
            );
        }
        other => panic!("{other:?}"),
    }

    /// Pengguna, sesi, action, jenis dan ID sumber daya, keputusan, rbac_granted, kebijakan, mode,
    /// jumlah peran aktif.
    type LogRow = (
        Uuid,
        Uuid,
        String,
        String,
        Option<String>,
        String,
        bool,
        Vec<String>,
        String,
        i32,
    );
    let rows: Vec<LogRow> = sqlx::query_as(
        "SELECT user_id, session_id, action, resource_type, resource_id, decision, rbac_granted,
                policy_ids, mode, cardinality(active_role_ids)
           FROM authz_decision_logs WHERE tenant_id = $1",
    )
    .bind(A.as_uuid())
    .fetch_all(&mut db.su().await)
    .await
    .expect("log");
    assert_eq!(
        rows,
        [(
            guru.as_uuid(),
            guru_principal.session.as_uuid(),
            "access:review".to_owned(),
            "Tenant".to_owned(),
            None,
            "deny".to_owned(),
            false,
            vec![],
            "enforce".to_owned(),
            2
        )]
    );
}

#[tokio::test]
async fn tenant_ditangguhkan_menolak_tulis_dengan_tenant_suspended() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    seed(&db).await;
    db.exec(
        "UPDATE tenants SET status = 'suspended'
          WHERE id = '0193a000-0000-7000-8000-00000000a001'",
    )
    .await;
    let authz = authorizer(db.app().await);
    let who = principal(admin);

    authz
        .authorize(&who, action("users:view"), &tenant())
        .await
        .expect("baca tetap diizinkan");
    let error = authz
        .authorize(&who, action("users:manage"), &tenant())
        .await
        .expect_err("tulis ditolak");
    assert!(matches!(
        error,
        AppError::Forbidden {
            reason: DenyReason::TenantSuspended,
            ..
        }
    ));
    let policies: Vec<String> = sqlx::query_scalar(
        "SELECT unnest(policy_ids) FROM authz_decision_logs
          WHERE tenant_id = $1 AND decision = 'deny'",
    )
    .bind(A.as_uuid())
    .fetch_all(&mut db.su().await)
    .await
    .expect("log");
    assert_eq!(policies, ["ABAC-03"]);
}

#[tokio::test]
async fn sumber_daya_tenant_lain_ditolak_abac_01() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    seed(&db).await;
    let other = Resource::tenant(TenantId::from_uuid(Uuid::now_v7()));
    let error = authorizer(db.app().await)
        .authorize(&principal(admin), action("users:view"), &other)
        .await
        .expect_err("tenant lain");
    match error {
        AppError::Forbidden { reason, details } => {
            assert_eq!(reason, DenyReason::Forbidden);
            assert_eq!(details["policy_id"], "ABAC-01");
        }
        other => panic!("{other:?}"),
    }
}

/// Pustaka tertanam ditambah `TEST-SHADOW` (bawaan `shadow`) yang menolak semua yang diberi RBAC.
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
async fn mode_shadow_mencatat_divergensi_dan_perubahan_mode_berlaku_lewat_epoch() {
    let db = postgres().await;
    let admin = add_user(&db, "admin-1", "admin_sekolah").await;
    seed(&db).await;
    let pool = db.app().await;
    let library = library_with_shadow_policy();
    let authz = CedarAuthorizer::new(pool.clone(), NoGrantCache, Arc::clone(&library));
    let who = principal(admin);

    authz
        .authorize(&who, action("users:view"), &tenant())
        .await
        .expect("shadow tidak memengaruhi keputusan");
    let divergence: (String, String, String, Vec<String>) = sqlx::query_as(
        "SELECT action, enforce_decision, shadow_decision, policy_ids
           FROM authz_divergences WHERE tenant_id = $1",
    )
    .bind(A.as_uuid())
    .fetch_one(&mut db.su().await)
    .await
    .expect("divergensi");
    assert_eq!(
        divergence,
        (
            "users:view".to_owned(),
            "allow".to_owned(),
            "deny".to_owned(),
            vec!["TEST-SHADOW".to_owned()]
        )
    );

    let store = PgPolicyModeStore::new(pool, library);
    let set = |mode| {
        let store = &store;
        async move {
            store
                .set_mode(A, "TEST-SHADOW", mode, &audit(admin))
                .await
                .expect("set_mode")
        }
    };
    let epoch = db.epoch().await;
    assert_eq!(set(PolicyMode::Enforce).await, SetModeOutcome::Updated);
    assert_eq!(db.epoch().await, epoch + 1);
    assert_eq!(set(PolicyMode::Enforce).await, SetModeOutcome::Unchanged);
    assert_eq!(db.epoch().await, epoch + 1);
    assert_eq!(
        store
            .set_mode(A, "ABAC-99", PolicyMode::Off, &audit(admin))
            .await
            .expect("set_mode"),
        SetModeOutcome::UnknownPolicy
    );

    // PolicySet disusun ulang karena epoch berubah: TEST-SHADOW kini enforce.
    let error = authz
        .authorize(&who, action("users:view"), &tenant())
        .await
        .expect_err("enforce");
    match error {
        AppError::Forbidden { details, .. } => assert_eq!(details["policy_id"], "TEST-SHADOW"),
        other => panic!("{other:?}"),
    }

    let row: (String, i32) = sqlx::query_as(
        "SELECT mode, version FROM authz_policies WHERE tenant_id = $1 AND policy_id = 'TEST-SHADOW'",
    )
    .bind(A.as_uuid())
    .fetch_one(&mut db.su().await)
    .await
    .expect("mode");
    assert_eq!(row, ("enforce".to_owned(), 1));
    let previous: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT details -> 'previous_mode' FROM audit_logs
          WHERE tenant_id = $1 AND action = 'access:manage' AND actor_kind = 'user'",
    )
    .bind(A.as_uuid())
    .fetch_one(&mut db.su().await)
    .await
    .expect("audit");
    assert_eq!(previous, Some(serde_json::Value::Null));
}

#[tokio::test]
async fn assignment_expiry_menaikkan_epoch_hanya_bila_ada_batas_terlewati() {
    let db = postgres().await;
    let guru = add_user(&db, "guru-1", "guru").await;
    seed(&db).await;
    let epochs = PgAuthzEpochs::new(db.app().await);
    assert!(epochs.tenants().await.expect("tenant").contains(&A));

    // Penugasan seed mulai sebelum `now`.
    let now = OffsetDateTime::now_utc();
    let epoch = db.epoch().await;
    assert!(
        !epochs
            .bump_if_assignments_changed(A, now)
            .await
            .expect("periksa")
    );
    assert_eq!(db.epoch().await, epoch);

    let proktor = db.role("proktor").await;
    insert_assignment(
        &db,
        guru,
        proktor,
        now - Duration::hours(1),
        Some(now - Duration::minutes(1)),
    )
    .await;
    assert!(
        epochs
            .bump_if_assignments_changed(A, now - Duration::minutes(10))
            .await
            .expect("periksa")
    );
    assert_eq!(db.epoch().await, epoch + 1);
    // Batas sebelum `since` tidak dihitung lagi.
    assert!(
        !epochs
            .bump_if_assignments_changed(A, now)
            .await
            .expect("periksa")
    );
}

#[tokio::test]
async fn ezcbt_app_hanya_menaikkan_epoch_lewat_fungsi() {
    let db = postgres().await;
    let mut app = PgConnection::connect(&db.url("ezcbt_app"))
        .await
        .expect("koneksi app");
    let update = sqlx::query("UPDATE tenants SET authz_epoch = authz_epoch + 1")
        .execute(&mut app)
        .await
        .expect_err("UPDATE tenants ditolak");
    assert_eq!(
        update.as_database_error().and_then(|e| e.code()).as_deref(),
        Some("42501")
    );
    // Tanpa konteks tenant fungsi menolak.
    sqlx::query("SELECT bump_authz_epoch()")
        .execute(&mut app)
        .await
        .expect_err("tanpa app.tenant_id");
    let epoch = db.epoch().await;
    let mut tx = app.begin().await.expect("tx");
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(A.to_string())
        .execute(&mut *tx)
        .await
        .expect("konteks");
    let bumped: i64 = sqlx::query_scalar("SELECT bump_authz_epoch()")
        .fetch_one(&mut *tx)
        .await
        .expect("bump");
    tx.commit().await.expect("commit");
    assert_eq!(bumped, epoch + 1);
    assert_eq!(db.epoch().await, epoch + 1);
}

/// Latensi keputusan tanpa I/O (BE V-06: p99 pembangunan request + evaluasi < 1 ms dengan PolicySet
/// bawaan). Hanya bermakna di build rilis:
/// `cargo test --release -p infrastructure --test authz -- --ignored`.
#[test]
#[ignore = "pengukuran kinerja; jalankan manual dengan --release"]
fn evaluasi_kebijakan_p99_di_bawah_1_ms() {
    use application::ports::authz::{ExamRef, Target};
    use domain::authz::assignment_window::{AssignmentLimits, SessionWindow};
    use infrastructure::cedar::decision::{DecisionInput, Environment, ProctoredExam, evaluate};

    let library = PolicyLibrary::embedded().expect("kebijakan");
    let policies = library.compose(&HashMap::new()).expect("susun");
    let engine = cedar_policy::Authorizer::new();
    let who = principal(UserId::from_uuid(Uuid::now_v7()));
    let permissions = EffectivePermissions {
        epoch: 1,
        session_epoch: 0,
        roles: vec![RoleId::from_uuid(Uuid::now_v7())],
        grants: PERMISSIONS
            .iter()
            .map(|def| application::ports::authz::Grant {
                permission: def.key.to_owned(),
                role: RoleId::from_uuid(Uuid::nil()),
                scope: AssignmentScope::Tenant,
                via_admin_branch: false,
                via_curriculum_branch: false,
            })
            .collect(),
        valid_until: None,
    };
    let resource = Resource {
        tenant: A,
        target: Target::Exam(ExamRef {
            id: Uuid::now_v7(),
            owner: who.user,
            status: "uji".to_owned(),
            class_id: None,
            subject_id: None,
        }),
    };
    let now = OffsetDateTime::now_utc();
    let environment = Environment {
        tenant_status: "active".to_owned(),
        proctor_scope: "all_exams".to_owned(),
        assignment_limits: AssignmentLimits {
            before: Duration::minutes(30),
            after: Duration::minutes(60),
        },
        now,
        proctored: Some(ProctoredExam {
            windows: vec![SessionWindow {
                session_slot_id: Uuid::now_v7(),
                starts_at: now,
                ends_at: now + Duration::minutes(90),
            }],
            package_owner: None,
        }),
    };
    let input = DecisionInput {
        principal: &who,
        permissions: &permissions,
        action: action("exams:monitor"),
        resource: &resource,
        environment: &environment,
    };
    let mut samples: Vec<std::time::Duration> = (0..10_000)
        .map(|_| {
            let start = std::time::Instant::now();
            let evaluation = evaluate(&engine, &policies, &input);
            let elapsed = start.elapsed();
            assert!(evaluation.enforce.allowed);
            elapsed
        })
        .collect();
    samples.sort();
    let p99 = samples[samples.len() * 99 / 100];
    assert!(p99 < std::time::Duration::from_millis(1), "p99 {p99:?}");
}
