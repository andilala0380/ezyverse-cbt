//! F0-10, F0-11: `LocalPasswordProvider`, `PgLoginAttempts`, dan `PgSessionStore` dengan
//! PostgreSQL 18 asli (peran `ezcbt_app` dengan RLS) lewat testcontainers. Tenant dari seed dev;
//! pengguna, password, dan hash sintetis.
//! Alur login/refresh/logout lengkap diuji di `bins/ezcbt-api/tests/e2e/auth.rs`.

use std::time::Duration;

use application::ports::identity::{
    Account, ClientInfo, IdentityProvider, LoginDevices, NewSession, PasswordStamp, PortError,
    SessionAdmission, SessionStore, Verified,
};
use domain::identity::{SessionId, UserId, UserRole, UserStatus};
use domain::tenant::TenantId;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{
    LocalPasswordProvider, PgLoginAttempts, PgSessionStore, connect_pool,
};
use shared::config::PasswordHashConfig;
use sqlx::{Connection, PgConnection, PgPool};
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

    async fn app(&self) -> PgPool {
        connect_pool(&self.url("ezcbt_app"), 2, 0)
            .await
            .expect("pool app")
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut self.superuser().await)
            .await
            .expect("sql");
    }

    /// Nilai teks baris pertama; `None` bila tidak ada baris atau nilainya NULL.
    async fn text(&self, sql: &'static str) -> Option<String> {
        sqlx::query_scalar::<_, Option<String>>(sql)
            .fetch_optional(&mut self.superuser().await)
            .await
            .expect("query")
            .flatten()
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
    db
}

async fn hasher() -> PasswordHasher {
    PasswordHasher::new(&PasswordHashConfig {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
        max_concurrent: 2,
    })
    .await
    .expect("hasher")
}

#[tokio::test]
async fn bcrypt_v16_dihash_ulang_ke_argon2id_saat_login_berhasil() {
    let db = postgres().await;
    // Hash bcrypt sintetis berbiaya rendah, berawalan $2y$ seperti keluaran PHP v1.6.
    let bcrypt = bcrypt::hash_with_salt("rahasia-uji", 4, *b"garam-sintetis-1")
        .expect("bcrypt")
        .format_for_version(bcrypt::Version::TwoY);
    db.exec(&format!(
        "INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
           ('{A}', gen_random_uuid(), 'siswa-lama', '{bcrypt}', 'siswa'),
           ('{A}', gen_random_uuid(), 'tanpa-password', NULL, 'siswa');"
    ))
    .await;
    let provider = LocalPasswordProvider::new(db.app().await, hasher().await);
    let stored = || db.text("SELECT password_hash FROM users WHERE username = 'siswa-lama'");

    // Password salah: akunnya dikenali untuk login_logs (Q-054); pengguna di tenant lain tidak
    // dikenal. Hash tidak berubah.
    let id = db
        .text("SELECT id::text FROM users WHERE username = 'siswa-lama'")
        .await
        .and_then(|id| Uuid::parse_str(&id).ok())
        .map(UserId::from_uuid)
        .expect("id");
    for (tenant, password, expected) in [
        (A, "salah", Verified::WrongPassword(id)),
        (B, "rahasia-uji", Verified::Unknown),
    ] {
        let found = provider
            .verify(tenant, "siswa-lama", password)
            .await
            .expect("verify");
        assert_eq!(found, expected);
    }
    assert_eq!(stored().await.as_deref(), Some(bcrypt.as_str()));
    for username in ["tanpa-password", "tidak-ada"] {
        let found = provider
            .verify(A, username, "apa-saja")
            .await
            .expect("verify");
        assert_eq!(found, Verified::Unknown, "{username}");
    }

    let account = matched(provider.verify(A, "siswa-lama", "rahasia-uji").await);
    assert_eq!(account.username, "siswa-lama");
    assert_eq!(account.role, UserRole::Siswa);
    assert_eq!(account.status, UserStatus::Active);
    let rehashed = stored().await.expect("hash");
    assert!(rehashed.starts_with("$argon2id$"), "{rehashed}");

    // Login berikutnya memakai hash argon2id dan tidak mengubahnya lagi.
    matched(provider.verify(A, "siswa-lama", "rahasia-uji").await);
    assert_eq!(stored().await, Some(rehashed));
}

