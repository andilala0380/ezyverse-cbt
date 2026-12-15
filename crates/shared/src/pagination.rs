//! Paginasi berbasis cursor (PRD 9: `?cursor=&limit=`). Cursor adalah heksadesimal dari JSON kunci
//! urut baris terakhir: buram bagi klien dan tidak butuh dependensi tambahan.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// `limit` bila tidak dikirim (Q-080, Q-083).
pub const DEFAULT_LIMIT: u32 = 50;
/// `limit` terbesar yang diterima (Q-080, Q-083).
pub const MAX_LIMIT: u32 = 200;

/// `limit` yang dipakai: [`DEFAULT_LIMIT`] bila tidak dikirim; `None` bila di luar 1..=[`MAX_LIMIT`].
pub fn page_limit(requested: Option<u32>) -> Option<u32> {
    match requested {
        None => Some(DEFAULT_LIMIT),
        Some(limit) if (1..=MAX_LIMIT).contains(&limit) => Some(limit),
        Some(_) => None,
    }
}

/// Cursor untuk kunci urut `key`.
pub fn encode_cursor<K: Serialize>(key: &K) -> String {
    let json = serde_json::to_vec(key).unwrap_or_default();
    json.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Kunci urut dari `cursor`; `None` bila cursor rusak.
pub fn decode_cursor<K: DeserializeOwned>(cursor: &str) -> Option<K> {
    if !cursor.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..cursor.len())
        .step_by(2)
        .map(|at| {
            cursor
                .get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect::<Option<Vec<u8>>>()?;
    serde_json::from_slice(&bytes).ok()
}

/// Satu halaman hasil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// `None` bila tidak ada halaman berikutnya.
    pub next_cursor: Option<String>,
}

impl<T> Page<T> {
    /// Halaman dari `rows` yang diambil dengan batas `limit + 1`: baris lebih menandakan ada halaman
    /// berikutnya, yang dimulai setelah kunci baris terakhir halaman ini.
    pub fn from_rows<K: Serialize>(mut rows: Vec<T>, limit: u32, key: impl Fn(&T) -> K) -> Self {
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        if rows.len() <= limit {
            return Self {
                items: rows,
                next_cursor: None,
            };
        }
        rows.truncate(limit);
        let next_cursor = rows.last().map(|last| encode_cursor(&key(last)));
        Self {
            items: rows,
            next_cursor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_bawaan_dan_batas() {
        assert_eq!(page_limit(None), Some(50));
        assert_eq!(page_limit(Some(1)), Some(1));
        assert_eq!(page_limit(Some(200)), Some(200));
        assert_eq!(page_limit(Some(0)), None);
        assert_eq!(page_limit(Some(201)), None);
    }

    #[test]
    fn cursor_bolak_balik_dan_rusak() {
        let key = ("guru-1".to_owned(), "pengawas".to_owned(), 7_u32);
        let cursor = encode_cursor(&key);
        assert!(cursor.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(decode_cursor::<(String, String, u32)>(&cursor), Some(key));
        assert_eq!(decode_cursor::<(String, String, u32)>("zz"), None);
        assert_eq!(decode_cursor::<(String, String, u32)>("abc"), None);
        assert_eq!(decode_cursor::<(String, String, u32)>("7b7d"), None);
        assert_eq!(decode_cursor::<(String, String, u32)>("é1"), None);
    }

    #[test]
    fn halaman_dari_baris_lebih() {
        let page = Page::from_rows(vec![1, 2, 3], 2, |n| *n);
        assert_eq!(page.items, [1, 2]);
        assert_eq!(page.next_cursor, Some(encode_cursor(&2)));
        let last = Page::from_rows(vec![1, 2], 2, |n| *n);
        assert_eq!(last.next_cursor, None);
    }
}
