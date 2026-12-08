//! Asal permintaan untuk `login_logs` dan audit (PRD AUD-03; Q-053).

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};

use application::ports::identity::ClientInfo;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::HeaderMap;
use axum::http::header::{HeaderName, USER_AGENT};
use axum::http::request::Parts;
use domain::audit::truncate_user_agent;

const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");

/// IP klien dan user agent. API hanya dapat dicapai lewat reverse proxy (BE §16), yang menambahkan
/// alamat klien di ujung kanan `X-Forwarded-For`; entri paling kanan itulah yang dipakai (Q-053).
/// Tanpa header itu dipakai alamat soket. Entri yang bukan alamat IP diabaikan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Client(pub ClientInfo);

impl<S: Send + Sync> FromRequestParts<S> for Client {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let socket = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(addr)| addr.ip());
        Ok(Self(client_info(&parts.headers, socket)))
    }
}

fn client_info(headers: &HeaderMap, socket: Option<IpAddr>) -> ClientInfo {
    let ip = if headers.contains_key(X_FORWARDED_FOR) {
        forwarded_for(headers)
    } else {
        socket
    };
    let user_agent = headers
        .get(USER_AGENT)
        .map(|value| truncate_user_agent(&String::from_utf8_lossy(value.as_bytes())))
        .filter(|value| !value.is_empty());
    ClientInfo {
        ip: ip.map(|ip| ip.to_canonical()),
        user_agent,
    }
}

/// Entri paling kanan dari header `X-Forwarded-For` terakhir.
fn forwarded_for(headers: &HeaderMap) -> Option<IpAddr> {
    let last = headers.get_all(X_FORWARDED_FOR).iter().next_back()?;
    let entry = last.to_str().ok()?.rsplit(',').next()?.trim();
    entry.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use axum::http::HeaderValue;

    use super::*;

    const SOCKET: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2));

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_str(value).expect("header sah"));
        }
        map
    }

    fn ip(headers: &HeaderMap) -> Option<IpAddr> {
        client_info(headers, Some(SOCKET)).ip
    }

    #[test]
    fn tanpa_x_forwarded_for_memakai_alamat_soket() {
        assert_eq!(ip(&HeaderMap::new()), Some(SOCKET));
        assert_eq!(client_info(&HeaderMap::new(), None).ip, None);
    }

    #[test]
    fn entri_paling_kanan_dipakai() {
        let single = headers(&[("x-forwarded-for", "203.0.113.7")]);
        assert_eq!(ip(&single), "203.0.113.7".parse().ok());
        // Entri kiri bisa dipalsukan klien; proxy menambahkan alamat asli di kanan.
        let chained = headers(&[("x-forwarded-for", "1.1.1.1, 203.0.113.7")]);
        assert_eq!(ip(&chained), "203.0.113.7".parse().ok());
        let repeated = headers(&[
            ("x-forwarded-for", "1.1.1.1"),
            ("x-forwarded-for", "2001:db8::1"),
        ]);
        assert_eq!(ip(&repeated), "2001:db8::1".parse().ok());
    }

    #[test]
    fn ipv4_dalam_ipv6_dinormalkan() {
        let mapped = headers(&[("x-forwarded-for", "::ffff:203.0.113.7")]);
        assert_eq!(ip(&mapped), "203.0.113.7".parse().ok());
    }

    #[test]
    fn entri_rusak_tidak_dicatat() {
        for value in ["bukan-ip", "203.0.113.7, ", "203.0.113.7:443", ""] {
            assert_eq!(ip(&headers(&[("x-forwarded-for", value)])), None, "{value}");
        }
    }

    #[test]
    fn user_agent_dipotong_dan_kosong_diabaikan() {
        let long = "a".repeat(600);
        let info = client_info(&headers(&[("user-agent", &long)]), None);
        assert_eq!(info.user_agent.map(|ua| ua.len()), Some(512));
        let empty = client_info(&headers(&[("user-agent", "")]), None);
        assert_eq!(empty.user_agent, None);
    }
}