/// Dua login pertama yang bersamaan dari akun v1.6: yang kalah menulis hash tetap membawa hash yang
/// tersimpan, agar tidak dianggap memakai password lama saat sesinya dibuat.
#[tokio::test]
async fn login_kembar_akun_v16_membawa_hash_yang_tersimpan() {
    let db = postgres().await;
    let bcrypt = bcrypt::hash_with_salt("rahasia-uji", 4, *b"garam-sintetis-1")
        .expect("bcrypt")
        .format_for_version(bcrypt::Version::TwoY);
    add_user(&db, A, "siswa-lama", "siswa").await;
    db.exec(&format!("UPDATE users SET password_hash = '{bcrypt}'"))
        .await;
    let provider = LocalPasswordProvider::new(db.app().await, hasher().await);

    // Kunci baris menahan kedua penulisan hash sampai keduanya selesai mencocokkan bcrypt.
    let mut blocker = db.superuser().await;
    let mut tx = blocker.begin().await.expect("transaksi");
    sqlx::query("SELECT 1 FROM users FOR UPDATE")
        .execute(&mut *tx)
        .await
        .expect("kunci");
    let waiting = "SELECT count(*)::text FROM pg_stat_activity
                    WHERE usename = 'ezcbt_app' AND wait_event_type = 'Lock'";
    let release = async {
        while db.text(waiting).await.as_deref() != Some("2") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tx.commit().await.expect("lepas kunci");
    };
    let login = || provider.verify(A, "siswa-lama", "rahasia-uji");
    let both = async { tokio::join!(login(), login(), release) };
    let (one, two, ()) = tokio::time::timeout(Duration::from_secs(30), both)
        .await
        .expect("kedua login menunggu kunci");

    let stored = db
        .text("SELECT password_hash FROM users")
        .await
        .expect("hash");
    for result in [one, two] {
        let Verified::Account(_, password) = result.expect("verify") else {
            panic!("diharapkan cocok");
        };
        assert_eq!(password, PasswordStamp::new(stored.clone()));
    }
}

fn matched(result: Result<Verified, PortError>) -> Account {
    match result.expect("verify") {
        Verified::Account(account, _) => account,
        other => panic!("diharapkan cocok: {other:?}"),
    }
}

#[tokio::test]
async fn login_attempts_mengunci_pada_kegagalan_kelima_dalam_jendela() {
    let db = postgres().await;
    let attempts = PgLoginAttempts::new(db.app().await);
    let failures = || {
        db.text(
            "SELECT failures::text || '|' || (locked_until IS NOT NULL)::text
             FROM login_attempts WHERE tenant_id = '0193a000-0000-7000-8000-00000000a001'
               AND username = 'siswa-a'",
        )
    };

    for _ in 0..4 {
        attempts.record_failure(A, "siswa-a").await.expect("gagal");
    }
    assert_eq!(failures().await.as_deref(), Some("4|false"));
    assert!(!attempts.is_locked(A, "siswa-a").await.expect("cek"));

    // Kegagalan pertama sudah lewat 15 menit: hitungan mulai lagi dari 1.
    db.exec("UPDATE login_attempts SET first_failed_at = now() - interval '16 minutes'")
        .await;
    attempts.record_failure(A, "siswa-a").await.expect("gagal");
    assert_eq!(failures().await.as_deref(), Some("1|false"));

    for _ in 0..4 {
        attempts.record_failure(A, "siswa-a").await.expect("gagal");
    }
    assert_eq!(failures().await.as_deref(), Some("5|true"));
    assert!(attempts.is_locked(A, "siswa-a").await.expect("cek"));
    assert!(
        !attempts.is_locked(B, "siswa-a").await.expect("cek"),
        "per tenant"
    );

    // Kunci berakhir setelah 15 menit.
    db.exec("UPDATE login_attempts SET locked_until = now() - interval '1 second'")
        .await;
    assert!(!attempts.is_locked(A, "siswa-a").await.expect("cek"));

    attempts.clear(A, "siswa-a").await.expect("hapus");
    assert_eq!(failures().await, None);
}

