//! Suite isolasi tenant (BE §5.8) dengan PostgreSQL 18 asli lewat testcontainers.
//!
//! Lapis database (F0-07), untuk setiap tabel tenant:
//! - tabel tenant di katalog = tabel yang punya fixture (tidak ada yang terlewat);
//! - templat RLS BE §5.3 persis (ENABLE + FORCE, policy `tenant_isolation` untuk `ezcbt_app`);
//! - `ezcbt_app` tanpa `set_config` → 0 baris (pemeriksaan 4 BE §5.8), dengan kontrol negatif;
//! - lewat `TenantTx` hanya baris tenant sendiri yang terlihat dan bisa diubah.
//!
//! Lapis rute (pemeriksaan 1–3 BE §5.8: token A ke sumber daya B, `tenant_mismatch`, kanal
//! WebSocket B) ditambahkan setelah registri rute (F0-15) dan gateway WebSocket (F0-19) ada.

use std::collections::BTreeSet;

use domain::tenant::TenantId;
use infrastructure::postgres::{PgTenantUnitOfWork, connect_pool};
use isolation::{TENANT_A, TENANT_B, TENANTS_SQL, fixtures, platform_tables};
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

/// Templat BE §5.3, disalin persis, untuk membandingkan ekspresi policy setiap tabel.
const TEMPLATE_SQL: &str = "
CREATE SCHEMA isolation_ref;
CREATE TABLE isolation_ref.template (tenant_id uuid NOT NULL);
ALTER TABLE isolation_ref.template ENABLE ROW LEVEL SECURITY;
ALTER TABLE isolation_ref.template FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON isolation_ref.template
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
";

struct Db {
    _container: ContainerAsync<GenericImage>,
    base: String,
    /// Tabel tenant menurut katalog, urut nama.
    tables: Vec<String>,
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
}

/// Bootstrap role, migrasi, tenant A dan B, lalu semua fixture.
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
    let mut db = Db {
        _container: container,
        base: format!("{host}:{port}"),
        tables: Vec::new(),
    };

    let mut su = db.connect("postgres").await;
    sqlx::raw_sql(migrator::BOOTSTRAP_SQL)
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
    let migrator_pool = connect_pool(&db.url("ezcbt_migrator"), 1, 0)
        .await
        .expect("pool migrator");
    migrator::run_migrations(&migrator_pool)
        .await
        .expect("migrasi");
    migrator::catalog::sync_permissions(&migrator_pool)
        .await
        .expect("katalog izin");
    sqlx::raw_sql(TENANTS_SQL)
        .execute(&mut su)
        .await
        .expect("tenant A dan B");
    for (table, sql) in fixtures().expect("baca fixtures") {
        sqlx::raw_sql(AssertSqlSafe(sql))
            .execute(&mut su)
            .await
            .unwrap_or_else(|e| panic!("fixture {table}: {e}"));
    }

    let platform = platform_tables();
    let all: Vec<String> = sqlx::query_scalar(
        "SELECT c.relname::text
         FROM pg_class c
         JOIN pg_namespace n ON n.oid = c.relnamespace
         JOIN pg_attribute a ON a.attrelid = c.oid AND a.attname = 'tenant_id' AND NOT a.attisdropped
         WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p') AND NOT c.relispartition
         ORDER BY 1",
    )
    .fetch_all(&mut su)
    .await
    .expect("katalog");
    db.tables = all
        .into_iter()
        .filter(|t| !platform.contains(t.as_str()))
        .collect();
    for table in &db.tables {
        assert!(
            table
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "nama tabel tidak lazim: {table}"
        );
    }
    db
}

fn tenant(id: &str) -> TenantId {
    TenantId::from_uuid(Uuid::parse_str(id).expect("uuid tenant"))
}

