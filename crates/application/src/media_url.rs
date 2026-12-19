//! URL media bertanda tangan (BE §14; Q-123): `/api/v1/media/{media_id}?exp=…&sig=…`, dengan
//! `sig` = HMAC-SHA256(`MEDIA_URL_SECRET`, `"{tenant_id}.{media_id}.{exp}"`) dalam base64url tanpa
//! padding dan `exp` dalam detik Unix. URL-nya relatif, sehingga hanya berlaku di host tenant
//! pemiliknya; tanda tangan untuk tenant lain tidak cocok.

use domain::media::MediaAssetId;
use domain::tenant::TenantId;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use time::{Duration, OffsetDateTime};

/// Masa berlaku URL media untuk staf (BE §14).
pub const STAFF_URL_TTL: Duration = Duration::minutes(60);

/// Panjang `sig`: 32 byte HMAC-SHA256 dalam base64url tanpa padding.
const SIG_CHARS: usize = 43;

/// URL media bertanda tangan dan batas berlakunya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedMediaUrl {
    pub url: String,
    pub expires_at: OffsetDateTime,
}

/// Kunci HMAC tidak bisa dipakai.
#[derive(Debug, thiserror::Error)]
#[error("kunci URL media tidak sah")]
pub struct InvalidMediaUrlKey;

/// Penerbit dan pemeriksa URL media bertanda tangan.
#[derive(Clone)]
pub struct MediaUrls {
    mac: Hmac<Sha256>,
}

impl std::fmt::Debug for MediaUrls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MediaUrls(..)")
    }
}

impl MediaUrls {
    /// `secret` = `MEDIA_URL_SECRET` (BE §4).
    pub fn new(secret: &[u8]) -> Result<Self, InvalidMediaUrlKey> {
        let mac =
            <Hmac<Sha256> as KeyInit>::new_from_slice(secret).map_err(|_| InvalidMediaUrlKey)?;
        Ok(Self { mac })
    }

    /// URL yang berlaku sampai `expires_at` (dibulatkan ke bawah ke detik).
    pub fn sign(
        &self,
        tenant: TenantId,
        media: MediaAssetId,
        expires_at: OffsetDateTime,
    ) -> SignedMediaUrl {
        let exp = expires_at.unix_timestamp();
        let sig = encode(&self.digest(tenant, media, exp));
        SignedMediaUrl {
            url: format!("/api/v1/media/{media}?exp={exp}&sig={sig}"),
            expires_at: OffsetDateTime::from_unix_timestamp(exp).unwrap_or(expires_at),
        }
    }

    /// URL untuk staf, berlaku [`STAFF_URL_TTL`] sejak `now`.
    pub fn for_staff(
        &self,
        tenant: TenantId,
        media: MediaAssetId,
        now: OffsetDateTime,
    ) -> SignedMediaUrl {
        self.sign(tenant, media, now + STAFF_URL_TTL)
    }

    /// Batas berlaku URL bila `exp` dan `sig` sah untuk `tenant` dan `media` dan belum lewat
    /// pada `now`; `None` untuk semua kasus lain. Tanda tangan dibandingkan waktu-konstan.
    pub fn verify(
        &self,
        tenant: TenantId,
        media: MediaAssetId,
        exp: &str,
        sig: &str,
        now: OffsetDateTime,
    ) -> Option<OffsetDateTime> {
        if exp.is_empty() || !exp.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let exp: i64 = exp.parse().ok()?;
        let expires_at = OffsetDateTime::from_unix_timestamp(exp).ok()?;
        if expires_at <= now {
            return None;
        }
        let sig = decode(sig)?;
        let mut mac = self.mac.clone();
        mac.update(message(tenant, media, exp).as_bytes());
        mac.verify_slice(&sig).ok()?;
        Some(expires_at)
    }

    fn digest(&self, tenant: TenantId, media: MediaAssetId, exp: i64) -> [u8; 32] {
        let mut mac = self.mac.clone();
        mac.update(message(tenant, media, exp).as_bytes());
        mac.finalize().into_bytes().into()
    }
}

fn message(tenant: TenantId, media: MediaAssetId, exp: i64) -> String {
    format!("{tenant}.{media}.{exp}")
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// base64url tanpa padding (RFC 4648 §5).
fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 0x3f) as usize]));
        }
    }
    out
}