/// Pengguna sintetis tanpa password; mengembalikan ID-nya.
async fn add_user(db: &Db, tenant: TenantId, username: &str, role: &str) -> UserId {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, id, username, password_hash, role)
         VALUES ($1, gen_random_uuid(), $2, NULL, $3) RETURNING id",
    )
    .bind(tenant.as_uuid())
    .bind(username)
    .bind(role)
    .fetch_one(&mut db.superuser().await)
    .await
    .expect("tambah pengguna");
    UserId::from_uuid(id)
}

fn new_session(user: UserId) -> NewSession {
    NewSession {
        id: SessionId::from_uuid(Uuid::now_v7()),
        user_id: user,
        refresh_hash: "hash-sintetis".to_owned(),
        device_id: Some("perangkat-uji".to_owned()),
        device_label: None,
        ttl: Duration::from_secs(60),
        client: ClientInfo::default(),
        audit: None,
    }
}

async fn active(db: &Db) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM sessions WHERE revoked_at IS NULL ORDER BY id")
        .fetch_all(&mut db.superuser().await)
        .await
        .expect("sesi aktif")
}

#[tokio::test]
async fn create_exclusive_menyisakan_tepat_satu_sesi_aktif() {
    let db = postgres().await;
    let user = add_user(&db, A, "siswa-a", "siswa").await;
    let other = add_user(&db, A, "siswa-b", "siswa").await;
    let store = PgSessionStore::new(db.app().await);

    let unrelated = new_session(other);
    store.create(A, &unrelated).await.expect("sesi lain");
    let first = new_session(user);
    store.create(A, &first).await.expect("sesi pertama");

    // Serentak dari beberapa "node": baris pengguna dikunci, tepat satu sesi tersisa.
    let attempts: Vec<NewSession> = (0..8).map(|_| new_session(user)).collect();
    let results = create_all(&store, attempts.clone()).await;
    let mut revoked: Vec<SessionId> = results.into_iter().flatten().collect();
    revoked.sort_by_key(|s| s.as_uuid());
    let mut expected: Vec<SessionId> = std::iter::once(first.id)
        .chain(attempts.iter().map(|s| s.id))
        .collect();
    let still_active = active(&db).await;
    let winner = still_active
        .iter()
        .copied()
        .find(|id| *id != unrelated.id.as_uuid())
        .expect("pemenang");
    expected.retain(|s| s.as_uuid() != winner);
    expected.sort_by_key(|s| s.as_uuid());
    assert_eq!(still_active.len(), 2, "pemenang + sesi pengguna lain");
    assert_eq!(revoked, expected, "setiap sesi lain dicabut tepat sekali");

    // `admit` menolak: tidak ada sesi baru, tidak ada yang dicabut.
    let refused = store
        .create_exclusive(A, &new_session(user), |_| async {
            Err::<(SessionAdmission, ()), PortError>(PortError::new("ditolak"))
        })
        .await;
    assert!(refused.is_err());
    assert_eq!(active(&db).await, still_active);

    // Penolakan tanpa galat juga tidak membuat sesi dan tidak mencabut apa pun.
    let (none, ()) = store
        .create_exclusive(A, &new_session(user), |_| async {
            Ok::<_, PortError>((SessionAdmission::Refuse { request: None }, ()))
        })
        .await
        .expect("ditolak");
    assert_eq!(none, vec![]);
    assert_eq!(active(&db).await, still_active);

    // Tenant lain tidak melihat pengguna ini.
    let cross = store.create_exclusive(B, &new_session(user), enter).await;
    assert!(cross.is_err());
}

/// `admit` yang selalu menerima.
async fn enter(_: LoginDevices) -> Result<(SessionAdmission, ()), PortError> {
    Ok((SessionAdmission::Enter { used: None }, ()))
}

