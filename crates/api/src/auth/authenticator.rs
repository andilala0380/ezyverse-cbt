//! Extractor [`Principal`] (BE §8.3): access token sah, tenant token sama dengan host, dan sesi belum
//! dicabut. State-nya, [`Authenticator`], diambil lewat `FromRef`, sehingga router mana pun yang
//! state-nya memuat `Authenticator` dapat memakai `Principal`. Rute `.authenticated()` dan
//! `.perm(…)` (BE §9.9) sudah mengautentikasi di middleware registri dan menyimpan `Principal` di
//! extension request; extractor memakai hasil itu tanpa memverifikasi ulang.

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr};
use std::pin::Pin;
use std::sync::Arc;

use application::identity::Sessions;
use application::ports::authz;
use application::ports::identity::{RevocationCache, SessionRegistry, SessionStore};
use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use domain::identity::{SessionId, UserId};
use domain::platform::ImpersonationId;
use domain::tenant::TenantId;
use shared::error::{AppError, UnauthorizedCode};

use super::jwt::{TokenFault, Tokens, bearer_token};
use super::routes::tenant_of;
use crate::error::ApiError;
use crate::tenancy::RequestContext;

type Pending<'a> = Pin<Box<dyn Future<Output = Result<(), AppError>> + Send + 'a>>;

/// Pemeriksa sesi aktif tanpa parameter tipe, agar `Authenticator` bertipe konkret.
pub(crate) trait ActiveSessions: Send + Sync {
    fn ensure_active(&self, tenant: TenantId, session: SessionId) -> Pending<'_>;

    /// Sesi aktif, atau baru digantikan dan masih boleh menyimpan jawaban (ADR-0016).
    fn ensure_can_save_answers(&self, tenant: TenantId, session: SessionId) -> Pending<'_>;
}

impl<S, R, G> ActiveSessions for Sessions<S, R, G>
where
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry,
{
    fn ensure_active(&self, tenant: TenantId, session: SessionId) -> Pending<'_> {
        Box::pin(Sessions::ensure_active(self, tenant, session))
    }

    fn ensure_can_save_answers(&self, tenant: TenantId, session: SessionId) -> Pending<'_> {
        Box::pin(Sessions::ensure_can_save_answers(self, tenant, session))
    }
}

/// State extractor [`Principal`].
#[derive(Clone)]
pub struct Authenticator {
    tokens: Arc<Tokens>,
    sessions: Arc<dyn ActiveSessions>,
}

impl Authenticator {
    pub fn new<S, R, G>(tokens: Arc<Tokens>, sessions: Sessions<S, R, G>) -> Self
    where
        S: SessionStore + 'static,
        R: RevocationCache + 'static,
        G: SessionRegistry + 'static,
    {
        Self {
            tokens,
            sessions: Arc::new(sessions),
        }
    }

    /// Untuk uji: pemeriksa sesi tiruan.
    #[cfg(test)]
    pub(crate) fn with_sessions(
        tokens: Arc<Tokens>,
        sessions: impl ActiveSessions + 'static,
    ) -> Self {
        Self {
            tokens,
            sessions: Arc::new(sessions),
        }
    }

    /// Access token sah, tenant token sama dengan host, dan sesi belum dicabut.
    pub(crate) async fn principal(&self, parts: &Parts) -> Result<Principal, ApiError> {
        let principal = self.token_owner(parts)?;
        // Sesi impersonasi tidak punya baris `sessions`; berakhirnya dijaga `exp` token.
        if principal.impersonation.is_none() {
            self.sessions
                .ensure_active(principal.tenant, principal.session)
                .await?;
        }
        Ok(principal)
    }

    /// Untuk rute simpan jawaban: sesi yang baru digantikan masih diterima (Q-151, ADR-0016).
    pub(crate) async fn answer_principal(&self, parts: &Parts) -> Result<Principal, ApiError> {
        let principal = self.token_owner(parts)?;
        if principal.impersonation.is_none() {
            self.sessions
                .ensure_can_save_answers(principal.tenant, principal.session)
                .await?;
        }
        Ok(principal)
    }

    /// Pemilik token yang sah untuk tenant host ini; sesinya belum diperiksa.
    fn token_owner(&self, parts: &Parts) -> Result<Principal, ApiError> {
        let ctx = parts
            .extensions
            .get::<RequestContext>()
            .copied()
            .ok_or_else(|| AppError::internal("resolve_tenant tidak terpasang"))?;
        let tenant = tenant_of(ctx)?;
        // Tanpa token, token tidak sah, atau kedaluwarsa: klien menjalankan refresh (FE §7.1).
        // Impersonasi yang sudah berakhir tidak dapat di-refresh (Q-101).
        let claims = bearer_token(&parts.headers)
            .ok_or(TokenFault::Invalid)
            .and_then(|token| self.tokens.read_access(token))
            .map_err(|fault| match fault {
                TokenFault::ImpersonationEnded => unauthorized(UnauthorizedCode::SessionRevoked),
                TokenFault::Expired | TokenFault::Invalid => {
                    unauthorized(UnauthorizedCode::TokenExpired)
                }
            })?;
        if claims.tenant != Some(tenant) {
            return Err(unauthorized(UnauthorizedCode::TenantMismatch));
        }
        Ok(Principal {
            tenant,
            user: claims.user,
            session: claims.session,
            expires_at: claims.expires_at,
            impersonation: claims.impersonation,
        })
    }
}

/// Pengguna terautentikasi dari access token yang sah dan sesinya belum dicabut (BE §8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Principal {
    pub tenant: TenantId,
    pub user: UserId,
    pub session: SessionId,
    /// Detik Unix kedaluwarsa access token; saat impersonasi sama dengan akhir sesinya.
    pub expires_at: u64,
    /// Sesi impersonasi (PLT-04, Q-101): `user` adalah pengguna platform dan `session` sama
    /// dengan ID ini.
    pub impersonation: Option<ImpersonationId>,
}

impl Principal {
    /// Pelaku untuk port otorisasi.
    pub fn actor(&self, ip: Option<IpAddr>) -> authz::Principal {
        authz::Principal {
            tenant: self.tenant,
            user: self.user,
            session: self.session,
            impersonating: self.impersonation.is_some(),
            client_ip: known_ip(ip),
        }
    }
}

/// IP hanya dipakai konteks Cedar; tanpa IP (soket tidak diketahui) dipakai alamat tak tertentu.
pub(crate) fn known_ip(ip: Option<IpAddr>) -> IpAddr {
    ip.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
}

fn unauthorized(code: UnauthorizedCode) -> ApiError {
    AppError::Unauthorized { code }.into()
}

impl<St> FromRequestParts<St> for Principal
where
    St: Send + Sync,
    Authenticator: FromRef<St>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &St) -> Result<Self, Self::Rejection> {
        if let Some(principal) = parts.extensions.get::<Self>() {
            return Ok(*principal);
        }
        Authenticator::from_ref(state).principal(parts).await
    }
}
