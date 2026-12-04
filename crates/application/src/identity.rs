//! Login, refresh, logout, dan pemeriksaan sesi (BE §8.1, §8.3, §8.5; PRD AUTH-01, 02, 09).
//!
//! Token tidak dibuat di sini: lapisan `api` menerbitkan token dan memberikan hash refresh token
//! kepada use case. Langkah 5 (`SessionRegistry`, F0-11), aktivasi peran
//! (F0-16), dan `login_logs` (F0-22) belum ada.

use std::time::Duration;

use domain::identity::{SessionId, UserStatus, looks_like_password_hash};
use domain::tenant::TenantId;
use serde_json::Value;
use shared::error::{AppError, DenyReason, FieldError, UnauthorizedCode};

use crate::ports::identity::{
    Account, IdentityProvider, LoginRateLimiter, NewSession, PortError, RevocationCache,
    SessionStore, SessionUpdate,
};

impl From<PortError> for AppError {
    fn from(err: PortError) -> Self {
        AppError::internal(err)
    }
}

fn deny(reason: DenyReason) -> AppError {
    AppError::Forbidden {
        reason,
        details: Value::Null,
    }
}

fn unauthorized(code: UnauthorizedCode) -> AppError {
    AppError::Unauthorized { code }
}

#[derive(Debug, Clone)]
pub struct LoginCmd {
    pub username: String,
    pub password: String,
    pub device_id: Option<String>,
    pub device_label: Option<String>,
}

/// `POST /auth/login` (BE §8.1).
#[derive(Clone)]
pub struct Login<I, L, S> {
    identity: I,
    limiter: L,
    sessions: S,
}

impl<I: IdentityProvider, L: LoginRateLimiter, S: SessionStore> Login<I, L, S> {
    pub fn new(identity: I, limiter: L, sessions: S) -> Self {
        Self {
            identity,
            limiter,
            sessions,
        }
    }

    /// `issue` dipanggil sekali setelah akun lolos semua pemeriksaan: lapisan `api` menerbitkan
    /// refresh token untuk akun itu dan mengembalikan ID sesi + hash-nya beserta token (`T`).
    pub async fn execute<T>(
        &self,
        tenant: TenantId,
        cmd: LoginCmd,
        issue: impl FnOnce(&Account) -> Result<(NewSessionSecrets, T), AppError> + Send,
    ) -> Result<(Account, T), AppError> {
        let required: Vec<FieldError> = [("username", &cmd.username), ("password", &cmd.password)]
            .into_iter()
            .filter(|(_, value)| value.is_empty())
            .map(|(field, _)| FieldError {
                field: field.to_owned(),
                code: "required".to_owned(),
            })
            .collect();
        if !required.is_empty() {
            return Err(AppError::validation(required));
        }

        // Langkah 2: selama terkunci, password benar pun ditolak (Q-038).
        if self.limiter.is_locked(tenant, &cmd.username).await? {
            return Err(deny(DenyReason::AccountLocked));
        }
        // Langkah 3. Input berbentuk hash tidak pernah diverifikasi (SEC-009).
        let verified = if looks_like_password_hash(&cmd.password) {
            None
        } else {
            self.identity
                .verify(tenant, &cmd.username, &cmd.password)
                .await?
        };
        let Some(account) = verified else {
            self.limiter.record_failure(tenant, &cmd.username).await?;
            return Err(unauthorized(UnauthorizedCode::InvalidCredentials));
        };
        // Langkah 4 (Q-029).
        match account.status {
            UserStatus::Active => {}
            UserStatus::Inactive => return Err(unauthorized(UnauthorizedCode::InvalidCredentials)),
            UserStatus::BlockedViolation => {
                return Err(deny(DenyReason::AccountBlockedViolation));
            }
        }

        self.limiter.clear(tenant, &cmd.username).await?;
        let (session, issued) = issue(&account)?;
        self.sessions
            .create(
                tenant,
                &NewSession {
                    id: session.id,
                    user_id: account.id,
                    refresh_hash: session.refresh_hash,
                    device_id: cmd.device_id,
                    device_label: cmd.device_label,
                    ttl: session.ttl,
                },
            )
            .await?;
        Ok((account, issued))
    }
}

/// ID sesi dan hash refresh token yang diterbitkan lapisan `api` untuk akun yang lolos login.
#[derive(Debug, Clone)]
pub struct NewSessionSecrets {
    pub id: SessionId,
    pub refresh_hash: String,
    pub ttl: Duration,
}

/// Refresh token yang dibawa klien (tanda tangan dan `exp` sudah diperiksa lapisan `api`).
#[derive(Debug, Clone)]
pub struct PresentedRefresh {
    pub session: SessionId,
    pub hash: String,
}