/// Semua percobaan `create_exclusive` dijalankan serentak.
async fn create_all(store: &PgSessionStore, attempts: Vec<NewSession>) -> Vec<Vec<SessionId>> {
    let mut tasks = tokio::task::JoinSet::new();
    for session in attempts {
        let store = store.clone();
        tasks.spawn(async move {
            store
                .create_exclusive(A, &session, enter)
                .await
                .expect("create_exclusive")
                .0
        });
    }
    tasks.join_all().await
}

#[tokio::test]
async fn revoke_student_sessions_hanya_siswa_dan_batal_bila_release_gagal() {
    let db = postgres().await;
    let student = add_user(&db, A, "siswa-a", "siswa").await;
    let teacher = add_user(&db, A, "guru-a", "guru").await;
    let store = PgSessionStore::new(db.app().await);
    let (s1, s2, t1) = (
        new_session(student),
        new_session(student),
        new_session(teacher),
    );
    for session in [&s1, &s2, &t1] {
        store.create(A, session).await.expect("sesi");
    }
    let ok = || async { Ok::<(), PortError>(()) };

    // Bukan siswa, tidak ada, atau tenant lain: `None`, `release` tidak dijalankan.
    for (tenant, user) in [
        (A, teacher),
        (A, UserId::from_uuid(Uuid::now_v7())),
        (B, student),
    ] {
        let result = store
            .revoke_student_sessions(tenant, user, None, || async {
                Err::<(), PortError>(PortError::new("tidak boleh dipanggil"))
            })
            .await
            .expect("revoke");
        assert_eq!(result, None);
    }

    // `release` gagal: transaksi dibatalkan.
    let failed = store
        .revoke_student_sessions(A, student, None, || async {
            Err::<(), PortError>(PortError::new("dragonfly"))
        })
        .await;
    assert!(failed.is_err());
    assert_eq!(active(&db).await.len(), 3);

    let mut revoked = store
        .revoke_student_sessions(A, student, None, ok)
        .await
        .expect("revoke")
        .expect("siswa");
    revoked.sort_by_key(|s| s.as_uuid());
    let mut expected = vec![s1.id, s2.id];
    expected.sort_by_key(|s| s.as_uuid());
    assert_eq!(revoked, expected);
    assert_eq!(active(&db).await, vec![t1.id.as_uuid()]);
    assert!(store.is_revoked(A, s1.id).await.expect("cek"));
}

/// ADR-0021: perangkat ujian = perangkat sesi terakhir. Keluar akun tidak melepasnya, *Keluarkan
/// sesi lama* melepasnya, dan login berikutnya menetapkan perangkat baru.
#[tokio::test]
async fn perangkat_terakhir_hanya_dilepas_staf() {
    let db = postgres().await;
    let student = add_user(&db, A, "siswa-a", "siswa").await;
    let store = PgSessionStore::new(db.app().await);
    let last = |device: &'static str| {
        let store = store.clone();
        async move {
            let session = NewSession {
                device_id: Some(device.to_owned()),
                ..new_session(student)
            };
            let (_, seen) = store
                .create_exclusive(A, &session, |devices: LoginDevices| async move {
                    let seen = devices.last.map(|last| last.id);
                    Ok::<_, PortError>((SessionAdmission::Enter { used: None }, seen))
                })
                .await
                .expect("login");
            seen
        }
    };
    assert_eq!(last("perangkat-a").await, None, "login pertama");
    assert_eq!(last("perangkat-b").await.as_deref(), Some("perangkat-a"));
    // Keluar akun: sesinya dicabut, perangkatnya tetap diingat.
    db.exec("UPDATE sessions SET revoked_at = now()").await;
    assert_eq!(last("perangkat-b").await.as_deref(), Some("perangkat-b"));

    store
        .revoke_student_sessions(A, student, None, || async { Ok::<(), PortError>(()) })
        .await
        .expect("keluarkan")
        .expect("siswa");
    assert_eq!(last("perangkat-c").await, None, "dilepas staf");
    assert_eq!(last("perangkat-c").await.as_deref(), Some("perangkat-c"));
}
