//! Pengguna platform, sesi login konsol, dan sesi impersonasi lewat role `ezcbt_platform` (BE §5.5;
//! F0-18, Q-099, Q-101, Q-103).

use std::time::Duration;

use application::ports::audit::PlatformAuditEntry;
use application::ports::platform::{
    ChangeUserOutcome, LoginLimits, NewImpersonation, NewPlatformUser, PlatformCredential,
    PlatformIdentity, PlatformPortError, PlatformUser, PlatformUserStore, PlatformVerified,
    RotateOutcome,
};
use domain::platform::{
    MIN_ACTIVE_SUPER_ADMINS, PlatformRole, PlatformSessionId, PlatformUserId, PlatformUserStatus,
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::audit::insert_platform_audit_entry;
use crate::password::{PasswordHasher, Verification};

fn port(error: impl std::error::Error + Send + Sync + 'static) -> PlatformPortError {
    PlatformPortError::new(error)
}

fn secs(duration: Duration) -> f64 {
    duration.as_secs_f64()
}

struct UserRow {
    id: Uuid,
    username: String,
    role: String,
    status: String,
}

impl UserRow {
    fn parse(self) -> Result<PlatformUser, PlatformPortError> {
        Ok(PlatformUser {
            id: PlatformUserId::from_uuid(self.id),
            username: self.username,
            role: PlatformRole::parse(&self.role).map_err(port)?,
            status: PlatformUserStatus::parse(&self.status).map_err(port)?,
        })
    }
}

/// Pemeriksa kredensial pengguna platform (Q-099). Pool harus terhubung sebagai `ezcbt_platform`.
#[derive(Clone)]
pub struct PgPlatformIdentity {
    pool: PgPool,
    hasher: PasswordHasher,
}

impl PgPlatformIdentity {
    pub fn new(pool: PgPool, hasher: PasswordHasher) -> Self {
        Self { pool, hasher }
    }
}

impl PlatformIdentity for PgPlatformIdentity {
    async fn verify(
        &self,
        username: &str,
        password: String,
    ) -> Result<PlatformVerified, PlatformPortError> {
        let row = sqlx::query!(
            r#"SELECT id, username, password_hash, role, status, locked_until
                 FROM platform_users WHERE username = $1"#,
            username
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(port)?;
        // Username yang tidak ada tetap menjalankan satu verifikasi pembanding.
        let verification = self
            .hasher
            .verify(password, row.as_ref().map(|row| row.password_hash.clone()))
            .await
            .map_err(port)?;
        let Some(row) = row else {
            return Ok(PlatformVerified::Unknown);
        };
        let credential = PlatformCredential {
            locked_until: row.locked_until,
            user: UserRow {
                id: row.id,
                username: row.username,
                role: row.role,
                status: row.status,
            }
            .parse()?,
        };
        Ok(match verification {
            Verification::Mismatch => PlatformVerified::Mismatch(credential),
            // Hash pengguna platform selalu argon2id; bcrypt tidak pernah ditulis ke sini.
            Verification::Match | Verification::MatchRehashed(_) => {
                PlatformVerified::Match(credential)
            }
        })
    }
}

/// Implementasi [`PlatformUserStore`]. Pool harus terhubung sebagai `ezcbt_platform`.
#[derive(Clone)]
pub struct PgPlatformUsers {
    pool: PgPool,
}

impl PgPlatformUsers {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Perubahan pengguna platform diserialkan: mode ini bentrok dengan dirinya sendiri tetapi tidak
/// dengan pembacaan, sehingga dua penurunan Super Admin tidak dapat lolos pemeriksaan minimal
/// bersama-sama.
async fn lock_users(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query!("LOCK TABLE platform_users IN SHARE ROW EXCLUSIVE MODE")
        .execute(conn)
        .await
        .map(|_| ())
}

struct Target {
    id: Uuid,
    role: PlatformRole,
    status: PlatformUserStatus,
}

async fn target(
    conn: &mut PgConnection,
    username: &str,
) -> Result<Option<Target>, PlatformPortError> {
    let row = sqlx::query!(
        "SELECT id, role, status FROM platform_users WHERE username = $1",
        username
    )
    .fetch_optional(conn)
    .await
    .map_err(port)?;
    row.map(|row| {
        Ok(Target {
            id: row.id,
            role: PlatformRole::parse(&row.role).map_err(port)?,
            status: PlatformUserStatus::parse(&row.status).map_err(port)?,
        })
    })
    .transpose()
}

/// `true` bila menonaktifkan atau menurunkan `target` membuat Super Admin aktif kurang dari
/// [`MIN_ACTIVE_SUPER_ADMINS`] (PRD 3.4).
async fn below_minimum(conn: &mut PgConnection, target: &Target) -> Result<bool, sqlx::Error> {
    if target.role != PlatformRole::SuperAdmin || target.status != PlatformUserStatus::Active {
        return Ok(false);
    }
    let active = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM platform_users
            WHERE role = 'super_admin_platform' AND status = 'active'"#
    )
    .fetch_one(conn)
    .await?;
    Ok(active - 1 < MIN_ACTIVE_SUPER_ADMINS)
}

impl PlatformUserStore for PgPlatformUsers {
    async fn user(&self, id: PlatformUserId) -> Result<Option<PlatformUser>, PlatformPortError> {
        sqlx::query_as!(
            UserRow,
            "SELECT id, username, role, status FROM platform_users WHERE id = $1",
            id.as_uuid()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(port)?
        .map(UserRow::parse)
        .transpose()
    }

    async fn record_login_failure(
        &self,
        id: PlatformUserId,
        limits: LoginLimits,
        audit: &PlatformAuditEntry,
    ) -> Result<(), PlatformPortError> {
        let mut tx = self.pool.begin().await.map_err(port)?;
        // Hitungan mulai lagi dari 1 bila kegagalan terakhir di luar jendela atau kunci sudah
        // berakhir (AUTH-02).
        sqlx::query!(
            r#"WITH next AS (
                   SELECT id,
                          CASE WHEN last_failed_login_at IS NULL
                                 OR last_failed_login_at <= now() - make_interval(secs => $2)
                                 OR locked_until <= now()
                               THEN 1
                               ELSE least(failed_login_count + 1, 32767)
                          END AS count
                     FROM platform_users WHERE id = $1 FOR UPDATE)
               UPDATE platform_users p
                  SET failed_login_count = next.count::smallint,
                      last_failed_login_at = now(),
                      locked_until = CASE WHEN next.count >= $3
                                          THEN now() + make_interval(secs => $4)
                                     END,
                      updated_at = now()
                 FROM next WHERE p.id = next.id"#,
            id.as_uuid(),
            secs(limits.window),
            i32::try_from(limits.max_failures).unwrap_or(i32::MAX),
            secs(limits.lock),
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        insert_platform_audit_entry(&mut tx, audit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)
    }

    async fn create_session(
        &self,
        id: PlatformSessionId,
        user: PlatformUserId,
        refresh_hash: &str,
        ttl: Duration,
        audit: &PlatformAuditEntry,
    ) -> Result<(), PlatformPortError> {
        let mut tx = self.pool.begin().await.map_err(port)?;
        sqlx::query!(
            r#"UPDATE platform_users
                  SET failed_login_count = 0, last_failed_login_at = NULL, locked_until = NULL,
                      updated_at = now()
                WHERE id = $1"#,
            user.as_uuid()
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        sqlx::query!(
            r#"INSERT INTO platform_sessions (id, platform_user_id, refresh_token_hash, expires_at)
               VALUES ($1, $2, $3, now() + make_interval(secs => $4))"#,
            id.as_uuid(),
            user.as_uuid(),
            refresh_hash,
            secs(ttl),
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        insert_platform_audit_entry(&mut tx, audit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)
    }

    async fn rotate_session(
        &self,
        id: PlatformSessionId,
        presented_hash: &str,
        next_hash: &str,
        ttl: Duration,
    ) -> Result<RotateOutcome, PlatformPortError> {
        let mut tx = self.pool.begin().await.map_err(port)?;
        let row = sqlx::query!(
            r#"SELECT s.refresh_token_hash = $2 AS "matches!",
                      s.revoked_at IS NULL AND s.expires_at > now() AS "alive!",
                      u.id, u.username, u.role, u.status
                 FROM platform_sessions s
                 JOIN platform_users u ON u.id = s.platform_user_id
                WHERE s.id = $1
                  FOR UPDATE OF s"#,
            id.as_uuid(),
            presented_hash
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(port)?;
        let Some(row) = row.filter(|row| row.alive) else {
            return Ok(RotateOutcome::Dead);
        };
        let user = UserRow {
            id: row.id,
            username: row.username,
            role: row.role,
            status: row.status,
        }
        .parse()?;
        // Refresh token lama dipakai lagi (pencurian) atau akun dinonaktifkan: sesi dicabut.
        if !row.matches || user.status != PlatformUserStatus::Active {
            sqlx::query!(
                "UPDATE platform_sessions SET revoked_at = now() WHERE id = $1",
                id.as_uuid()
            )
            .execute(&mut *tx)
            .await
            .map_err(port)?;
            tx.commit().await.map_err(port)?;
            return Ok(RotateOutcome::Revoked);
        }
        sqlx::query!(
            r#"UPDATE platform_sessions
                  SET refresh_token_hash = $2, refreshed_at = now(),
                      expires_at = now() + make_interval(secs => $3)
                WHERE id = $1"#,
            id.as_uuid(),
            next_hash,
            secs(ttl),
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(RotateOutcome::Rotated(user))
    }

    async fn revoke_session(&self, id: PlatformSessionId) -> Result<(), PlatformPortError> {
        sqlx::query!(
            "UPDATE platform_sessions SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL",
            id.as_uuid()
        )
        .execute(&self.pool)
        .await
        .map_err(port)?;
        Ok(())
    }

    async fn active_session(
        &self,
        id: PlatformSessionId,
    ) -> Result<Option<PlatformUser>, PlatformPortError> {
        sqlx::query_as!(
            UserRow,
            r#"SELECT u.id, u.username, u.role, u.status
                 FROM platform_sessions s
                 JOIN platform_users u ON u.id = s.platform_user_id
                WHERE s.id = $1 AND s.revoked_at IS NULL AND s.expires_at > now()
                  AND u.status = 'active'"#,
            id.as_uuid()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(port)?
        .map(UserRow::parse)
        .transpose()
    }

    async fn add_user(
        &self,
        new: &NewPlatformUser,
        audit: &PlatformAuditEntry,
    ) -> Result<ChangeUserOutcome, PlatformPortError> {
        let mut tx = self.pool.begin().await.map_err(port)?;
        lock_users(&mut tx).await.map_err(port)?;
        let inserted = sqlx::query!(
            r#"INSERT INTO platform_users (id, username, password_hash, role)
               VALUES ($1, $2, $3, $4)
               ON CONFLICT (username) DO NOTHING"#,
            new.id.as_uuid(),
            new.username,
            new.password_hash,
            new.role.as_str(),
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?
        .rows_affected();
        if inserted == 0 {
            return Ok(ChangeUserOutcome::Duplicate);
        }
        insert_platform_audit_entry(&mut tx, audit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(ChangeUserOutcome::Changed)
    }

    async fn set_role(
        &self,
        username: &str,
        role: PlatformRole,
        audit: &PlatformAuditEntry,
    ) -> Result<ChangeUserOutcome, PlatformPortError> {
        let mut tx = self.pool.begin().await.map_err(port)?;
        lock_users(&mut tx).await.map_err(port)?;
        let Some(target) = target(&mut tx, username).await? else {
            return Ok(ChangeUserOutcome::NotFound);
        };
        if target.role == role {
            return Ok(ChangeUserOutcome::Unchanged);
        }
        if below_minimum(&mut tx, &target).await.map_err(port)? {
            return Ok(ChangeUserOutcome::MinSuperAdmins);
        }
        sqlx::query!(
            "UPDATE platform_users SET role = $2, updated_at = now() WHERE id = $1",
            target.id,
            role.as_str()
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        insert_platform_audit_entry(&mut tx, audit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(ChangeUserOutcome::Changed)
    }

    async fn deactivate(
        &self,
        username: &str,
        audit: &PlatformAuditEntry,
    ) -> Result<ChangeUserOutcome, PlatformPortError> {
        let mut tx = self.pool.begin().await.map_err(port)?;
        lock_users(&mut tx).await.map_err(port)?;
        let Some(target) = target(&mut tx, username).await? else {
            return Ok(ChangeUserOutcome::NotFound);
        };
        if target.status == PlatformUserStatus::Inactive {
            return Ok(ChangeUserOutcome::Unchanged);
        }
        if below_minimum(&mut tx, &target).await.map_err(port)? {
            return Ok(ChangeUserOutcome::MinSuperAdmins);
        }
        sqlx::query!(
            "UPDATE platform_users SET status = 'inactive', updated_at = now() WHERE id = $1",
            target.id
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        sqlx::query!(
            r#"UPDATE platform_sessions SET revoked_at = now()
                WHERE platform_user_id = $1 AND revoked_at IS NULL"#,
            target.id
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        insert_platform_audit_entry(&mut tx, audit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(ChangeUserOutcome::Changed)
    }

    async fn start_impersonation(
        &self,
        session: &NewImpersonation,
        audit: &PlatformAuditEntry,
    ) -> Result<(), PlatformPortError> {
        let mut tx = self.pool.begin().await.map_err(port)?;
        sqlx::query!(
            r#"INSERT INTO impersonation_sessions (id, platform_user_id, tenant_id, reason,
                                                   started_at, ends_at, ip)
               VALUES ($1, $2, $3, $4, $5, $6, $7::text::inet)"#,
            session.id.as_uuid(),
            session.platform_user.as_uuid(),
            session.tenant.as_uuid(),
            session.reason,
            session.started_at,
            session.ends_at,
            session.ip.map(|ip| ip.to_string()),
        )
        .execute(&mut *tx)
        .await
        .map_err(port)?;
        insert_platform_audit_entry(&mut tx, audit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)
    }
}
