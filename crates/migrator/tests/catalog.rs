//! F0-12: sinkronisasi katalog izin ke `permissions` dan `seed-system-roles` untuk semua tenant;
//! F2-09.4: `policy-shadow` untuk satu tenant (ADR-0037),
//! dengan PostgreSQL 18 asli lewat testcontainers. Tenant dari seed dev; data sintetis.

use std::sync::Arc;

use application::ports::authz::AuthzEpochs as _;
use domain::authz::catalog::{PERMISSIONS, SYSTEM_ROLES};
use domain::tenant::TenantId;
use infrastructure::cedar::PolicyLibrary;
use infrastructure::postgres::{PgAuthzEpochs, connect_pool};
use migrator::catalog::{CatalogError, SyncReport, seed_system_roles_all, sync_permissions};
use migrator::policy_shadow::{self, PolicyShadowError, Target};
use sqlx::{Connection, PgConnection, PgPool};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const SEED_TENANTS: &str = include_str!("../../../dev/seed/001-tenants.sql");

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

    async fn exec(&self, sql: &'static str) {
        sqlx::raw_sql(sql)
            .execute(&mut self.su().await)
            .await
            .expect("sql");
    }

    async fn pool(&self, user: &str) -> PgPool {
        connect_pool(&self.url(user), 1, 0).await.expect("pool")
    }

    async fn scalar(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&mut self.su().await)
            .await
            .expect("query")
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
    db.exec(migrator::BOOTSTRAP_SQL).await;
    db.exec(
        "ALTER ROLE ezcbt_migrator PASSWORD 'uji-ezcbt_migrator';
         ALTER ROLE ezcbt_app PASSWORD 'uji-ezcbt_app';",
    )
    .await;
    migrator::run_migrations(&db.pool("ezcbt_migrator").await)
        .await
        .expect("migrasi");
    db.exec(SEED_TENANTS).await;
    db
}

#[tokio::test]
async fn sinkronisasi_katalog_idempoten_dan_mengikuti_kode() {
    let db = setup().await;
    let pool = db.pool("ezcbt_migrator").await;
    let first = sync_permissions(&pool).await.expect("sinkron");
    let total = u64::try_from(PERMISSIONS.len()).expect("jumlah");
    assert_eq!(
        first,
        SyncReport {
            upserted: total,
            deleted: 0
        }
    );
    let again = sync_permissions(&pool).await.expect("sinkron ulang");
    assert_eq!(again, SyncReport::default());

    // Perubahan manual dan izin di luar katalog dikembalikan ke isi kode.
    db.exec(
        "UPDATE permissions SET sensitivity = 'normal' WHERE key = 'credentials:decrypt';
         INSERT INTO permissions (key, sensitivity, scopes) VALUES ('lama:hapus', 'normal', '{tenant}');",
    )
    .await;
    let fixed = sync_permissions(&pool).await.expect("sinkron perbaikan");
    assert_eq!(
        fixed,
        SyncReport {
            upserted: 1,
            deleted: 1
        }
    );
    let locked = db
        .scalar("SELECT count(*) FROM permissions WHERE sensitivity = 'locked'")
        .await;
    assert_eq!(locked, 3);
}

#[tokio::test]
async fn izin_yang_masih_dipakai_tidak_dihapus_tanpa_migrasi_pembersih() {
    let db = setup().await;
    let pool = db.pool("ezcbt_migrator").await;
    sync_permissions(&pool).await.expect("sinkron");
    db.exec(
        "INSERT INTO permissions (key, sensitivity, scopes) VALUES ('lama:pakai', 'normal', '{tenant}');
         INSERT INTO roles (tenant_id, id, key, name)
              VALUES ('0193a000-0000-7000-8000-00000000a001', gen_random_uuid(), 'kustom', 'Kustom');
         INSERT INTO role_permissions (tenant_id, role_id, permission_key)
              SELECT tenant_id, id, 'lama:pakai' FROM roles WHERE key = 'kustom';",
    )
    .await;
    let err = sync_permissions(&pool).await;
    assert!(
        matches!(err, Err(CatalogError::PermissionInUse(_))),
        "{err:?}"
    );
    let kept = db
        .scalar("SELECT count(*) FROM permissions WHERE key = 'lama:pakai'")
        .await;
    assert_eq!(kept, 1);
}

