//! Access dan refresh token JWT HS256 (BE §8.3, PRD 10.2, AUTH-09).
//!
//! - Access token: `JWT_ACCESS_SECRET`, umur `JWT_ACCESS_TTL_SECS`, dikirim di header
//!   `Authorization`.
//! - Refresh token: `JWT_REFRESH_SECRET`, umur `JWT_REFRESH_TTL_SECS`, membawa `jti` UUID v4
//!   (Q-039), hanya di cookie. Yang disimpan di `sessions` adalah HMAC-SHA256-nya.
//!
//! Kunci berbeda membuat refresh token tidak pernah lolos verifikasi access token (SEC-003), dan
//! klaim `typ` tetap diperiksa sebagai lapis kedua.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use application::tenancy::Bearer;
use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use domain::identity::{SessionId, UserId};
use domain::platform::{ImpersonationId, PlatformSessionId, PlatformUserId};
use domain::tenant::TenantId;
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use shared::config::JwtConfig;
use uuid::Uuid;

/// Nilai klaim tetap (BE §8.3).
pub const ISSUER: &str = "ezcbt";
pub const AUDIENCE: &str = "ezcbt-api";
const ACCESS: &str = "access";
const REFRESH: &str = "refresh";

#[derive(Serialize, Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    sub: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tid: Option<String>,
    sid: String,
    typ: String,
    iat: u64,
    exp: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jti: Option<String>,
    /// ID sesi impersonasi (BE §8.3, Q-101); hanya di access token impersonasi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    imp: Option<String>,
}

#[derive(Deserialize)]
struct ImpersonationClaim {
    imp: Option<String>,
}

#[derive(Deserialize)]
struct TenantClaim {
    tid: Option<String>,
}

#[derive(Clone, Copy)]
enum Kind {
    Access,
    Refresh,
}

/// Token yang ditolak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenFault {
    Expired,
    /// Tanda tangan, `iss`, `aud`, `typ`, atau bentuk klaim tidak sah.
    Invalid,
    /// Access token impersonasi yang sudah lewat `ends_at`: sesi impersonasi berakhir (Q-101).
    ImpersonationEnded,
}

/// Isi token yang sah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenClaims {
    /// `None` = pengguna platform.
    pub tenant: Option<TenantId>,
    pub user: UserId,
    pub session: SessionId,
    /// Detik Unix.
    pub expires_at: u64,
    /// Ada pada token impersonasi; `user` = pengguna platform, `session` = sesi impersonasi.
    pub impersonation: Option<ImpersonationId>,
}

/// Isi satu token yang akan ditandatangani.
struct Grant {
    kind: Kind,
    tenant: Option<TenantId>,
    sub: Uuid,
    sid: Uuid,
    imp: Option<ImpersonationId>,
    /// Detik Unix kedaluwarsa; `None` = sekarang + umur jenis token.
    expires_at: Option<u64>,
}

/// Token yang baru diterbitkan.
#[derive(Debug, Clone)]
pub struct Issued {
    pub token: String,
    /// Umur dalam detik.
    pub expires_in: u64,
}

pub struct Tokens {
    access_enc: EncodingKey,
    access_dec: DecodingKey,
    refresh_enc: EncodingKey,
    refresh_dec: DecodingKey,
    access_ttl: u64,
    refresh_ttl: u64,
    /// Untuk `tid` saja: tanpa `exp` (BE §5.2 langkah 6).
    binding: Validation,
    strict: Validation,
}

impl Tokens {
    /// Kunci dan umur dari `shared::config` (panjang dan perbedaan kunci sudah dijaga di sana).
    pub fn new(config: &JwtConfig) -> Result<Self, jsonwebtoken::errors::Error> {
        let access = config.access_secret.expose().as_bytes();
        let refresh = config.refresh_secret.expose().as_bytes();
        let mut strict = Validation::new(Algorithm::HS256);
        strict.set_issuer(&[ISSUER]);
        strict.set_audience(&[AUDIENCE]);
        strict.set_required_spec_claims(&["iss", "aud", "sub", "exp"]);
        strict.leeway = 0;
        let mut binding = strict.clone();
        // Token kedaluwarsa dari tenant lain tetap dijawab `tenant_mismatch`.
        binding.validate_exp = false;
        binding.set_required_spec_claims(&["iss", "aud", "sub"]);
        Ok(Self {
            access_enc: EncodingKey::from_secret(access)?,
            access_dec: DecodingKey::from_secret(access)?,
            refresh_enc: EncodingKey::from_secret(refresh)?,
            refresh_dec: DecodingKey::from_secret(refresh)?,
            access_ttl: config.access_ttl_secs,
            refresh_ttl: config.refresh_ttl_secs,
            binding,
            strict,
        })
    }

