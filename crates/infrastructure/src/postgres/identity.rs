//! Repository identitas (BE §8): `users`, `sessions`, `login_attempts`, `login_logs`, semuanya lewat
//! [`TenantTx`].

use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;

use application::ports::audit::AuditEntry;
use application::ports::identity::{
    Account, IdentityProvider, LoginDevices, LoginLogs, LoginRecord, NewSession, PasswordStamp,
    PortError, SessionAdmission, SessionDevices, SessionState, SessionStore, SessionUpdate,
    Verified,
};
use application::ports::notifications::{NewNotification, NotificationLog};
use domain::audit::LoginOutcome;
use domain::identity::{
    LOGIN_FAILURE_WINDOW, LOGIN_LOCK, LOGIN_MAX_FAILURES, SessionId, UserId, UserRole, UserStatus,
};
use domain::tenant::TenantId;
use sqlx::PgPool;

use super::audit::{insert_audit_entry, insert_login_record};
use super::{PgTenantUnitOfWork, TenantTx, devices, notifications};
use crate::password::{PasswordHasher, Verification};

fn port(err: impl std::error::Error + Send + Sync + 'static) -> PortError {
    PortError::new(err)
}

fn secs(duration: Duration) -> f64 {
    duration.as_secs_f64()
}

/// `IdentityProvider` GA (BE §5.7): username + password di tabel `users`.
#[derive(Clone)]
pub struct LocalPasswordProvider {
    uow: PgTenantUnitOfWork,
    hasher: PasswordHasher,
}

impl LocalPasswordProvider {
    /// Pool harus terhubung sebagai `ezcbt_app`.
    pub fn new(pool: PgPool, hasher: PasswordHasher) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
            hasher,
        }
    }
}

impl IdentityProvider for LocalPasswordProvider {
    async fn verify(
        &self,
        tenant: TenantId,
        username: &str,
        password: &str,
    ) -> Result<Verified, PortError> {
        loop {
            let mut tx = self.uow.begin(tenant).await.map_err(port)?;
            let row = sqlx::query!(
                r#"SELECT id, username, password_hash, role, status
                   FROM users WHERE tenant_id = $1 AND username = $2"#,
                tenant.as_uuid(),
                username
            )
            .fetch_optional(tx.conn())
            .await
            .map_err(port)?;
            // Koneksi dilepas sebelum hash berjalan: verifikasi bisa menunggu semaphore.
            tx.commit().await.map_err(port)?;

            let stored = row.as_ref().and_then(|r| r.password_hash.clone());
            let verification = self
                .hasher
                .verify(password.to_owned(), stored.clone())
                .await
                .map_err(port)?;
            // Akun tanpa password (OIDC, BE §5.7) tidak pernah cocok dan bukan salah ketik password.
            let (Some(row), Some(stored)) = (row, stored) else {
                return Ok(Verified::Unknown);
            };
            let current = match verification {
                Verification::Mismatch => {
                    return Ok(Verified::WrongPassword(UserId::from_uuid(row.id)));
                }
                Verification::Match => stored,
                Verification::MatchRehashed(new_hash) => {
                    // Hanya mengganti hash bcrypt yang baru saja diverifikasi (BE §8.1 langkah 3).
                    let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                    let replaced = sqlx::query!(
                        r#"UPDATE users SET password_hash = $3, updated_at = now()
                           WHERE tenant_id = $1 AND id = $2 AND password_hash = $4"#,
                        tenant.as_uuid(),
                        row.id,
                        new_hash,
                        stored
                    )
                    .execute(tx.conn())
                    .await
                    .map_err(port)?;
                    tx.commit().await.map_err(port)?;
                    if replaced.rows_affected() == 0 {
                        // Login lain lebih dulu menggantinya, atau passwordnya baru diganti.
                        continue;
                    }
                    new_hash
                }
            };
            let account = Account {
                id: UserId::from_uuid(row.id),
                username: row.username,
                role: UserRole::parse(&row.role).map_err(port)?,
                status: UserStatus::parse(&row.status).map_err(port)?,
            };
            return Ok(Verified::Account(account, PasswordStamp::new(current)));
        }
    }
}

/// `sessions` (BE §8.3).
#[derive(Clone)]
pub struct PgSessionStore {
    uow: PgTenantUnitOfWork,
}