/// Kebalikan [`encode`] untuk tepat 32 byte; `None` bila panjang, alfabet, atau bit sisa tidak sah.
fn decode(text: &str) -> Option<[u8; 32]> {
    if text.len() != SIG_CHARS {
        return None;
    }
    let mut out = [0u8; 32];
    let mut bits = 0u32;
    let mut count = 0u32;
    let mut at = 0;
    for c in text.bytes() {
        let value = ALPHABET.iter().position(|a| *a == c)?;
        bits = (bits << 6) | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            *out.get_mut(at)? = (bits >> count) as u8;
            at += 1;
            bits &= (1 << count) - 1;
        }
    }
    (at == out.len() && bits == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const OTHER: TenantId = TenantId::from_uuid(Uuid::from_u128(2));
    const MEDIA: MediaAssetId = MediaAssetId::from_uuid(Uuid::from_u128(3));

    fn urls() -> MediaUrls {
        MediaUrls::new(b"rahasia-media-0123456789abcdefghij").unwrap()
    }

    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
    }

    /// `(exp, sig)` dari URL hasil tanda tangan.
    fn params(url: &str) -> (String, String) {
        let query = url.split_once('?').unwrap().1;
        let (exp, sig) = query.split_once('&').unwrap();
        (
            exp.strip_prefix("exp=").unwrap().to_owned(),
            sig.strip_prefix("sig=").unwrap().to_owned(),
        )
    }

    #[test]
    fn url_staf_berlaku_60_menit_dan_terverifikasi() {
        let signed = urls().for_staff(TENANT, MEDIA, now());
        assert_eq!(signed.expires_at, now() + Duration::minutes(60));
        let (exp, sig) = params(&signed.url);
        assert_eq!(
            signed.url,
            format!("/api/v1/media/{MEDIA}?exp={exp}&sig={sig}")
        );
        assert_eq!(
            exp,
            (now() + Duration::minutes(60)).unix_timestamp().to_string()
        );
        assert_eq!(sig.len(), SIG_CHARS);
        assert_eq!(
            urls().verify(TENANT, MEDIA, &exp, &sig, now()),
            Some(signed.expires_at)
        );
    }

    #[test]
    fn tanda_tangan_hmac_sha256_atas_tenant_media_exp() {
        // Nilai acuan dihitung terpisah: HMAC-SHA256(kunci, "{tenant}.{media}.{exp}").
        let mut mac =
            <Hmac<Sha256> as KeyInit>::new_from_slice(b"rahasia-media-0123456789abcdefghij")
                .unwrap();
        mac.update(format!("{TENANT}.{MEDIA}.1800003600").as_bytes());
        let expected: [u8; 32] = mac.finalize().into_bytes().into();
        let (_, sig) = params(&urls().for_staff(TENANT, MEDIA, now()).url);
        assert_eq!(decode(&sig), Some(expected));
    }

    #[test]
    fn tanda_tangan_yang_tidak_cocok_ditolak() {
        let urls = urls();
        let (exp, sig) = params(&urls.for_staff(TENANT, MEDIA, now()).url);
        let other_media = MediaAssetId::from_uuid(Uuid::from_u128(4));
        assert_eq!(urls.verify(OTHER, MEDIA, &exp, &sig, now()), None);
        assert_eq!(urls.verify(TENANT, other_media, &exp, &sig, now()), None);
        let later = (exp.parse::<i64>().unwrap() + 1).to_string();
        assert_eq!(urls.verify(TENANT, MEDIA, &later, &sig, now()), None);
        let mut flipped = sig.clone().into_bytes();
        flipped[0] = if flipped[0] == b'A' { b'B' } else { b'A' };
        let flipped = String::from_utf8(flipped).unwrap();
        assert_eq!(urls.verify(TENANT, MEDIA, &exp, &flipped, now()), None);
        let other_key = MediaUrls::new(b"kunci-lain-0123456789abcdefghijkl").unwrap();
        assert_eq!(other_key.verify(TENANT, MEDIA, &exp, &sig, now()), None);
        for (exp, sig) in [
            ("", sig.as_str()),
            ("+1800003600", sig.as_str()),
            ("abc", sig.as_str()),
            ("99999999999999999999", sig.as_str()),
            (exp.as_str(), ""),
            (exp.as_str(), &sig[..42]),
            (exp.as_str(), "*******************************************"),
        ] {
            assert_eq!(
                urls.verify(TENANT, MEDIA, exp, sig, now()),
                None,
                "{exp} {sig}"
            );
        }
    }

    #[test]
    fn url_kedaluwarsa_ditolak() {
        let urls = urls();
        let (exp, sig) = params(&urls.for_staff(TENANT, MEDIA, now()).url);
        let deadline = now() + Duration::minutes(60);
        assert!(
            urls.verify(TENANT, MEDIA, &exp, &sig, deadline - Duration::seconds(1))
                .is_some()
        );
        assert_eq!(urls.verify(TENANT, MEDIA, &exp, &sig, deadline), None);
    }

    #[test]
    fn base64url_bolak_balik() {
        let bytes: [u8; 32] = std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(250));
        let text = encode(&bytes);
        assert_eq!(text.len(), SIG_CHARS);
        assert!(text.bytes().all(|b| ALPHABET.contains(&b)));
        assert_eq!(decode(&text), Some(bytes));
        assert_eq!(encode(&[0xfb, 0xff]), "-_8");
        assert_eq!(encode(b"foobar"), "Zm9vYmFy");
        // Bit sisa karakter terakhir harus nol (bentuk kanonis).
        let mut noisy = text.into_bytes();
        let last = ALPHABET.iter().position(|a| *a == noisy[42]).unwrap();
        noisy[42] = ALPHABET[last ^ 1];
        assert_eq!(decode(&String::from_utf8(noisy).unwrap()), None);
    }
}