    pub fn access_ttl(&self) -> Duration {
        Duration::from_secs(self.access_ttl)
    }

    pub fn refresh_ttl(&self) -> Duration {
        Duration::from_secs(self.refresh_ttl)
    }

    pub fn access(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> Result<Issued, jsonwebtoken::errors::Error> {
        self.issue(Grant {
            kind: Kind::Access,
            tenant: Some(tenant),
            sub: user.as_uuid(),
            sid: session.as_uuid(),
            imp: None,
            expires_at: None,
        })
    }

    /// Access token pengguna platform: tanpa `tid` (Q-099).
    pub fn platform_access(
        &self,
        user: PlatformUserId,
        session: PlatformSessionId,
    ) -> Result<Issued, jsonwebtoken::errors::Error> {
        self.issue(Grant {
            kind: Kind::Access,
            tenant: None,
            sub: user.as_uuid(),
            sid: session.as_uuid(),
            imp: None,
            expires_at: None,
        })
    }

    /// Refresh token pengguna platform: tanpa `tid` (Q-099).
    pub fn platform_refresh(
        &self,
        user: PlatformUserId,
        session: PlatformSessionId,
    ) -> Result<Issued, jsonwebtoken::errors::Error> {
        self.issue(Grant {
            kind: Kind::Refresh,
            tenant: None,
            sub: user.as_uuid(),
            sid: session.as_uuid(),
            imp: None,
            expires_at: None,
        })
    }

    /// Access token impersonasi (Q-101): `sub` pengguna platform, `tid`, `sid` dan `imp` = ID
    /// sesi impersonasi, kedaluwarsa tepat `ends_at` (detik Unix). Tanpa refresh token.
    pub fn impersonation(
        &self,
        tenant: TenantId,
        user: PlatformUserId,
        impersonation: ImpersonationId,
        ends_at: u64,
    ) -> Result<Issued, jsonwebtoken::errors::Error> {
        self.issue(Grant {
            kind: Kind::Access,
            tenant: Some(tenant),
            sub: user.as_uuid(),
            sid: impersonation.as_uuid(),
            imp: Some(impersonation),
            expires_at: Some(ends_at),
        })
    }

    /// Refresh token baru dengan `jti` acak.
    pub fn refresh(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> Result<Issued, jsonwebtoken::errors::Error> {
        self.issue(Grant {
            kind: Kind::Refresh,
            tenant: Some(tenant),
            sub: user.as_uuid(),
            sid: session.as_uuid(),
            imp: None,
            expires_at: None,
        })
    }

    /// HMAC-SHA256 refresh token dengan `JWT_REFRESH_SECRET`, untuk `sessions.refresh_token_hash`.
    pub fn refresh_hash(&self, token: &str) -> Result<String, jsonwebtoken::errors::Error> {
        jsonwebtoken::crypto::sign(token.as_bytes(), &self.refresh_enc, Algorithm::HS256)
    }

    pub fn read_access(&self, token: &str) -> Result<TokenClaims, TokenFault> {
        self.read(token, &self.access_dec, ACCESS)
    }

    pub fn read_refresh(&self, token: &str) -> Result<TokenClaims, TokenFault> {
        self.read(token, &self.refresh_dec, REFRESH)
    }

    /// Ikatan tenant access token untuk `TenantResolver`. `None` bila token tidak sah; token seperti
    /// itu ditolak extractor `Principal`.
    pub fn tenant_binding(&self, token: &str) -> Option<Bearer> {
        let claims = decode::<TenantClaim>(token, &self.access_dec, &self.binding)
            .ok()?
            .claims;
        match claims.tid {
            None => Some(Bearer::NoTenant),
            Some(tid) => Uuid::parse_str(&tid)
                .ok()
                .map(|id| Bearer::Tenant(TenantId::from_uuid(id))),
        }
    }

    fn issue(&self, grant: Grant) -> Result<Issued, jsonwebtoken::errors::Error> {
        let (typ, key, ttl, jti) = match grant.kind {
            Kind::Access => (ACCESS, &self.access_enc, self.access_ttl, None),
            Kind::Refresh => (
                REFRESH,
                &self.refresh_enc,
                self.refresh_ttl,
                Some(Uuid::new_v4().to_string()),
            ),
        };
        let now = now();
        let exp = grant.expires_at.unwrap_or_else(|| now.saturating_add(ttl));
        let claims = Claims {
            iss: ISSUER.to_owned(),
            aud: AUDIENCE.to_owned(),
            sub: grant.sub.to_string(),
            tid: grant.tenant.map(|tenant| tenant.to_string()),
            sid: grant.sid.to_string(),
            typ: typ.to_owned(),
            iat: now,
            exp,
            jti,
            imp: grant.imp.map(|imp| imp.to_string()),
        };
        Ok(Issued {
            token: encode(&Header::new(Algorithm::HS256), &claims, key)?,
            expires_in: exp.saturating_sub(now),
        })
    }

    fn read(&self, token: &str, key: &DecodingKey, typ: &str) -> Result<TokenClaims, TokenFault> {
        let claims = decode::<Claims>(token, key, &self.strict)
            .map_err(|err| match err.kind() {
                ErrorKind::ExpiredSignature if self.impersonating(token, key) => {
                    TokenFault::ImpersonationEnded
                }
                ErrorKind::ExpiredSignature => TokenFault::Expired,
                _ => TokenFault::Invalid,
            })?
            .claims;
        if claims.typ != typ {
            return Err(TokenFault::Invalid);
        }
        let uuid = |raw: &str| Uuid::parse_str(raw).map_err(|_| TokenFault::Invalid);
        Ok(TokenClaims {
            tenant: claims
                .tid
                .as_deref()
                .map(uuid)
                .transpose()?
                .map(TenantId::from_uuid),
            user: UserId::from_uuid(uuid(&claims.sub)?),
            session: SessionId::from_uuid(uuid(&claims.sid)?),
            expires_at: claims.exp,
            impersonation: claims
                .imp
                .as_deref()
                .map(uuid)
                .transpose()?
                .map(ImpersonationId::from_uuid),
        })
    }

    /// Token kedaluwarsa yang tanda tangannya sah dan membawa `imp`.
    fn impersonating(&self, token: &str, key: &DecodingKey) -> bool {
        decode::<ImpersonationClaim>(token, key, &self.binding)
            .is_ok_and(|data| data.claims.imp.is_some())
    }
}

/// Token dari `Authorization: Bearer <token>`; skema tidak peka huruf besar.
pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim())
}

