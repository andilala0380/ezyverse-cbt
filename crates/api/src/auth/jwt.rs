//! Access token JWT HS256 (BE §8.3, PRD 10.2).
//!
//! F0-06 hanya membaca klaim `tid` untuk mengikat token ke tenant host (BE §5.2 langkah 6).
//! Penerbitan token dan extractor `Principal` (yang juga memeriksa `exp` dan pencabutan sesi)
//! ditambahkan di F0-10.

use application::tenancy::Bearer;
use domain::tenant::TenantId;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::Deserialize;
use uuid::Uuid;

/// Nilai klaim tetap (BE §8.3).
pub const ISSUER: &str = "ezcbt";
pub const AUDIENCE: &str = "ezcbt-api";

#[derive(Deserialize)]
struct TenantClaim {
    tid: Option<String>,
}

/// Verifikasi tanda tangan, `iss`, dan `aud` access token.
pub struct AccessTokenVerifier {
    key: DecodingKey,
    binding: Validation,
}

impl AccessTokenVerifier {
    /// `secret` = `JWT_ACCESS_SECRET` (tidak kosong; panjangnya dijaga `shared::config`).
    pub fn new(secret: &[u8]) -> Result<Self, jsonwebtoken::errors::Error> {
        let mut binding = Validation::new(Algorithm::HS256);
        binding.set_issuer(&[ISSUER]);
        binding.set_audience(&[AUDIENCE]);
        binding.set_required_spec_claims(&["iss", "aud", "sub"]);
        // Token kedaluwarsa dari tenant lain tetap dijawab `tenant_mismatch`; `exp` diperiksa
        // extractor `Principal` (F0-10).
        binding.validate_exp = false;
        Ok(Self {
            key: DecodingKey::from_secret(secret)?,
            binding,
        })
    }

    /// Ikatan tenant token. `None` bila token tidak sah (tanda tangan, `iss`, `aud`, atau bentuk):
    /// token seperti itu diabaikan di sini dan ditolak extractor `Principal` (F0-10).
    pub fn tenant_binding(&self, token: &str) -> Option<Bearer> {
        let claims = decode::<TenantClaim>(token, &self.key, &self.binding)
            .ok()?
            .claims;
        match claims.tid {
            None => Some(Bearer::NoTenant),
            Some(tid) => Uuid::parse_str(&tid)
                .ok()
                .map(|id| Bearer::Tenant(TenantId::from_uuid(id))),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::{Value, json};

    use super::*;

    pub(crate) const SECRET: &[u8] = b"rahasia-akses-uji-0123456789abcdef";

    /// Token uji bertanda tangan HS256; klaim dapat ditimpa lewat `extra`.
    pub(crate) fn token(secret: &[u8], extra: Value) -> String {
        let mut claims = json!({
            "iss": ISSUER,
            "aud": AUDIENCE,
            "sub": "0193a000-0000-7000-8000-000000000101",
            "sid": "0193a000-0000-7000-8000-000000000201",
            "typ": "access",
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

    #[test]
    fn ikatan_tenant_dari_token_sah() {
        let verifier = AccessTokenVerifier::new(SECRET).expect("kunci uji");
        let tenant = TenantId::from_uuid(Uuid::parse_str(A).expect("uuid"));
        assert_eq!(
            verifier.tenant_binding(&token(SECRET, json!({ "tid": A }))),
            Some(Bearer::Tenant(tenant))
        );
        assert_eq!(
            verifier.tenant_binding(&token(SECRET, json!({}))),
            Some(Bearer::NoTenant)
        );
        // Kedaluwarsa tetap terbaca ikatannya.
        assert_eq!(
            verifier.tenant_binding(&token(SECRET, json!({ "tid": A, "exp": 1 }))),
            Some(Bearer::Tenant(tenant))
        );
    }

    #[test]
    fn token_tidak_sah_diabaikan() {
        let verifier = AccessTokenVerifier::new(SECRET).expect("kunci uji");
        for bad in [
            token(b"rahasia-lain-0123456789abcdef-xyz", json!({ "tid": A })),
            token(SECRET, json!({ "tid": A, "iss": "lain" })),
            token(SECRET, json!({ "tid": A, "aud": "lain" })),
            token(SECRET, json!({ "tid": "bukan-uuid" })),
            "bukan.jwt.sama-sekali".to_owned(),
        ] {
            assert_eq!(verifier.tenant_binding(&bad), None, "{bad}");
        }
    }
}