impl PgSessionStore {
    /// Pool harus terhubung sebagai `ezcbt_app`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }

    async fn begin(&self, tenant: TenantId) -> Result<TenantTx<'static>, PortError> {
        self.uow.begin(tenant).await.map_err(port)
    }
}

/// Menulis sesi baru beserta baris `login_logs` `success` dan entri audit login (BE §8.1 langkah 6
/// dan 7) di transaksi `tx`. `clock_timestamp()`: urutan sesi satu siswa mengikuti kunci baris
/// penggunanya, bukan awal transaksi, sehingga sesi terakhir selalu yang aktif (ADR-0021).
async fn insert_session(tx: &mut TenantTx<'_>, session: &NewSession) -> Result<(), PortError> {
    sqlx::query!(
        r#"INSERT INTO sessions (tenant_id, id, user_id, refresh_token_hash, device_id,
                                 device_label, created_at, expires_at)
           VALUES ($1, $2, $3, $4, $5, $6, clock_timestamp(),
                   now() + make_interval(secs => $7))"#,
        tx.tenant_id().as_uuid(),
        session.id.as_uuid(),
        session.user_id.as_uuid(),
        session.refresh_hash,
        session.device_id,
        session.device_label,
        secs(session.ttl)
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    let record = LoginRecord {
        user_id: session.user_id,
        session_id: Some(session.id),
        outcome: LoginOutcome::Success,
        client: session.client.clone(),
        device_id: session.device_id.clone(),
        device_label: session.device_label.clone(),
    };
    insert_login_record(tx, &record).await.map_err(port)?;
    if let Some(entry) = &session.audit {
        insert_audit_entry(tx, entry).await.map_err(port)?;
    }
    Ok(())
}

impl SessionStore for PgSessionStore {
    async fn create(&self, tenant: TenantId, session: &NewSession) -> Result<(), PortError> {
        let mut tx = self.begin(tenant).await?;
        insert_session(&mut tx, session).await?;
        tx.commit().await.map_err(port)
    }