#[tokio::test]
async fn seed_peran_sistem_untuk_semua_tenant_lewat_ezcbt_app() {
    let db = setup().await;
    sync_permissions(&db.pool("ezcbt_migrator").await)
        .await
        .expect("sinkron");
    let app = db.pool("ezcbt_app").await;
    let first = seed_system_roles_all(&app).await.expect("seed");
    assert_eq!(first.len(), 2);
    for (_, outcome) in &first {
        // Peran sistem akun ditambah peran `support` impersonasi (Q-101).
        assert_eq!(outcome.roles_created, SYSTEM_ROLES.len() + 1);
    }
    let again = seed_system_roles_all(&app).await.expect("seed ulang");
    assert!(again.iter().all(|(_, o)| o.roles_created == 0));
    let roles = db
        .scalar("SELECT count(*) FROM roles WHERE is_system")
        .await;
    assert_eq!(roles, 16);
}

#[tokio::test]
async fn policy_shadow_mengembalikan_satu_kebijakan_satu_tenant() {
    let db = setup().await;
    let library = Arc::new(PolicyLibrary::embedded().expect("kebijakan"));
    db.exec(
        "INSERT INTO authz_policies (tenant_id, policy_id, mode)
         SELECT id, policy, 'enforce' FROM tenants, unnest(ARRAY['ABAC-05', 'ABAC-06']) AS policy;",
    )
    .await;
    let tenant = PgAuthzEpochs::new(db.pool("ezcbt_app").await)
        .tenants()
        .await
        .expect("tenant")[0];
    let run = async |tenant: TenantId, policy: &str| {
        let target = Target {
            tenant,
            policy_id: policy.to_owned(),
        };
        policy_shadow::run(db.pool("ezcbt_app").await, Arc::clone(&library), target).await
    };
    let enforced = "SELECT count(*) FROM authz_policies WHERE mode = 'enforce'";
    let epochs = "SELECT sum(authz_epoch)::bigint FROM tenants";
    let (all, epoch) = (db.scalar(enforced).await, db.scalar(epochs).await);

    // Yang ditolak tidak mengubah apa pun.
    for policy in ["BASE", "ABAC-01", "ABAC-03"] {
        let refused = run(tenant, policy).await;
        assert!(
            matches!(refused, Err(PolicyShadowError::Locked(_))),
            "{policy}"
        );
    }
    let unknown = run(tenant, "ABAC-99").await;
    assert!(matches!(unknown, Err(PolicyShadowError::UnknownPolicy(_))));
    let nowhere = TenantId::from_uuid(Uuid::from_u128(1));
    let unknown = run(nowhere, "ABAC-05").await;
    assert!(matches!(unknown, Err(PolicyShadowError::UnknownTenant(_))));
    assert_eq!(db.scalar(enforced).await, all);
    assert_eq!(db.scalar(epochs).await, epoch);

    let done = run(tenant, "ABAC-05").await.expect("shadow");
    assert!(done.ends_with(": shadow"), "{done}");
    let again = run(tenant, "ABAC-05").await.expect("sudah shadow");
    assert!(again.ends_with(": sudah shadow"), "{again}");
    assert_eq!(db.scalar(enforced).await, all - 1);
    assert_eq!(db.scalar(epochs).await, epoch + 1);
    let audited = "SELECT count(*) FROM audit_logs
                    WHERE action = 'access:manage' AND actor_kind = 'system'
                      AND resource_id = 'ABAC-05'
                      AND details = '{\"mode\": \"shadow\", \"previous_mode\": \"enforce\"}'";
    assert_eq!(db.scalar(audited).await, 1);
}
