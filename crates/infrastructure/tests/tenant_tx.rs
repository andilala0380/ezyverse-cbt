//! F0-07: `TenantTx` dan `connect_pool` (BE §5.4, ADR-0005) dengan PostgreSQL 18 asli lewat
//! testcontainers. Tenant dari seed dev (sintetis); password sintetis.

use domain::tenant::TenantId;
use infrastructure::postgres::{PgTenantUnitOfWork, connect_pool};
use sqlx::postgres::PgPool;
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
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

    /// Pool `ezcbt_app` satu koneksi: transaksi berikutnya pasti memakai sambungan yang sama,
    /// sehingga konteks yang tertinggal pasti terlihat.
    async fn app_pool(&self) -> PgPool {
        connect_pool(&self.url("ezcbt_app"), 1, 1)
            .await
            .expect("pool app")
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
    let mut su = PgConnection::connect(&db.url("postgres"))
        .await
        .expect("superuser");
    sqlx::raw_sql(BOOTSTRAP_SQL)
        .execute(&mut su)
        .await
        .expect("bootstrap");
    sqlx::raw_sql(
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
    )
    .execute(&mut su)
    .await
    .expect("password");
    let migrator = connect_pool(&db.url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    MIGRATOR.run(&migrator).await.expect("migrasi");
    sqlx::raw_sql(SEED_TENANTS)
        .execute(&mut su)
        .await
        .expect("seed tenant");
    db
}

/// Konteks dan baris `tenant_settings` yang terlihat di luar transaksi.
async fn outside(pool: &PgPool) -> (String, i64) {
    sqlx::query_as(
        "SELECT coalesce(current_setting('app.tenant_id', true), ''),
                (SELECT count(*) FROM tenant_settings)",
    )
    .fetch_one(pool)
    .await
    .expect("query tanpa konteks")
}

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned())
}

#[tokio::test]
async fn hanya_tenant_sendiri_yang_terlihat() {
    let db = setup().await;
    let uow = PgTenantUnitOfWork::new(db.app_pool().await);
    for tenant in [A, B] {
        let mut tx = uow.begin(tenant).await.expect("begin");
        assert_eq!(tx.tenant_id(), tenant);
        let (ctx, ids): (String, Vec<Uuid>) = sqlx::query_as(
            "SELECT current_setting('app.tenant_id'), array_agg(tenant_id) FROM tenant_settings",
        )
        .fetch_one(tx.conn())
        .await
        .expect("baca");
        assert_eq!(ctx, tenant.to_string());
        assert_eq!(ids, [tenant.as_uuid()]);
        tx.commit().await.expect("commit");
    }
}

#[tokio::test]
async fn konteks_hilang_setelah_commit_rollback_dan_drop() {
    let db = setup().await;
    let pool = db.app_pool().await;
    let uow = PgTenantUnitOfWork::new(pool.clone());
    assert_eq!(
        outside(&pool).await,
        (String::new(), 0),
        "tanpa konteks → 0 baris"
    );

    uow.begin(A)
        .await
        .expect("begin")
        .commit()
        .await
        .expect("commit");
    assert_eq!(outside(&pool).await, (String::new(), 0), "setelah commit");

    uow.begin(A)
        .await
        .expect("begin")
        .rollback()
        .await
        .expect("rollback");
    assert_eq!(outside(&pool).await, (String::new(), 0), "setelah rollback");

    {
        let mut tx = uow.begin(A).await.expect("begin");
        sqlx::query("SELECT count(*) FROM tenant_settings")
            .execute(tx.conn())
            .await
            .expect("baca");
        // Di-drop tanpa commit/rollback, seperti keluar lewat `?`.
    }
    assert_eq!(outside(&pool).await, (String::new(), 0), "setelah drop");
}

#[tokio::test]
async fn tenant_lain_tidak_bisa_diubah() {
    let db = setup().await;
    let uow = PgTenantUnitOfWork::new(db.app_pool().await);
    let mut tx = uow.begin(A).await.expect("begin");
    let touched =
        sqlx::query("UPDATE tenant_settings SET strike_limit = strike_limit WHERE tenant_id = $1")
            .bind(B.as_uuid())
            .execute(tx.conn())
            .await
            .expect("update B");
    assert_eq!(touched.rows_affected(), 0, "baris B tidak terlihat");
    let moved = sqlx::query("UPDATE tenant_settings SET tenant_id = $1 WHERE tenant_id = $2")
        .bind(B.as_uuid())
        .bind(A.as_uuid())
        .execute(tx.conn())
        .await
        .expect_err("WITH CHECK menolak");
    assert_eq!(sqlstate(&moved).as_deref(), Some("42501"));
}

#[tokio::test]
async fn pool_tidak_mengirim_extra_float_digits() {
    let db = setup().await;
    let pool = db.app_pool().await;
    let value: String = sqlx::query_scalar("SHOW extra_float_digits")
        .fetch_one(&pool)
        .await
        .expect("show");
    // Bawaan server, bukan `2` dari sqlx (ADR-0005).
    assert_eq!(value, "1");
}
