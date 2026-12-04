//! Port identitas dan sesi (BE §5.7, §8). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;
use std::time::Duration;

use domain::identity::{SessionId, UserId, UserRole, UserStatus};
use domain::tenant::TenantId;

/// Galat adapter identitas; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter identitas")]
pub struct PortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl PortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Akun yang dibaca dari `users`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: UserId,
    pub username: String,
    pub role: UserRole,
    pub status: UserStatus,
}

/// Penyedia identitas (BE §5.7). Implementasi GA satu-satunya: `LocalPasswordProvider`.
pub trait IdentityProvider: Send + Sync {
    /// Akun bila username ada dan password cocok, apa pun statusnya; `None` bila tidak.
    /// Hash bcrypt asal v1.6 yang cocok di-rehash ke argon2id dalam transaksi yang sama.
    fn verify(
        &self,
        tenant: TenantId,
        username: &str,
        password: &str,
    ) -> impl Future<Output = Result<Option<Account>, PortError>> + Send;
}

/// Penghitung kegagalan login per username (BE §8.5, Q-038).
pub trait LoginRateLimiter: Send + Sync {
    fn is_locked(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> impl Future<Output = Result<bool, PortError>> + Send;

    fn record_failure(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    fn clear(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// Sesi baru: ID dan hash refresh token sudah dibuat lapisan `api` (BE §8.3).
#[derive(Debug, Clone)]
pub struct NewSession {
    pub id: SessionId,
    pub user_id: UserId,
    pub refresh_hash: String,
    pub device_id: Option<String>,
    pub device_label: Option<String>,
    /// Umur refresh token, dihitung dari jam database.
    pub ttl: Duration,
}

/// Keadaan sesi yang dikunci untuk diputuskan use case.
#[derive(Debug, Clone)]
pub struct SessionState {
    pub refresh_hash: String,
    /// `revoked_at` terisi.
    pub revoked: bool,
    /// `expires_at` sudah lewat.
    pub expired: bool,
    pub account: Account,
}

/// Perubahan yang diterapkan ke sesi yang dikunci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionUpdate {
    Keep,
    Revoke,
    Rotate { refresh_hash: String, ttl: Duration },
}

pub trait SessionStore: Send + Sync {
    fn create(
        &self,
        tenant: TenantId,
        session: &NewSession,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    /// Mengunci sesi `id` (`FOR UPDATE`), memanggil `decide`, lalu menerapkan perubahannya dalam
    /// transaksi yang sama. `None` bila sesi tidak ada.
    fn update<T, F>(
        &self,
        tenant: TenantId,
        id: SessionId,
        decide: F,
    ) -> impl Future<Output = Result<Option<T>, PortError>> + Send
    where
        T: Send,
        F: FnOnce(&SessionState) -> (SessionUpdate, T) + Send;

    /// `true` bila sesi dicabut atau tidak ada.
    fn is_revoked(
        &self,
        tenant: TenantId,
        id: SessionId,
    ) -> impl Future<Output = Result<bool, PortError>> + Send;
}

/// Kunci pencabutan `t:{tid}:revoked:{sid}` di Dragonfly (BE §8.3). Upaya terbaik.
pub trait RevocationCache: Send + Sync {
    /// Ditulis dengan TTL = sisa umur access token. Kegagalan dicatat adapter; `sessions.revoked_at`
    /// tetap menjadi sumber kebenaran saat cache tidak dapat dibaca.
    fn mark(
        &self,
        tenant: TenantId,
        id: SessionId,
        ttl: Duration,
    ) -> impl Future<Output = ()> + Send;

    /// `None` bila cache tidak dapat dibaca; pemanggil lalu memeriksa PostgreSQL.
    fn is_marked(
        &self,
        tenant: TenantId,
        id: SessionId,
    ) -> impl Future<Output = Option<bool>> + Send;
}