#[tokio::test]
async fn semua_tabel_tenant_tercakup_dan_mengikuti_templat_rls() {
    let db = setup().await;
    let mut su = db.connect("postgres").await;

    // Tidak ada tabel tenant yang terlewat, dan tidak ada fixture usang.
    let in_catalog: BTreeSet<&str> = db.tables.iter().map(String::as_str).collect();
    let with_fixture: Vec<String> = fixtures()
        .expect("fixtures")
        .into_iter()
        .map(|f| f.0)
        .collect();
    let with_fixture: BTreeSet<&str> = with_fixture.iter().map(String::as_str).collect();
    let missing: Vec<_> = in_catalog.difference(&with_fixture).collect();
    let stale: Vec<_> = with_fixture.difference(&in_catalog).collect();
    assert!(
        missing.is_empty(),
        "tabel tenant tanpa fixture: {missing:?}"
    );
    assert!(stale.is_empty(), "fixture tanpa tabel tenant: {stale:?}");
    assert!(
        !db.tables.is_empty(),
        "minimal satu tabel tenant (tenant_settings)"
    );

    sqlx::raw_sql(TEMPLATE_SQL)
        .execute(&mut su)
        .await
        .expect("tabel acuan templat");
    let (expected_using, expected_check): (String, String) = sqlx::query_as(
        "SELECT pg_get_expr(polqual, polrelid), pg_get_expr(polwithcheck, polrelid)
         FROM pg_policy WHERE polrelid = 'isolation_ref.template'::regclass",
    )
    .fetch_one(&mut su)
    .await
    .expect("ekspresi acuan");

    let mut problems = Vec::new();
    for table in &db.tables {
        let qualified = format!("public.{table}");
        let (enabled, forced): (bool, bool) = sqlx::query_as(
            "SELECT relrowsecurity, relforcerowsecurity FROM pg_class WHERE oid = $1::regclass",
        )
        .bind(&qualified)
        .fetch_one(&mut su)
        .await
        .expect("status RLS");
        if !enabled {
            problems.push(format!("{table}: ROW LEVEL SECURITY tidak ENABLE"));
        }
        if !forced {
            problems.push(format!("{table}: ROW LEVEL SECURITY tidak FORCE"));
        }

        /// polname, polpermissive, polcmd, peran, USING, WITH CHECK.
        type Policy = (
            String,
            bool,
            String,
            Vec<String>,
            Option<String>,
            Option<String>,
        );
        let policies: Vec<Policy> = sqlx::query_as(
            "SELECT polname::text, polpermissive, polcmd::text,
                        ARRAY(SELECT CASE WHEN r = 0 THEN 'public' ELSE r::regrole::text END
                              FROM unnest(polroles) AS r),
                        pg_get_expr(polqual, polrelid), pg_get_expr(polwithcheck, polrelid)
                 FROM pg_policy WHERE polrelid = $1::regclass ORDER BY polname",
        )
        .bind(&qualified)
        .fetch_all(&mut su)
        .await
        .expect("policy");
        let mut template_found = false;
        for (name, permissive, cmd, roles, using, check) in policies {
            if name == "tenant_isolation" {
                template_found = true;
                let ok = permissive
                    && cmd == "*"
                    && roles == ["ezcbt_app"]
                    && using.as_deref() == Some(expected_using.as_str())
                    && check.as_deref() == Some(expected_check.as_str());
                if !ok {
                    problems.push(format!(
                        "{table}: tenant_isolation berbeda dari templat BE §5.3 \
                         (permissive={permissive}, cmd={cmd}, roles={roles:?}, \
                         using={using:?}, with check={check:?})"
                    ));
                }
            } else if roles.iter().any(|r| r == "ezcbt_app" || r == "public") {
                // Policy permissive tambahan untuk ezcbt_app digabung OR dan bisa membuka baris
                // tenant lain.
                problems.push(format!(
                    "{table}: policy tambahan `{name}` berlaku untuk {roles:?}"
                ));
            }
        }
        if !template_found {
            problems.push(format!("{table}: policy tenant_isolation tidak ada"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[tokio::test]
async fn tanpa_konteks_nol_baris() {
    let db = setup().await;
    let mut su = db.connect("postgres").await;
    let mut app = db.connect("ezcbt_app").await;
    let ctx: String =
        sqlx::query_scalar("SELECT coalesce(current_setting('app.tenant_id', true), '')")
            .fetch_one(&mut app)
            .await
            .expect("konteks");
    assert_eq!(ctx, "", "koneksi baru tanpa konteks");

    for table in &db.tables {
        // Fixture benar-benar mengisi kedua tenant (dilihat superuser, melewati RLS).
        let (a, b): (i64, i64) = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT count(*) FILTER (WHERE tenant_id = $1::uuid),
                    count(*) FILTER (WHERE tenant_id = $2::uuid)
             FROM public.{table}"
        )))
        .bind(TENANT_A)
        .bind(TENANT_B)
        .fetch_one(&mut su)
        .await
        .expect("hitung fixture");
        assert!(
            a > 0 && b > 0,
            "{table}: fixture harus mengisi tenant A dan B ({a}, {b})"
        );

        let visible: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM public.{table}"
        )))
        .fetch_one(&mut app)
        .await
        .expect("query tanpa konteks");
        assert_eq!(
            visible, 0,
            "{table}: ezcbt_app tanpa set_config harus melihat 0 baris"
        );
    }

    // Kontrol negatif: konteks tingkat sesi (dilarang ADR-0005) memang terlihat oleh query yang
    // sama, jadi pemeriksaan di atas sanggup gagal.
    sqlx::query("SELECT set_config('app.tenant_id', $1, false)")
        .bind(TENANT_A)
        .execute(&mut app)
        .await
        .expect("set_config sesi");
    for table in &db.tables {
        let visible: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM public.{table}"
        )))
        .fetch_one(&mut app)
        .await
        .expect("query kontrol negatif");
        assert!(
            visible > 0,
            "{table}: kontrol negatif harus melihat baris tenant A"
        );
    }
}

