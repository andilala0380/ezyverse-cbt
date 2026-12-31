//! F0-05: skema platform (migrasi 0002) dan `PgTenantRegistry`, dengan PostgreSQL 18 asli
//! lewat testcontainers (butuh Docker). Data dan password sintetis.

use application::ports::platform::{NewTenant, RegistryError, TenantRegistry, UniqueField};
use domain::tenant::{
    EducationLevel, Npsn, PlanId, TenantId, TenantSlug, TenantStatus, TenantTimezone,
};
use infrastructure::postgres::platform::PgTenantRegistry;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const BOOTSTRAP_SQL: &str = include_str!("../../migrator/sql/bootstrap.sql");
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
const LOGIN_ROLES: [&str; 4] = [
    "ezcbt_migrator",
    "ezcbt_app",
    "ezcbt_platform",
    "ezcbt_worker",
];
const STARTER: PlanId = PlanId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_000000000001));

struct Db {
    _container: ContainerAsync<GenericImage>,
    base: String,
}

impl Db {
    fn url(&self, user: &str) -> String {
        format!("postgres://{user}:uji-{user}@{}/ezcbt", self.base)
    }

    async fn connect(&self, user: &str) -> PgConnection {
        PgConnection::connect(&self.url(user))
            .await
            .expect("koneksi")
    }

    async fn pool(&self, user: &str) -> PgPool {
        PgPoolOptions::new()
            .max_connections(2)
            .connect(&self.url(user))
            .await
            .expect("pool")
    }

    async fn registry(&self) -> PgTenantRegistry {
        PgTenantRegistry::new(self.pool("ezcbt_platform").await)
    }
}

async fn setup() -> Db {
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

    let mut su = db.connect("postgres").await;
    sqlx::raw_sql(BOOTSTRAP_SQL)
        .execute(&mut su)
        .await
        .expect("bootstrap");
    for role in LOGIN_ROLES {
        // Nama role konstanta di atas, password sintetis: aman dirangkai.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER ROLE {role} PASSWORD 'uji-{role}'"
        )))
        .execute(&mut su)
        .await
        .expect("password");
    }
    MIGRATOR
        .run(&db.pool("ezcbt_migrator").await)
        .await
        .expect("migrasi");
    db
}

fn new_tenant(slug: &str, npsn: &str) -> NewTenant {
    NewTenant {
        id: TenantId::from_uuid(Uuid::now_v7()),
        slug: TenantSlug::parse(slug).expect("slug"),
        npsn: Npsn::parse(npsn).expect("npsn"),
        name: format!("Sekolah Uji {slug}"),
        timezone: TenantTimezone::Wib,
        education_level: EducationLevel::Sma,
        plan_id: STARTER,
        organization_id: None,
        dek_wrapped: vec![0; 60], // DEK tiruan (Q-023)
        dek_kek_version: 0,
        default_host: format!("{slug}.goschool.id"),
    }
}

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned())
}

#[tokio::test]
async fn paket_bawaan_sesuai_prd() {
    let db = setup().await;
    let plans = db.registry().await.list_plans().await.expect("paket");
    let summary: Vec<_> = plans
        .iter()
        .map(|p| {
            (
                p.code.as_str(),
                p.concurrent_participant_pct,
                p.storage_bytes,
                p.ai_platform_quota_monthly,
                p.custom_domain_allowed,
                p.dedicated_db_allowed,
            )
        })
        .collect();
    let gib = 1024_i64.pow(3);
    assert_eq!(
        summary,
        vec![
            ("enterprise", None, None, None, true, true),
            ("pro", Some(100), Some(50 * gib), Some(10_000), true, false),
            (
                "starter",
                Some(60),
                Some(10 * gib),
                Some(2_000),
                false,
                false
            ),
        ]
    );
}

#[tokio::test]
async fn buat_dan_ambil_tenant() {
    let db = setup().await;
    let registry = db.registry().await;
    let new = new_tenant("sekolah-a", "T0000001");
    let created = registry.create_tenant(new.clone()).await.expect("buat");
    assert_eq!(created.status, TenantStatus::Trial);
    assert_eq!(created.authz_epoch, 0);
    assert_eq!(created.slug, new.slug);

    let loaded = registry.get_tenant(new.id).await.expect("ambil");
    assert_eq!(loaded, Some(created));
    assert_eq!(
        registry
            .get_tenant(TenantId::from_uuid(Uuid::now_v7()))
            .await
            .expect("ambil"),
        None
    );

    let mut su = db.connect("postgres").await;
    let domain: (String, Uuid) = sqlx::query_as(
        "SELECT kind, tenant_id FROM tenant_domains WHERE host = 'sekolah-a.goschool.id'",
    )
    .fetch_one(&mut su)
    .await
    .expect("subdomain bawaan");
    assert_eq!(domain, ("subdomain".to_owned(), new.id.as_uuid()));
}

