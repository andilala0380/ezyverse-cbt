//! F0-04: role database (BE §5.1), hak bawaan tertutup (Q-019), dan migrasi idempoten.
//! Memakai PostgreSQL asli lewat testcontainers (butuh Docker). Password di sini sintetis.

use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};

const LOGIN_ROLES: [&str; 4] = [
    "ezcbt_migrator",
    "ezcbt_app",
    "ezcbt_platform",
    "ezcbt_worker",
];
const APP_ROLES: [&str; 3] = ["ezcbt_app", "ezcbt_platform", "ezcbt_worker"];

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

    async fn migrator_pool(&self) -> PgPool {
        PgPoolOptions::new()
            .max_connections(1)
            .connect(&self.url("ezcbt_migrator"))
            .await
            .expect("pool migrator")
    }
}

/// PostgreSQL 18 (Q-017) dengan bootstrap dijalankan dua kali, password diisi, dan migrasi
/// dijalankan dua kali sebagai ezcbt_migrator.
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
    for _ in 0..2 {
        sqlx::raw_sql(migrator::BOOTSTRAP_SQL)
            .execute(&mut su)
            .await
            .expect("bootstrap");
    }
    for role in LOGIN_ROLES {
        // Nama role konstanta di atas, password sintetis: aman dirangkai.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER ROLE {role} PASSWORD 'uji-{role}'"
        )))
        .execute(&mut su)
        .await
        .expect("password");
    }

    let pool = db.migrator_pool().await;
    for _ in 0..2 {
        migrator::run_migrations(&pool).await.expect("migrasi");
    }
    db
}

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned())
}

#[tokio::test]
async fn migrasi_idempoten() {
    let db = setup().await;
    let pool = db.migrator_pool().await;
    migrator::run_migrations(&pool).await.expect("run ketiga");

    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
        .fetch_one(&pool)
        .await
        .expect("hitung migrasi");
    assert_eq!(applied, migrator::MIGRATOR.iter().count() as i64);
}

#[tokio::test]
async fn role_tidak_bisa_melewati_rls_dan_bootstrap_mengembalikan_atribut() {
    let db = setup().await;
    let mut su = db.connect("postgres").await;

    // Perubahan manual yang berbahaya dikembalikan oleh bootstrap berikutnya.
    sqlx::raw_sql("ALTER ROLE ezcbt_app BYPASSRLS SUPERUSER; GRANT ezcbt_owner TO ezcbt_app;")
        .execute(&mut su)
        .await
        .expect("ubah manual");
    sqlx::raw_sql(migrator::BOOTSTRAP_SQL)
        .execute(&mut su)
        .await
        .expect("bootstrap ulang");

    let rows: Vec<(String, bool, bool, bool, bool, bool)> = sqlx::query_as(
        "SELECT rolname, rolcanlogin, rolsuper, rolbypassrls, rolcreaterole, rolcreatedb
         FROM pg_roles WHERE rolname LIKE 'ezcbt\\_%' ORDER BY rolname",
    )
    .fetch_all(&mut su)
    .await
    .expect("pg_roles");
    assert_eq!(rows.len(), 5, "{rows:?}");
    for (name, login, superuser, bypassrls, createrole, createdb) in rows {
        assert!(
            !superuser && !bypassrls && !createrole && !createdb,
            "{name} punya atribut berbahaya"
        );
        assert_eq!(login, name != "ezcbt_owner", "atribut LOGIN {name}");
    }

    for role in APP_ROLES {
        let member: bool = sqlx::query_scalar("SELECT pg_has_role($1, 'ezcbt_owner', 'MEMBER')")
            .bind(role)
            .fetch_one(&mut su)
            .await
            .expect("pg_has_role");
        assert!(!member, "{role} tidak boleh anggota ezcbt_owner");
    }
}

#[tokio::test]
async fn semua_tabel_milik_ezcbt_owner_dan_tanpa_grant_ditolak() {
    let db = setup().await;
    let mut migrator_conn = db.connect("ezcbt_migrator").await;
    sqlx::raw_sql("CREATE TABLE uji_hak (id int PRIMARY KEY)")
        .execute(&mut migrator_conn)
        .await
        .expect("DDL lewat migrator");

    let owners: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.relname::text, pg_get_userbyid(c.relowner)::text
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p', 'v', 'm', 'S', 'f')",
    )
    .fetch_all(&mut migrator_conn)
    .await
    .expect("pemilik");
    assert!(
        owners.iter().any(|(t, _)| t == "_sqlx_migrations"),
        "{owners:?}"
    );
    assert!(owners.iter().any(|(t, _)| t == "uji_hak"), "{owners:?}");
    for (table, owner) in &owners {
        assert_eq!(owner, "ezcbt_owner", "pemilik {table}");
    }

    // Hak bawaan tertutup (Q-019): tanpa GRANT eksplisit, role aplikasi ditolak.
    for role in APP_ROLES {
        let mut conn = db.connect(role).await;
        let err = sqlx::query("SELECT * FROM uji_hak")
            .execute(&mut conn)
            .await
            .expect_err("harus ditolak");
        assert_eq!(sqlstate(&err).as_deref(), Some("42501"), "{role}: {err}");
    }
}

#[tokio::test]
async fn role_aplikasi_tidak_bisa_ddl() {
    let db = setup().await;
    for role in APP_ROLES {
        let mut conn = db.connect(role).await;
        let err = sqlx::raw_sql("CREATE TABLE uji_ddl (id int)")
            .execute(&mut conn)
            .await
            .expect_err("harus ditolak");
        assert_eq!(sqlstate(&err).as_deref(), Some("42501"), "{role}: {err}");
    }
}