/// Detik Unix sekarang.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::{Value, json};
    use shared::config::Secret;

    use super::*;

    pub(crate) const SECRET: &[u8] = b"rahasia-akses-uji-0123456789abcdef";
    const REFRESH_SECRET: &str = "rahasia-segar-uji-0123456789abcdef";

    pub(crate) fn config() -> JwtConfig {
        JwtConfig {
            access_secret: Secret::new(String::from_utf8_lossy(SECRET).into_owned()),
            refresh_secret: Secret::new(REFRESH_SECRET.to_owned()),
            access_ttl_secs: 43_200,
            refresh_ttl_secs: 604_800,
        }
    }

    pub(crate) fn tokens() -> Tokens {
        Tokens::new(&config()).expect("kunci uji")
    }

    /// Token uji bertanda tangan HS256; klaim dapat ditimpa lewat `extra`.
    pub(crate) fn token(secret: &[u8], extra: Value) -> String {
        let mut claims = json!({
            "iss": ISSUER,
            "aud": AUDIENCE,
            "sub": "0193a000-0000-7000-8000-000000000101",
            "sid": "0193a000-0000-7000-8000-000000000201",
            "typ": "access",
            "iat": 1,
            "exp": 4_102_444_800_u64,
        });
        if let (Value::Object(base), Value::Object(extra)) = (&mut claims, extra) {
            base.extend(extra);
        }
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret).expect("kunci uji"),
        )
        .expect("token uji")
    }

    const A: &str = "0193a000-0000-7000-8000-00000000a001";

    fn ids() -> (TenantId, UserId, SessionId) {
        (
            TenantId::from_uuid(Uuid::parse_str(A).expect("uuid")),
            UserId::from_uuid(Uuid::from_u128(0x101)),
            SessionId::from_uuid(Uuid::from_u128(0x201)),
        )
    }

    #[test]
    fn ikatan_tenant_dari_token_sah() {
        let tokens = tokens();
        let tenant = TenantId::from_uuid(Uuid::parse_str(A).expect("uuid"));
        assert_eq!(
            tokens.tenant_binding(&token(SECRET, json!({ "tid": A }))),
            Some(Bearer::Tenant(tenant))
        );
        assert_eq!(
            tokens.tenant_binding(&token(SECRET, json!({}))),
            Some(Bearer::NoTenant)
        );
        // Kedaluwarsa tetap terbaca ikatannya.
        assert_eq!(
            tokens.tenant_binding(&token(SECRET, json!({ "tid": A, "exp": 1 }))),
            Some(Bearer::Tenant(tenant))
        );
    }

    #[test]
    fn token_tidak_sah_diabaikan_untuk_ikatan() {
        let tokens = tokens();
        for bad in [
            token(b"rahasia-lain-0123456789abcdef-xyz", json!({ "tid": A })),
            token(SECRET, json!({ "tid": A, "iss": "lain" })),
            token(SECRET, json!({ "tid": A, "aud": "lain" })),
            token(SECRET, json!({ "tid": "bukan-uuid" })),
            "bukan.jwt.sama-sekali".to_owned(),
        ] {
            assert_eq!(tokens.tenant_binding(&bad), None, "{bad}");
        }
    }

    #[test]
    fn terbit_lalu_terbaca() {
        let tokens = tokens();
        let (tenant, user, session) = ids();
        let access = tokens.access(tenant, user, session).expect("access");
        assert_eq!(access.expires_in, 43_200);
        let claims = tokens.read_access(&access.token).expect("sah");
        assert_eq!(
            (claims.tenant, claims.user, claims.session),
            (Some(tenant), user, session)
        );

        let refresh = tokens.refresh(tenant, user, session).expect("refresh");
        assert_eq!(
            tokens.read_refresh(&refresh.token).map(|c| c.session),
            Ok(session)
        );
        // Dua refresh token untuk sesi yang sama pada detik yang sama tetap berbeda (Q-039).
        let again = tokens.refresh(tenant, user, session).expect("refresh");
        assert_ne!(refresh.token, again.token);
        assert_ne!(
            tokens.refresh_hash(&refresh.token).expect("hash"),
            tokens.refresh_hash(&again.token).expect("hash")
        );
    }

    #[test]
    fn refresh_token_bukan_access_token_dan_sebaliknya() {
        let tokens = tokens();
        let (tenant, user, session) = ids();
        let refresh = tokens.refresh(tenant, user, session).expect("refresh");
        let access = tokens.access(tenant, user, session).expect("access");
        assert_eq!(tokens.read_access(&refresh.token), Err(TokenFault::Invalid));
        assert_eq!(tokens.read_refresh(&access.token), Err(TokenFault::Invalid));
        assert_eq!(tokens.tenant_binding(&refresh.token), None);
        // `typ` diperiksa walau tanda tangannya sah.
        let typ_refresh = token(SECRET, json!({ "tid": A, "typ": "refresh" }));
        assert_eq!(tokens.read_access(&typ_refresh), Err(TokenFault::Invalid));
    }

    #[test]
    fn kedaluwarsa_dibedakan_dari_tidak_sah() {
        let tokens = tokens();
        let expired = token(SECRET, json!({ "tid": A, "exp": 1 }));
        assert_eq!(tokens.read_access(&expired), Err(TokenFault::Expired));
        assert_eq!(
            tokens.read_access("bukan.jwt.sama-sekali"),
            Err(TokenFault::Invalid)
        );
    }

    #[test]
    fn token_platform_tanpa_tid() {
        let tokens = tokens();
        let user = PlatformUserId::from_uuid(Uuid::from_u128(0x301));
        let session = PlatformSessionId::from_uuid(Uuid::from_u128(0x401));
        let access = tokens.platform_access(user, session).expect("access");
        let claims = tokens.read_access(&access.token).expect("sah");
        assert_eq!(claims.tenant, None);
        assert_eq!(claims.impersonation, None);
        assert_eq!(claims.session.as_uuid(), session.as_uuid());
        assert_eq!(tokens.tenant_binding(&access.token), Some(Bearer::NoTenant));
        let refresh = tokens.platform_refresh(user, session).expect("refresh");
        assert_eq!(
            tokens.read_refresh(&refresh.token).map(|c| c.tenant),
            Ok(None)
        );
    }

    #[test]
    fn token_impersonasi_berakhir_tepat_ends_at() {
        let tokens = tokens();
        let (tenant, _, _) = ids();
        let user = PlatformUserId::from_uuid(Uuid::from_u128(0x301));
        let imp = ImpersonationId::from_uuid(Uuid::from_u128(0x501));
        let ends_at = now() + 3_600;
        let issued = tokens
            .impersonation(tenant, user, imp, ends_at)
            .expect("impersonasi");
        assert!(issued.expires_in <= 3_600);
        let claims = tokens.read_access(&issued.token).expect("sah");
        assert_eq!(claims.tenant, Some(tenant));
        assert_eq!(claims.impersonation, Some(imp));
        assert_eq!(claims.session.as_uuid(), imp.as_uuid());
        assert_eq!(claims.expires_at, ends_at);

        // Lewat `ends_at`: sesi impersonasi berakhir, bukan token kedaluwarsa biasa.
        let ended = token(
            SECRET,
            json!({ "tid": A, "imp": imp.to_string(), "exp": 1 }),
        );
        assert_eq!(
            tokens.read_access(&ended),
            Err(TokenFault::ImpersonationEnded)
        );
        // Tanda tangan lain tidak pernah dianggap impersonasi.
        let forged = token(
            b"rahasia-lain-0123456789abcdef-xyz",
            json!({ "tid": A, "imp": imp.to_string(), "exp": 1 }),
        );
        assert_eq!(tokens.read_access(&forged), Err(TokenFault::Invalid));
    }
}
