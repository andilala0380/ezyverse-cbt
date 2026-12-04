//! Cookie refresh token (BE §8.3): `HttpOnly`, `Secure`, `SameSite=Strict`, path `/api/v1/auth`.

use std::time::Duration;

use axum::http::header::COOKIE;
use axum::http::{HeaderMap, HeaderValue};

pub const NAME: &str = "ezcbt_refresh";
const ATTRIBUTES: &str = "Path=/api/v1/auth; HttpOnly; Secure; SameSite=Strict";

/// `Set-Cookie` berisi refresh token. Token JWT hanya memuat karakter base64url dan titik, sehingga
/// selalu menjadi nilai header yang sah.
pub fn set(token: &str, max_age: Duration) -> Option<HeaderValue> {
    HeaderValue::from_str(&format!(
        "{NAME}={token}; Max-Age={}; {ATTRIBUTES}",
        max_age.as_secs()
    ))
    .ok()
}

/// `Set-Cookie` yang menghapus cookie refresh.
pub fn clear() -> HeaderValue {
    HeaderValue::from_static(
        "ezcbt_refresh=; Max-Age=0; Path=/api/v1/auth; HttpOnly; Secure; SameSite=Strict",
    )
}

/// Nilai cookie refresh dari header `Cookie`, bila ada.
pub fn read(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == NAME)
        .map(|(_, value)| value.to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atribut_cookie_dan_pembacaan() {
        let set = set("aaa.bbb.ccc", Duration::from_secs(604_800)).expect("header");
        assert_eq!(
            set,
            "ezcbt_refresh=aaa.bbb.ccc; Max-Age=604800; Path=/api/v1/auth; HttpOnly; Secure; SameSite=Strict"
        );
        assert!(
            clear()
                .to_str()
                .is_ok_and(|c| c.starts_with("ezcbt_refresh=; Max-Age=0;"))
        );

        let mut headers = HeaderMap::new();
        assert_eq!(read(&headers), None);
        headers.insert(
            COOKIE,
            HeaderValue::from_static("lain=1; ezcbt_refresh=xyz.abc; x=2"),
        );
        assert_eq!(read(&headers).as_deref(), Some("xyz.abc"));
        headers.insert(COOKIE, HeaderValue::from_static("ezcbt_refresh="));
        assert_eq!(read(&headers), None);
    }
}
