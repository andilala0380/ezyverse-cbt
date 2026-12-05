//! F0-06: `PgTenantDirectory` (PostgreSQL 18 asli, peran `ezcbt_app` dengan RLS) dan
//! `DragonflyHostCache` (Dragonfly asli) lewat testcontainers. Tenant dari seed dev (sintetis);
//! domain kustom dan password sintetis.

use std::time::Duration;

use application::ports::tenancy::{HostTenant, TenantDirectory, TenantHostCache};
use application::tenancy::TenantCtx;
use domain::tenant::{TenantId, TenantStatus, TenantTimezone};
use fred::interfaces::KeysInterface as _;
use infrastructure::dragonfly::{self, DragonflyHostCache};
use infrastructure::postgres::{PgTenantDirectory, connect_pool};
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

    async fn superuser(&self) -> PgConnection {
        PgConnection::connect(&self.url("postgres"))
            .await
            .expect("superuser")
    }

    async fn directory(&self) -> PgTenantDirectory {
        PgTenantDirectory::new(
            connect_pool(&self.url("ezcbt_app"), 2, 0)
                .await
                .expect("pool app"),
        )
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
    let mut su = db.superuser().await;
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

async fn dragonfly() -> (ContainerAsync<GenericImage>, String) {
    let container = GenericImage::new("docker.dragonflydb.io/dragonflydb/dragonfly", "v2.1.0")
        .with_exposed_port(6379.tcp())
        .with_wait_for(WaitFor::message_on_stderr("AcceptServer - listening on"))
        // Sama dengan dev/compose.yaml (ADR-0007).
        .with_cmd(["--proactor_threads=4", "--maxmemory=2gb"])
        .start()
        .await
        .expect("kontainer dragonfly");
    let host = container.get_host().await.expect("host");
    let port = container.get_host_port_ipv4(6379).await.expect("port");
    (container, format!("redis://{host}:{port}"))
}

#[tokio::test]
async fn host_terdaftar_dan_terverifikasi_saja_yang_dikenali() {
    let db = postgres().await;
    sqlx::raw_sql(
        "INSERT INTO tenant_domains (host, tenant_id, kind, verified_at) VALUES
           ('ujian.sma-contoh-a.test', '0193a000-0000-7000-8000-00000000a001', 'custom', now()),
           ('belum.sma-contoh-a.test', '0193a000-0000-7000-8000-00000000a001', 'custom', NULL);",
    )
    .execute(&mut db.superuser().await)
    .await
    .expect("domain kustom");
    let directory = db.directory().await;

    let a = Some(HostTenant {
        tenant_id: A,
        status: TenantStatus::Trial,
        timezone: TenantTimezone::Wib,
    });
    for (host, want) in [
        ("sekolah-a.goschool.id", a),
        (
            "sekolah-b.goschool.id",
            Some(HostTenant {
                tenant_id: B,
                status: TenantStatus::Trial,
                timezone: TenantTimezone::Wita,
            }),
        ),
        ("ujian.sma-contoh-a.test", a),
        ("belum.sma-contoh-a.test", None),
        ("tidak-ada.goschool.id", None),
    ] {
        assert_eq!(
            directory.find_by_host(host).await.expect(host),
            want,
            "{host}"
        );
    }
}

#[tokio::test]
async fn versi_dan_profil_dibaca_dalam_konteks_tenant() {
    let db = postgres().await;
    sqlx::raw_sql(
        "UPDATE tenant_settings SET version = 7, ui_language = 'en', accent_color = '#0055aa'
         WHERE tenant_id = '0193a000-0000-7000-8000-00000000b001';",
    )
    .execute(&mut db.superuser().await)
    .await
    .expect("ubah pengaturan B");
    let directory = db.directory().await;

    assert_eq!(directory.settings_version(A).await.expect("versi A"), 0);
    assert_eq!(directory.settings_version(B).await.expect("versi B"), 7);

    let a = directory.profile(A).await.expect("profil A");
    assert_eq!(
        (a.name.as_str(), a.default_language.as_str(), a.accent_color),
        ("SMA Contoh A", "id", None)
    );
    let b = directory.profile(B).await.expect("profil B");
    assert_eq!(
        (
            b.name.as_str(),
            b.default_language.as_str(),
            b.accent_color.as_deref()
        ),
        ("SMP Contoh B", "en", Some("#0055aa"))
    );

    let unknown = TenantId::from_uuid(Uuid::from_u128(0xdead));
    assert!(directory.settings_version(unknown).await.is_err());
    assert!(directory.profile(unknown).await.is_err());
}

#[tokio::test]
async fn cache_host_dengan_ttl_dan_gagal_dibaca_saat_dragonfly_mati() {
    let (container, url) = dragonfly().await;
    let client = dragonfly::connect(&url, Duration::from_millis(500))
        .await
        .expect("klien");
    let cache = DragonflyHostCache::new(client.clone(), 300);
    let ctx = TenantCtx {
        tenant_id: A,
        status: TenantStatus::Suspended,
        timezone: TenantTimezone::Wit,
        settings_version: 3,
    };

    assert_eq!(cache.get("sekolah-a.goschool.id").await, None);
    cache.put("sekolah-a.goschool.id", &ctx).await;
    assert_eq!(cache.get("sekolah-a.goschool.id").await, Some(ctx));
    let ttl: i64 = client.ttl("host:sekolah-a.goschool.id").await.expect("ttl");
    assert!((1..=300).contains(&ttl), "TTL {ttl}");
    assert_eq!(cache.get("sekolah-b.goschool.id").await, None);

    // Dragonfly mati: cache dianggap kosong (resolusi jatuh ke database), tidak menggantung.
    container.stop().await.expect("hentikan dragonfly");
    let read = tokio::time::timeout(Duration::from_secs(5), cache.get("sekolah-a.goschool.id"))
        .await
        .expect("get tidak menggantung");
    assert_eq!(read, None);
    tokio::time::timeout(
        Duration::from_secs(5),
        cache.put("sekolah-a.goschool.id", &ctx),
    )
    .await
    .expect("put tidak menggantung");
}