#[tokio::test]
async fn tenant_tx_hanya_melihat_dan_mengubah_tenant_sendiri() {
    let db = setup().await;
    let mut su = db.connect("postgres").await;
    let uow = PgTenantUnitOfWork::new(
        connect_pool(&db.url("ezcbt_app"), 2, 0)
            .await
            .expect("pool app"),
    );

    for (own, other) in [(TENANT_A, TENANT_B), (TENANT_B, TENANT_A)] {
        let mut tx = uow.begin(tenant(own)).await.expect("begin");
        for table in &db.tables {
            let (mine, foreign): (i64, i64) = sqlx::query_as(AssertSqlSafe(format!(
                "SELECT count(*) FILTER (WHERE tenant_id = $1::uuid),
                        count(*) FILTER (WHERE tenant_id <> $1::uuid)
                 FROM public.{table}"
            )))
            .bind(own)
            .fetch_one(tx.conn())
            .await
            .expect("baca lewat TenantTx");
            assert!(mine > 0, "{table}: baris tenant sendiri harus terlihat");
            assert_eq!(foreign, 0, "{table}: baris tenant lain terlihat");

            for (privilege, sql) in [
                (
                    "UPDATE",
                    format!(
                        "UPDATE public.{table} SET tenant_id = tenant_id WHERE tenant_id = $1::uuid"
                    ),
                ),
                (
                    "DELETE",
                    format!("DELETE FROM public.{table} WHERE tenant_id = $1::uuid"),
                ),
            ] {
                let granted: bool =
                    sqlx::query_scalar("SELECT has_table_privilege('ezcbt_app', $1, $2)")
                        .bind(format!("public.{table}"))
                        .bind(privilege)
                        .fetch_one(&mut su)
                        .await
                        .expect("hak");
                if !granted {
                    continue;
                }
                let touched = sqlx::query(AssertSqlSafe(sql))
                    .bind(other)
                    .execute(tx.conn())
                    .await
                    .expect("ubah baris tenant lain");
                assert_eq!(
                    touched.rows_affected(),
                    0,
                    "{table}: {privilege} mengenai baris tenant lain"
                );
            }
        }
        tx.rollback().await.expect("rollback");
    }
}