/// Refresh token pengganti.
#[derive(Debug, Clone)]
pub struct RotatedRefresh {
    pub hash: String,
    pub ttl: Duration,
}

/// Hasil keputusan refresh di dalam transaksi sesi.
enum Refreshed {
    Rotated(Account),
    /// Dicabut oleh refresh ini (pemakaian ulang atau akun tidak aktif).
    Revoked,
    /// Sudah dicabut atau kedaluwarsa sebelumnya.
    Dead,
}

/// `POST /auth/refresh`, `POST /auth/logout`, dan pemeriksaan pencabutan oleh extractor `Principal`
/// (BE §8.3).
#[derive(Clone)]
pub struct Sessions<S, R> {
    sessions: S,
    revocations: R,
}

impl<S: SessionStore, R: RevocationCache> Sessions<S, R> {
    pub fn new(sessions: S, revocations: R) -> Self {
        Self {
            sessions,
            revocations,
        }
    }

    /// Rotasi refresh token dan deteksi pemakaian ulang. Sesi yang dicabut di sini juga ditandai di
    /// cache pencabutan selama `access_ttl` (umur penuh access token), agar access token yang
    /// sudah terbit untuk sesi itu langsung ditolak.
    pub async fn refresh(
        &self,
        tenant: TenantId,
        presented: PresentedRefresh,
        next: RotatedRefresh,
        access_ttl: Duration,
    ) -> Result<Account, AppError> {
        let outcome = self
            .sessions
            .update(tenant, presented.session, |state| {
                if state.revoked || state.expired {
                    (SessionUpdate::Keep, Refreshed::Dead)
                } else if state.refresh_hash != presented.hash {
                    // Token lama dipakai lagi: anggap dicuri, cabut sesinya.
                    (SessionUpdate::Revoke, Refreshed::Revoked)
                } else if state.account.status != UserStatus::Active {
                    (SessionUpdate::Revoke, Refreshed::Revoked)
                } else {
                    let rotate = SessionUpdate::Rotate {
                        refresh_hash: next.hash,
                        ttl: next.ttl,
                    };
                    (rotate, Refreshed::Rotated(state.account.clone()))
                }
            })
            .await?;
        match outcome {
            Some(Refreshed::Rotated(account)) => Ok(account),
            Some(Refreshed::Revoked) => {
                self.revocations
                    .mark(tenant, presented.session, access_ttl)
                    .await;
                Err(unauthorized(UnauthorizedCode::SessionRevoked))
            }
            Some(Refreshed::Dead) | None => Err(unauthorized(UnauthorizedCode::SessionRevoked)),
        }
    }

    /// Mencabut sesi. `access_ttl` = sisa umur access token yang dipakai.
    pub async fn logout(
        &self,
        tenant: TenantId,
        session: SessionId,
        access_ttl: Duration,
    ) -> Result<(), AppError> {
        self.sessions
            .update(tenant, session, |_| (SessionUpdate::Revoke, ()))
            .await?;
        self.revocations.mark(tenant, session, access_ttl).await;
        Ok(())
    }