#[tokio::test]
async fn nilai_unik_ditolak_dan_tidak_meninggalkan_sisa() {
    let db = setup().await;
    let registry = db.registry().await;
    registry
        .create_tenant(new_tenant("sekolah-a", "T0000001"))
        .await
        .expect("buat");

    let cases = [
        (new_tenant("sekolah-b", "T0000001"), UniqueField::Npsn),
        (new_tenant("sekolah-a", "T0000002"), UniqueField::Slug),
        (
            NewTenant {
                default_host: "sekolah-a.goschool.id".to_owned(),
                ..new_tenant("sekolah-c", "T0000003")
            },
            UniqueField::Host,
        ),
    ];
    for (tenant, field) in cases {
        let id = tenant.id;
        match registry.create_tenant(tenant).await {
            Err(RegistryError::Duplicate(f)) => assert_eq!(f, field),
            other => panic!("diharapkan Duplicate({field:?}), didapat {other:?}"),
        }
        // Transaksi dibatalkan: tenant tanpa domain tidak tertinggal.
        assert_eq!(registry.get_tenant(id).await.expect("ambil"), None);
    }
}

#[tokio::test]
async fn check_constraint_menolak_nilai_tidak_sah() {
    let db = setup().await;
    let registry = db.registry().await;
    let tenant = registry
        .create_tenant(new_tenant("sekolah-a", "T0000001"))
        .await
        .expect("buat");
    let mut platform = db.connect("ezcbt_platform").await;
    let id = tenant.id.as_uuid();

    let updates = [
        "UPDATE tenants SET status = 'aktif' WHERE id = $1",
        "UPDATE tenants SET timezone = 'Asia/Singapore' WHERE id = $1",
        "UPDATE tenants SET education_level = 'SMA' WHERE id = $1",
        "UPDATE tenants SET npsn = '1234567' WHERE id = $1",
        "UPDATE tenants SET slug = 'Sekolah-A' WHERE id = $1",
        "UPDATE tenants SET external_refs = '[]' WHERE id = $1",
        "UPDATE tenant_domains SET host = 'Sekolah-A.goschool.id' WHERE tenant_id = $1",
    ];
    for sql in updates {
        let err = sqlx::query(sql)
            .bind(id)
            .execute(&mut platform)
            .await
            .expect_err(sql);
        assert_eq!(sqlstate(&err).as_deref(), Some("23514"), "{sql}: {err}");
    }
}

#[tokio::test]
async fn tenant_settings_bawaan_dan_rls() {
    let db = setup().await;
    let registry = db.registry().await;
    let a = registry
        .create_tenant(new_tenant("sekolah-a", "T0000001"))
        .await
        .expect("buat a")
        .id
        .as_uuid();
    let b = registry
        .create_tenant(new_tenant("sekolah-b", "T0000002"))
        .await
        .expect("buat b")
        .id
        .as_uuid();

    let mut app = db.connect("ezcbt_app").await;
    // Baris dibuat dalam konteks tenant masing-masing (seperti provisioning F0-18).
    for id in [a, b] {
        let mut tx = app.begin().await.expect("tx");
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(id.to_string())
            .execute(&mut *tx)
            .await
            .expect("konteks");
        sqlx::query("INSERT INTO tenant_settings (tenant_id) VALUES ($1)")
            .bind(id)
            .execute(&mut *tx)
            .await
            .expect("pengaturan");
        tx.commit().await.expect("commit");
    }

    // Tanpa konteks: nol baris.
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tenant_settings")
        .fetch_one(&mut app)
        .await
        .expect("hitung");
    assert_eq!(count, 0);

    let mut tx = app.begin().await.expect("tx");
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(a.to_string())
        .execute(&mut *tx)
        .await
        .expect("konteks");
    #[derive(Debug, PartialEq, sqlx::FromRow)]
    struct Settings {
        tenant_id: Uuid,
        strike_limit: i16,
        answer_grace_minutes: i16,
        auto_submit_expired: bool,
        proctor_scope: String,
        proctor_assignment_before_minutes: i16,
        proctor_assignment_after_minutes: i16,
        mfa_max_age_minutes: i16,
        religions: Vec<String>,
        default_kkm: i16,
        grade_levels: Option<Vec<i16>>,
        ui_language: String,
        ai_provider: Option<String>,
        accent_color: Option<String>,
        version: i64,
    }
    let rows: Vec<Settings> = sqlx::query_as(
        "SELECT tenant_id, strike_limit, answer_grace_minutes, auto_submit_expired, proctor_scope,
                proctor_assignment_before_minutes, proctor_assignment_after_minutes,
                mfa_max_age_minutes, religions, default_kkm, grade_levels, ui_language,
                ai_provider, accent_color, version
         FROM tenant_settings",
    )
    .fetch_all(&mut *tx)
    .await
    .expect("baca");
    let expected = Settings {
        tenant_id: a,
        strike_limit: 5,
        answer_grace_minutes: 5,
        auto_submit_expired: false,
        proctor_scope: "all_exams".to_owned(),
        proctor_assignment_before_minutes: 30,
        proctor_assignment_after_minutes: 60,
        mfa_max_age_minutes: 15,
        religions: ["Islam", "Kristen", "Katolik", "Hindu", "Buddha", "Konghucu"]
            .map(String::from)
            .to_vec(),
        default_kkm: 75,
        grade_levels: None,
        ui_language: "id".to_owned(),
        ai_provider: None,
        accent_color: None,
        version: 0,
    };
    assert_eq!(
        rows,
        vec![expected],
        "hanya baris tenant A, dengan semua bawaan PRD 4.6"
    );

    // Menulis baris tenant B dari konteks A ditolak RLS.
    let err = sqlx::query("UPDATE tenant_settings SET strike_limit = 9 WHERE tenant_id = $1")
        .bind(b)
        .execute(&mut *tx)
        .await
        .expect("update tanpa galat, nol baris");
    assert_eq!(err.rows_affected(), 0);
    let err = sqlx::query("INSERT INTO tenant_settings (tenant_id) VALUES ($1)")
        .bind(Uuid::now_v7())
        .execute(&mut *tx)
        .await
        .expect_err("WITH CHECK");
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"), "{err}");
}

