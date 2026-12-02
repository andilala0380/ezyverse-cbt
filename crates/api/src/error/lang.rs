//! Bahasa pesan galat dari header `Accept-Language` (BE §7.1): `id` bawaan, `en`.

use axum::http::HeaderMap;
use axum::http::header::ACCEPT_LANGUAGE;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Id,
    En,
}

impl Lang {
    pub fn from_headers(headers: &HeaderMap) -> Self {
        headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
            .map_or_else(Self::default, Self::from_accept_language)
    }

    /// Memilih bahasa didukung dengan bobot `q` tertinggi; seri dimenangkan yang lebih dulu.
    /// Tidak ada yang didukung (termasuk `*`) → `id`.
    pub fn from_accept_language(header: &str) -> Self {
        let mut best: Option<(Self, f32)> = None;
        for entry in header.split(',') {
            let mut parts = entry.split(';');
            let tag = parts.next().unwrap_or_default().trim();
            let primary = tag.split('-').next().unwrap_or_default();
            let lang = if primary.eq_ignore_ascii_case("id") {
                Self::Id
            } else if primary.eq_ignore_ascii_case("en") {
                Self::En
            } else {
                continue;
            };
            let q = parts
                .filter_map(|p| p.trim().strip_prefix("q="))
                .find_map(|v| v.trim().parse::<f32>().ok())
                .unwrap_or(1.0);
            if q > 0.0 && best.is_none_or(|(_, best_q)| q > best_q) {
                best = Some((lang, q));
            }
        }
        best.map_or_else(Self::default, |(lang, _)| lang)
    }
}

#[cfg(test)]
mod tests {
    use super::Lang;

    #[test]
    fn picks_supported_language_by_quality() {
        let cases = [
            ("", Lang::Id),
            ("id", Lang::Id),
            ("en", Lang::En),
            ("EN", Lang::En),
            ("en-US,en;q=0.9", Lang::En),
            ("fr, en;q=0.5", Lang::En),
            ("id;q=0.1, en;q=0.9", Lang::En),
            ("en, id", Lang::En),
            ("id-ID,id;q=0.9,en-US;q=0.8", Lang::Id),
            ("en;q=0", Lang::Id),
            ("fr", Lang::Id),
            ("*", Lang::Id),
            ("en;q=abc", Lang::En),
        ];
        for (header, expected) in cases {
            assert_eq!(Lang::from_accept_language(header), expected, "{header:?}");
        }
    }
}