    /// `session_revoked` bila sesi sudah dicabut. Dragonfly lebih dulu; PostgreSQL bila tidak
    /// dapat dibaca.
    pub async fn ensure_active(
        &self,
        tenant: TenantId,
        session: SessionId,
    ) -> Result<(), AppError> {
        let revoked = match self.revocations.is_marked(tenant, session).await {
            Some(marked) => marked,
            None => self.sessions.is_revoked(tenant, session).await?,
        };
        if revoked {
            return Err(unauthorized(UnauthorizedCode::SessionRevoked));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, PoisonError};

    use domain::identity::{UserId, UserRole};
    use shared::error::ErrorCode;
    use uuid::Uuid;

    use super::*;
    use crate::ports::identity::SessionState;

    const T: TenantId = TenantId::from_uuid(Uuid::from_u128(0xa));
    const SID: SessionId = SessionId::from_uuid(Uuid::from_u128(0x51));
    const PASSWORD: &str = "rahasia-benar";
    const ACCESS_TTL: Duration = Duration::from_secs(60);

    fn account(status: UserStatus) -> Account {
        Account {
            id: UserId::from_uuid(Uuid::from_u128(0x11)),
            username: "siswa-a".to_owned(),
            role: UserRole::Siswa,
            status,
        }
    }

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Satu pengguna `siswa-a`; penghitung kegagalan dan sesi di memori.
    #[derive(Clone)]
    struct Fake {
        status: UserStatus,
        verified: Arc<Mutex<u32>>,
        failures: Arc<Mutex<HashMap<String, u32>>>,
        session: Arc<Mutex<Option<SessionState>>>,
        marked: Arc<Mutex<Option<bool>>>,
    }

    impl Fake {
        fn new(status: UserStatus) -> Self {
            Self {
                status,
                verified: Arc::default(),
                failures: Arc::default(),
                session: Arc::default(),
                marked: Arc::new(Mutex::new(Some(false))),
            }
        }

        fn failures(&self, username: &str) -> u32 {
            lock(&self.failures).get(username).copied().unwrap_or(0)
        }
    }

    impl IdentityProvider for Fake {
        async fn verify(
            &self,
            _: TenantId,
            username: &str,
            password: &str,
        ) -> Result<Option<Account>, PortError> {
            *lock(&self.verified) += 1;
            Ok((username == "siswa-a" && password == PASSWORD).then(|| account(self.status)))
        }
    }

    impl LoginRateLimiter for Fake {
        async fn is_locked(&self, _: TenantId, username: &str) -> Result<bool, PortError> {
            Ok(self.failures(username) >= domain::identity::LOGIN_MAX_FAILURES)
        }

        async fn record_failure(&self, _: TenantId, username: &str) -> Result<(), PortError> {
            *lock(&self.failures).entry(username.to_owned()).or_default() += 1;
            Ok(())
        }

        async fn clear(&self, _: TenantId, username: &str) -> Result<(), PortError> {
            lock(&self.failures).remove(username);
            Ok(())
        }
    }

    impl SessionStore for Fake {
        async fn create(&self, _: TenantId, session: &NewSession) -> Result<(), PortError> {
            *lock(&self.session) = Some(SessionState {
                refresh_hash: session.refresh_hash.clone(),
                revoked: false,
                expired: false,
                account: account(self.status),
            });
            Ok(())
        }

        async fn update<T, F>(
            &self,
            _: TenantId,
            _: SessionId,
            decide: F,
        ) -> Result<Option<T>, PortError>
        where
            T: Send,
            F: FnOnce(&SessionState) -> (SessionUpdate, T) + Send,
        {
            let mut guard = lock(&self.session);
            let Some(state) = guard.as_mut() else {
                return Ok(None);
            };
            let (update, out) = decide(state);
            match update {
                SessionUpdate::Keep => {}
                SessionUpdate::Revoke => state.revoked = true,
                SessionUpdate::Rotate { refresh_hash, .. } => state.refresh_hash = refresh_hash,
            }
            Ok(Some(out))
        }

        async fn is_revoked(&self, _: TenantId, _: SessionId) -> Result<bool, PortError> {
            Ok(lock(&self.session).as_ref().is_none_or(|s| s.revoked))
        }
    }

    impl RevocationCache for Fake {
        async fn mark(&self, _: TenantId, _: SessionId, _: Duration) {
            *lock(&self.marked) = Some(true);
        }

        async fn is_marked(&self, _: TenantId, _: SessionId) -> Option<bool> {
            *lock(&self.marked)
        }
    }

    fn secrets(hash: &str) -> NewSessionSecrets {
        NewSessionSecrets {
            id: SID,
            refresh_hash: hash.to_owned(),
            ttl: Duration::from_secs(60),
        }
    }

    async fn login(fake: &Fake, username: &str, password: &str) -> Result<Account, AppError> {
        Login::new(fake.clone(), fake.clone(), fake.clone())
            .execute(
                T,
                LoginCmd {
                    username: username.to_owned(),
                    password: password.to_owned(),
                    device_id: None,
                    device_label: None,
                },
                |_| Ok((secrets("h1"), ())),
            )
            .await
            .map(|(account, ())| account)
    }

    fn code(result: Result<impl Sized, AppError>) -> ErrorCode {
        match result {
            Ok(_) => panic!("diharapkan galat"),
            Err(err) => err.code(),
        }
    }

    #[tokio::test]
    async fn login_berhasil_membuat_sesi_dan_menghapus_hitungan() {
        let fake = Fake::new(UserStatus::Active);
        assert_eq!(
            code(login(&fake, "siswa-a", "salah").await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(fake.failures("siswa-a"), 1);
        let account = login(&fake, "siswa-a", PASSWORD).await.expect("login");
        assert_eq!(account.username, "siswa-a");
        assert_eq!(fake.failures("siswa-a"), 0);
        assert!(lock(&fake.session).is_some());
    }

    #[tokio::test]
    async fn semua_kode_galat_login() {
        let fake = Fake::new(UserStatus::Active);
        let err = login(&fake, "", "").await.expect_err("validasi");
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
        assert_eq!(
            err.public_details()["fields"].as_array().map(Vec::len),
            Some(2)
        );
        assert_eq!(
            code(login(&fake, "tidak-ada", PASSWORD).await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(
            code(login(&fake, "siswa-a", "salah").await),
            ErrorCode::InvalidCredentials
        );

        let inactive = Fake::new(UserStatus::Inactive);
        assert_eq!(
            code(login(&inactive, "siswa-a", PASSWORD).await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(
            inactive.failures("siswa-a"),
            0,
            "password benar tidak dihitung gagal"
        );
        assert!(lock(&inactive.session).is_none());

        let blocked = Fake::new(UserStatus::BlockedViolation);
        assert_eq!(
            code(login(&blocked, "siswa-a", PASSWORD).await),
            ErrorCode::AccountBlockedViolation
        );
        assert!(lock(&blocked.session).is_none());
    }

    #[tokio::test]
    async fn lima_gagal_mengunci_akun_walau_password_benar() {
        let fake = Fake::new(UserStatus::Active);
        for _ in 0..5 {
            assert_eq!(
                code(login(&fake, "siswa-a", "salah").await),
                ErrorCode::InvalidCredentials
            );
        }
        assert_eq!(
            code(login(&fake, "siswa-a", PASSWORD).await),
            ErrorCode::AccountLocked
        );
        // Username yang tidak ada juga dihitung dan terkunci.
        for _ in 0..5 {
            login(&fake, "tidak-ada", "x").await.expect_err("gagal");
        }
        assert_eq!(
            code(login(&fake, "tidak-ada", "x").await),
            ErrorCode::AccountLocked
        );
    }

    #[tokio::test]
    async fn hash_sebagai_password_ditolak_tanpa_verifikasi() {
        let fake = Fake::new(UserStatus::Active);
        let hash = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA";
        assert_eq!(
            code(login(&fake, "siswa-a", hash).await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(*lock(&fake.verified), 0);
        assert_eq!(fake.failures("siswa-a"), 1);
    }

    fn presented(hash: &str) -> PresentedRefresh {
        PresentedRefresh {
            session: SID,
            hash: hash.to_owned(),
        }
    }

    fn next(hash: &str) -> RotatedRefresh {
        RotatedRefresh {
            hash: hash.to_owned(),
            ttl: Duration::from_secs(60),
        }
    }

    #[tokio::test]
    async fn refresh_merotasi_dan_token_lama_mencabut_sesi() {
        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        let sessions = Sessions::new(fake.clone(), fake.clone());

        sessions
            .refresh(T, presented("h1"), next("h2"), ACCESS_TTL)
            .await
            .expect("rotasi");
        assert_eq!(
            lock(&fake.session).as_ref().map(|s| s.refresh_hash.clone()),
            Some("h2".into())
        );
        sessions.ensure_active(T, SID).await.expect("masih aktif");

        let reused = sessions
            .refresh(T, presented("h1"), next("h3"), ACCESS_TTL)
            .await;
        assert_eq!(code(reused), ErrorCode::SessionRevoked);
        // Token terbaru pun ikut tidak berlaku, begitu juga access token sesi itu.
        assert_eq!(
            code(
                sessions
                    .refresh(T, presented("h2"), next("h4"), ACCESS_TTL)
                    .await
            ),
            ErrorCode::SessionRevoked
        );
        assert_eq!(
            code(sessions.ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );
    }

    #[tokio::test]
    async fn refresh_ditolak_untuk_sesi_tak_ada_atau_akun_tidak_aktif() {
        let fake = Fake::new(UserStatus::Active);
        let sessions = Sessions::new(fake.clone(), fake.clone());
        assert_eq!(
            code(
                sessions
                    .refresh(T, presented("h1"), next("h2"), ACCESS_TTL)
                    .await
            ),
            ErrorCode::SessionRevoked
        );

        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        if let Some(state) = lock(&fake.session).as_mut() {
            state.account.status = UserStatus::BlockedViolation;
        }
        assert_eq!(
            code(
                sessions
                    .refresh(T, presented("h1"), next("h2"), ACCESS_TTL)
                    .await
            ),
            ErrorCode::SessionRevoked
        );
        assert!(lock(&fake.session).as_ref().is_some_and(|s| s.revoked));
        assert_eq!(*lock(&fake.marked), Some(true), "access token ikut ditolak");
    }

    #[tokio::test]
    async fn logout_mencabut_dan_pemeriksaan_jatuh_ke_database() {
        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        let sessions = Sessions::new(fake.clone(), fake.clone());
        sessions.ensure_active(T, SID).await.expect("aktif");

        sessions
            .logout(T, SID, Duration::from_secs(60))
            .await
            .expect("logout");
        assert_eq!(
            code(sessions.ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );

        // Dragonfly tidak terbaca: keputusan dari PostgreSQL.
        *lock(&fake.marked) = None;
        assert_eq!(
            code(sessions.ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );
    }
}