    async fn update<T, F>(
        &self,
        tenant: TenantId,
        id: SessionId,
        decide: F,
    ) -> Result<Option<T>, PortError>
    where
        T: Send,
        F: FnOnce(&SessionState) -> (SessionUpdate, T) + Send,
    {
        let mut tx = self.begin(tenant).await?;
        let row = sqlx::query!(
            r#"SELECT s.refresh_token_hash,
                      s.revoked_at IS NOT NULL AS "revoked!",
                      s.expires_at <= now() AS "expired!",
                      u.id, u.username, u.role, u.status
               FROM sessions s
               JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
               WHERE s.tenant_id = $1 AND s.id = $2
               FOR UPDATE OF s"#,
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let state = SessionState {
            refresh_hash: row.refresh_token_hash,
            revoked: row.revoked,
            expired: row.expired,
            account: Account {
                id: UserId::from_uuid(row.id),
                username: row.username,
                role: UserRole::parse(&row.role).map_err(port)?,
                status: UserStatus::parse(&row.status).map_err(port)?,
            },
        };
        let (update, out) = decide(&state);
        match update {
            SessionUpdate::Keep => {}
            SessionUpdate::Revoke => {
                sqlx::query!(
                    r#"UPDATE sessions SET revoked_at = coalesce(revoked_at, now())
                       WHERE tenant_id = $1 AND id = $2"#,
                    tenant.as_uuid(),
                    id.as_uuid()
                )
                .execute(tx.conn())
                .await
                .map_err(port)?;
            }
            SessionUpdate::Rotate { refresh_hash, ttl } => {
                sqlx::query!(
                    r#"UPDATE sessions
                       SET refresh_token_hash = $3, refreshed_at = now(),
                           expires_at = now() + make_interval(secs => $4)
                       WHERE tenant_id = $1 AND id = $2"#,
                    tenant.as_uuid(),
                    id.as_uuid(),
                    refresh_hash,
                    secs(ttl)
                )
                .execute(tx.conn())
                .await
                .map_err(port)?;
            }
        }
        tx.commit().await.map_err(port)?;
        Ok(Some(out))
    }

    async fn is_revoked(&self, tenant: TenantId, id: SessionId) -> Result<bool, PortError> {
        let mut tx = self.begin(tenant).await?;
        let active = sqlx::query_scalar!(
            r#"SELECT revoked_at IS NULL AS "active!" FROM sessions
               WHERE tenant_id = $1 AND id = $2"#,
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(active != Some(true))
    }

    async fn create_exclusive<T, E, F, Fut>(
        &self,
        tenant: TenantId,
        session: &NewSession,
        admit: F,
    ) -> Result<(Vec<SessionId>, T), E>
    where
        T: Send,
        E: From<PortError> + Send,
        F: FnOnce(LoginDevices) -> Fut + Send,
        Fut: Future<Output = Result<(SessionAdmission, T), E>> + Send,
    {
        let mut tx = self.begin(tenant).await?;
        // Login serentak akun yang sama mengantre di sini, di semua node.
        let password = sqlx::query_scalar!(
            "SELECT password_hash FROM users WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
            tenant.as_uuid(),
            session.user_id.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        let state = devices::login_devices(
            &mut tx,
            session.user_id,
            password.map(PasswordStamp::new),
            session.device_id.as_deref(),
        )
        .await?;
        // Galat → transaksi dibatalkan saat `tx` dilepas.
        let (admission, out) = admit(state).await?;
        let used = match admission {
            SessionAdmission::Enter { used } => used,
            SessionAdmission::Refuse { request } => {
                if let Some(request) = request {
                    devices::insert_request(&mut tx, &request).await?;
                    tx.commit().await.map_err(port)?;
                }
                return Ok((Vec::new(), out));
            }
        };
        if let Some(request) = used {
            devices::use_request(&mut tx, request).await?;
        }
        insert_session(&mut tx, session).await?;
        let revoked = sqlx::query_scalar!(
            r#"UPDATE sessions SET revoked_at = now()
               WHERE tenant_id = $1 AND user_id = $2 AND id <> $3
                 AND revoked_at IS NULL AND expires_at > now()
               RETURNING id"#,
            tenant.as_uuid(),
            session.user_id.as_uuid(),
            session.id.as_uuid()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        let revoked = revoked.into_iter().map(SessionId::from_uuid).collect();
        Ok((revoked, out))
    }

    async fn revoke_student_sessions<E, F, Fut>(
        &self,
        tenant: TenantId,
        user: UserId,
        audit: Option<&AuditEntry>,
        release: F,
    ) -> Result<Option<Vec<SessionId>>, E>
    where
        E: From<PortError> + Send,
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = Result<(), E>> + Send,
    {
        let mut tx = self.begin(tenant).await?;
        let role = sqlx::query_scalar!(
            "SELECT role FROM users WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
            tenant.as_uuid(),
            user.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        if role.as_deref() != Some(UserRole::Siswa.as_str()) {
            return Ok(None);
        }
        let revoked = revoke_all(&mut tx, user).await.map_err(port)?;
        devices::release_device(&mut tx, user).await?;
        if let Some(entry) = audit {
            insert_audit_entry(&mut tx, entry).await.map_err(port)?;
        }
        // Di bawah kunci baris yang sama dengan login, agar login yang mengantre melihat kunci
        // `session` yang sudah dilepas.
        release().await?;
        tx.commit().await.map_err(port)?;
        Ok(Some(revoked))
    }
}

/// Mencabut semua sesi aktif `user` dan mengembalikan ID-nya.
pub(super) async fn revoke_all(
    tx: &mut TenantTx<'_>,
    user: UserId,
) -> Result<Vec<SessionId>, sqlx::Error> {
    let revoked = sqlx::query_scalar!(
        r#"UPDATE sessions SET revoked_at = now()
               WHERE tenant_id = $1 AND user_id = $2
                 AND revoked_at IS NULL AND expires_at > now()
               RETURNING id"#,
        tx.tenant_id().as_uuid(),
        user.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(revoked.into_iter().map(SessionId::from_uuid).collect())
}

impl SessionDevices for PgSessionStore {
    async fn device(&self, tenant: TenantId, id: SessionId) -> Result<Option<String>, PortError> {
        let mut tx = self.begin(tenant).await?;
        let device = sqlx::query_scalar!(
            "SELECT device_id FROM sessions WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(device.flatten())
    }
}

impl LoginLogs for PgSessionStore {
    async fn record_failure(&self, tenant: TenantId, record: &LoginRecord) {
        let result = async {
            let mut tx = self.begin(tenant).await?;
            insert_login_record(&mut tx, record).await.map_err(port)?;
            tx.commit().await.map_err(port)
        }
        .await;
        if let Err(err) = result {
            tracing::error!(
                error = ?err,
                outcome = record.outcome.as_str(),
                "login gagal tidak tercatat di login_logs"
            );
        }
    }
}

impl NotificationLog for PgSessionStore {
    async fn record(&self, tenant: TenantId, notification: &NewNotification) {
        notifications::record(&self.uow, tenant, notification).await;
    }
}

/// Username yang terkunci di `login_attempts`, di antara `usernames`.
pub(super) async fn locked_attempts(
    tx: &mut TenantTx<'_>,
    usernames: &[String],
) -> Result<HashSet<String>, sqlx::Error> {
    let locked = sqlx::query_scalar!(
        "SELECT username FROM login_attempts
          WHERE tenant_id = $1 AND username = ANY($2) AND locked_until > now()",
        tx.tenant_id().as_uuid(),
        usernames
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(locked.into_iter().collect())
}

/// Menghapus hitungan `usernames` di `login_attempts`.
pub(super) async fn clear_attempts(
    tx: &mut TenantTx<'_>,
    usernames: &[String],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM login_attempts WHERE tenant_id = $1 AND username = ANY($2)",
        tx.tenant_id().as_uuid(),
        usernames
    )
    .execute(tx.conn())
    .await
    .map(|_| ())
}

/// Cadangan rate limit login di `login_attempts` saat Dragonfly tidak tersedia (BE §8.5, Q-038).
#[derive(Clone)]
pub struct PgLoginAttempts {
    uow: PgTenantUnitOfWork,
}

impl PgLoginAttempts {
    /// Pool harus terhubung sebagai `ezcbt_app`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }

    pub async fn is_locked(&self, tenant: TenantId, username: &str) -> Result<bool, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let locked = sqlx::query_scalar!(
            r#"SELECT locked_until > now() AS "locked!" FROM login_attempts
               WHERE tenant_id = $1 AND username = $2 AND locked_until IS NOT NULL"#,
            tenant.as_uuid(),
            username
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(locked == Some(true))
    }

    /// Username yang terkunci di antara `usernames`.
    pub async fn locked(
        &self,
        tenant: TenantId,
        usernames: &[String],
    ) -> Result<HashSet<String>, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let locked = locked_attempts(&mut tx, usernames).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(locked)
    }

    /// Username semua akun tenant.
    pub async fn usernames(&self, tenant: TenantId) -> Result<Vec<String>, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let usernames = sqlx::query_scalar!(
            "SELECT username FROM users WHERE tenant_id = $1",
            tenant.as_uuid()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(usernames)
    }

    /// Kegagalan di luar jendela memulai hitungan baru; kegagalan ke-5 mengunci.
    pub async fn record_failure(&self, tenant: TenantId, username: &str) -> Result<(), PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        sqlx::query!(
            r#"INSERT INTO login_attempts AS a (tenant_id, username, failures, first_failed_at)
               VALUES ($1, $2, 1, now())
               ON CONFLICT (tenant_id, username) DO UPDATE SET
                   failures = CASE WHEN a.first_failed_at <= now() - make_interval(secs => $3)
                                   THEN 1 ELSE a.failures + 1 END,
                   first_failed_at = CASE WHEN a.first_failed_at <= now() - make_interval(secs => $3)
                                          THEN now() ELSE a.first_failed_at END,
                   locked_until = CASE
                       WHEN a.first_failed_at > now() - make_interval(secs => $3)
                            AND a.failures + 1 >= $4
                       THEN now() + make_interval(secs => $5)
                       ELSE NULL END"#,
            tenant.as_uuid(),
            username,
            secs(LOGIN_FAILURE_WINDOW),
            i32::try_from(LOGIN_MAX_FAILURES).map_err(port)?,
            secs(LOGIN_LOCK)
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)
    }

    pub async fn clear(&self, tenant: TenantId, username: &str) -> Result<(), PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        sqlx::query!(
            "DELETE FROM login_attempts WHERE tenant_id = $1 AND username = $2",
            tenant.as_uuid(),
            username
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)
    }
}