#[tokio::test]
async fn hak_akses_per_role() {
    let db = setup().await;
    let allowed = |role: &'static str, sql: &'static str| (role, sql, true);
    let denied = |role: &'static str, sql: &'static str| (role, sql, false);
    let cases = [
        allowed("ezcbt_app", "SELECT count(*) FROM tenants"),
        allowed("ezcbt_app", "SELECT count(*) FROM tenant_domains"),
        allowed("ezcbt_app", "SELECT count(*) FROM plans"),
        denied("ezcbt_app", "SELECT count(*) FROM organizations"),
        denied("ezcbt_app", "UPDATE plans SET name = name"),
        denied("ezcbt_app", "DELETE FROM tenant_settings"),
        allowed("ezcbt_platform", "SELECT count(*) FROM organizations"),
        denied("ezcbt_platform", "SELECT count(*) FROM tenant_settings"),
        // Provisioning yang gagal menghapus tenant dan domainnya lagi (Q-102).
        allowed("ezcbt_platform", "DELETE FROM tenants WHERE false"),
        allowed("ezcbt_platform", "DELETE FROM tenant_domains WHERE false"),
        allowed("ezcbt_platform", "SELECT count(*) FROM platform_users"),
        allowed("ezcbt_platform", "SELECT count(*) FROM platform_sessions"),
        denied("ezcbt_platform", "DELETE FROM platform_users"),
        denied("ezcbt_platform", "DELETE FROM impersonation_sessions"),
        denied(
            "ezcbt_platform",
            "UPDATE impersonation_sessions SET reason = reason",
        ),
        denied("ezcbt_app", "SELECT count(*) FROM platform_users"),
        denied("ezcbt_app", "SELECT count(*) FROM impersonation_sessions"),
        denied("ezcbt_worker", "SELECT count(*) FROM tenants"),
        denied("ezcbt_worker", "SELECT count(*) FROM plans"),
        denied("ezcbt_worker", "SELECT count(*) FROM tenant_settings"),
    ];
    for (role, sql, ok) in cases {
        let mut conn = db.connect(role).await;
        let result = sqlx::query(sql).execute(&mut conn).await;
        match (ok, result) {
            (true, Ok(_)) => {}
            (false, Err(err)) => {
                assert_eq!(
                    sqlstate(&err).as_deref(),
                    Some("42501"),
                    "{role}: {sql}: {err}"
                )
            }
            (ok, result) => panic!("{role}: {sql}: diharapkan izin={ok}, didapat {result:?}"),
        }
    }

    // INSERT ke tenants oleh ezcbt_app ditolak.
    let mut app = db.connect("ezcbt_app").await;
    let err = sqlx::query(
        "INSERT INTO tenants (id, slug, npsn, name, timezone, education_level, plan_id,
                              dek_wrapped, dek_kek_version)
         VALUES ($1, 'x', 'T0000009', 'X', 'Asia/Jakarta', 'sd', $2, '\\x00', 0)",
    )
    .bind(Uuid::now_v7())
    .bind(STARTER.as_uuid())
    .execute(&mut app)
    .await
    .expect_err("ditolak");
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"), "{err}");
}

#[tokio::test]
async fn seed_dev_aman_diulang() {
    const SEED: &str = include_str!("../../../dev/seed/001-tenants.sql");
    let db = setup().await;
    let mut su = db.connect("postgres").await;
    for _ in 0..2 {
        sqlx::raw_sql(SEED).execute(&mut su).await.expect("seed");
    }
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM tenants), (SELECT count(*) FROM tenant_domains),
                (SELECT count(*) FROM tenant_settings)",
    )
    .fetch_one(&mut su)
    .await
    .expect("hitung");
    assert_eq!(counts, (2, 2, 2));
}
