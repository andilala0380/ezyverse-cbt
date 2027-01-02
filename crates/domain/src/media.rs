//! Media soal (PRD QB-04, QB-06; BE §14; Q-116). Jenis berkas ditentukan dari magic bytes, bukan
//! dari nama berkas atau header `Content-Type`, sehingga SVG, HTML, XML, dan skrip yang menyamar
//! sebagai gambar ditolak (SEC-006).

use crate::tenant::TenantId;

id_type!(
    /// ID media (`media_assets.id`); juga nama objek di object storage.
    MediaAssetId
);

text_enum!(MediaError;
    /// Golongan media.
    MediaKind, "kind", {
        Image => "image",
        Audio => "audio",
        Video => "video",
    }
);

text_enum!(MediaError;
    /// Kategori kunci objek (BE §14; Q-121, Q-184): media soal dan logo sekolah, foto siswa, atau
    /// tanda tangan kepala sekolah.
    MediaCategory, "category", {
        Media => "media",
        Photos => "photos",
        Signatures => "signatures",
    }
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MediaError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

/// Ukuran berkas terbesar: 100 MB (PRD QB-06), dihitung sebagai 100 × 1024 × 1024 byte.
pub const MAX_MEDIA_BYTES: u64 = 100 * 1024 * 1024;

/// Jumlah byte awal yang dibaca sebelum jenis berkas ditentukan.
pub const SNIFF_BYTES: usize = 8 * 1024;

/// Panjang terbesar nama berkas asal yang disimpan untuk tampilan.
pub const MAX_ORIGINAL_NAME_CHARS: usize = 255;

/// Format yang diterima: golongan, `Content-Type` kanonis, dan ekstensi objek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaFormat {
    pub kind: MediaKind,
    pub content_type: &'static str,
    pub ext: &'static str,
}

const fn format(kind: MediaKind, content_type: &'static str, ext: &'static str) -> MediaFormat {
    MediaFormat {
        kind,
        content_type,
        ext,
    }
}

/// Semua format yang diterima (Q-116); selain ini ditolak.
pub const FORMATS: &[MediaFormat] = &[
    format(MediaKind::Image, "image/png", "png"),
    format(MediaKind::Image, "image/jpeg", "jpg"),
    format(MediaKind::Image, "image/gif", "gif"),
    format(MediaKind::Image, "image/webp", "webp"),
    format(MediaKind::Audio, "audio/mpeg", "mp3"),
    format(MediaKind::Audio, "audio/wav", "wav"),
    format(MediaKind::Audio, "audio/mp4", "m4a"),
    format(MediaKind::Audio, "audio/ogg", "ogg"),
    format(MediaKind::Audio, "audio/aac", "aac"),
    format(MediaKind::Audio, "audio/flac", "flac"),
    format(MediaKind::Video, "video/mp4", "mp4"),
    format(MediaKind::Video, "video/webm", "webm"),
    format(MediaKind::Video, "video/quicktime", "mov"),
];

impl MediaFormat {
    /// Format dari byte awal berkas ([`SNIFF_BYTES`] cukup); `None` bila tidak dikenali atau tidak
    /// diterima.
    pub fn detect(head: &[u8]) -> Option<Self> {
        let ext = infer::get(head)?.extension();
        FORMATS.iter().copied().find(|format| format.ext == ext)
    }

    /// Format foto siswa, logo, atau tanda tangan dari byte awal berkas: hanya jpg, png, webp
    /// (Q-121, Q-184).
    pub fn detect_photo(head: &[u8]) -> Option<Self> {
        Self::detect(head).filter(|format| PHOTO_EXTS.contains(&format.ext))
    }
}

/// Ekstensi yang diterima [`MediaFormat::detect_photo`].
pub const PHOTO_EXTS: [&str; 3] = ["jpg", "png", "webp"];

/// Kunci objek media: `tenants/{tenant_id}/{kategori}/{id}.{ext}` (BE §14).
pub fn storage_key(
    tenant: TenantId,
    category: MediaCategory,
    id: MediaAssetId,
    format: MediaFormat,
) -> String {
    format!("tenants/{tenant}/{}/{id}.{}", category.as_str(), format.ext)
}

/// Nama berkas asal untuk tampilan: karakter kontrol dibuang, dipangkas, dipotong menjadi
/// [`MAX_ORIGINAL_NAME_CHARS`]; `None` bila kosong.
pub fn original_name(raw: Option<&str>) -> Option<String> {
    let cleaned: String = raw?.chars().filter(|c| !c.is_control()).collect();
    let name: String = cleaned
        .trim()
        .chars()
        .take(MAX_ORIGINAL_NAME_CHARS)
        .collect();
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

/// Rentang byte inklusif sebuah berkas, `start ≤ end < ukuran`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

impl ByteRange {
    /// Jumlah byte dalam rentang.
    pub fn byte_count(self) -> u64 {
        self.end - self.start + 1
    }
}

/// Cara melayani header `Range` (RFC 9110 §14; Q-123).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeRequest {
    /// Tanpa header, header yang tidak bisa diurai, atau beberapa rentang: berkas utuh (`200`).
    Full,
    /// Satu rentang yang bisa dipenuhi (`206`).
    Partial(ByteRange),
    /// Rentang di luar ukuran berkas (`416`).
    Unsatisfiable,
}

/// Header `Range` untuk berkas berukuran `size` byte. Hanya satu rentang `bytes=a-b`, `bytes=a-`,
/// atau `bytes=-n` yang dilayani; ujung yang melewati ukuran dipotong ke byte terakhir.
pub fn byte_range(header: Option<&str>, size: u64) -> RangeRequest {
    let Some(spec) = header.and_then(single_range) else {
        return RangeRequest::Full;
    };
    let range = match spec {
        (Some(start), end) => {
            if start >= size {
                return RangeRequest::Unsatisfiable;
            }
            let end = end.map_or(size - 1, |end| end.min(size - 1));
            ByteRange { start, end }
        }
        (None, Some(suffix)) => {
            if suffix == 0 || size == 0 {
                return RangeRequest::Unsatisfiable;
            }
            ByteRange {
                start: size - suffix.min(size),
                end: size - 1,
            }
        }
        (None, None) => return RangeRequest::Full,
    };
    RangeRequest::Partial(range)
}

/// `(awal, akhir)` dari satu rentang byte; `None` bila sintaks tidak sah atau ada beberapa rentang.
fn single_range(header: &str) -> Option<(Option<u64>, Option<u64>)> {
    let (unit, set) = header.trim().split_once('=')?;
    if !unit.trim().eq_ignore_ascii_case("bytes") || set.contains(',') {
        return None;
    }
    let (first, last) = set.trim().split_once('-')?;
    let number = |text: &str| -> Option<Option<u64>> {
        let text = text.trim();
        if text.is_empty() {
            Some(None)
        } else if text.bytes().all(|b| b.is_ascii_digit()) {
            text.parse().ok().map(Some)
        } else {
            None
        }
    };
    let (first, last) = (number(first)?, number(last)?);
    match (first, last) {
        (Some(start), Some(end)) if start > end => None,
        (None, None) => None,
        spec => Some(spec),
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn detected(head: &[u8]) -> Option<&'static str> {
        MediaFormat::detect(head).map(|format| format.ext)
    }

    fn with_ftyp(brand: &[u8; 4]) -> Vec<u8> {
        let mut head = vec![0, 0, 0, 0x18];
        head.extend_from_slice(b"ftyp");
        head.extend_from_slice(brand);
        head.extend_from_slice(&[0, 0, 0, 0]);
        head.extend_from_slice(brand);
        head.extend_from_slice(b"isom");
        head
    }

    #[test]
    fn format_dari_magic_bytes() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&[0; 16]);
        assert_eq!(detected(&png), Some("png"));
        assert_eq!(detected(b"\xFF\xD8\xFF\xE0\0\x10JFIF\0"), Some("jpg"));
        assert_eq!(detected(b"GIF89a\x01\0\x01\0"), Some("gif"));
        assert_eq!(detected(b"RIFF\x24\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(detected(b"ID3\x04\0\0\0\0\0\0"), Some("mp3"));
        assert_eq!(detected(b"RIFF\x24\0\0\0WAVEfmt "), Some("wav"));
        assert_eq!(detected(b"OggS\0\x02\0\0\0\0\0\0\0\0"), Some("ogg"));
        assert_eq!(detected(b"fLaC\0\0\0\x22"), Some("flac"));
        assert_eq!(detected(&with_ftyp(b"isom")), Some("mp4"));
        assert_eq!(detected(&with_ftyp(b"M4A ")), Some("m4a"));
        assert_eq!(detected(&with_ftyp(b"qt  ")), Some("mov"));
        let webm = b"\x1A\x45\xDF\xA3\x9F\x42\x86\x81\x01\x42\xF7\x81\x01\x42\xF2\x81\x04\x42\xF3\x81\x08\x42\x82\x84webm";
        assert_eq!(detected(webm), Some("webm"));
    }

    #[test]
    fn svg_html_xml_skrip_dan_lainnya_ditolak() {
        for head in [
            &b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"[..],
            b"<?xml version=\"1.0\"?><svg/>",
            b"<!DOCTYPE html><html><script>alert(1)</script>",
            b"<html><body>",
            b"#!/bin/sh\necho",
            b"PK\x03\x04\x14\0\x06\0",
            b"%PDF-1.7\n",
            b"MZ\x90\0",
            b"",
            b"teks biasa",
        ] {
            assert_eq!(MediaFormat::detect(head), None, "{head:?}");
        }
    }

    #[test]
    fn kunci_objek_berprefix_tenant() {
        let tenant = TenantId::from_uuid(Uuid::from_u128(1));
        let id = MediaAssetId::from_uuid(Uuid::from_u128(2));
        let png = FORMATS[0];
        assert_eq!(
            storage_key(tenant, MediaCategory::Media, id, png),
            format!("tenants/{tenant}/media/{id}.png")
        );
        assert_eq!(
            storage_key(tenant, MediaCategory::Photos, id, png),
            format!("tenants/{tenant}/photos/{id}.png")
        );
    }

    #[test]
    fn foto_hanya_jpg_png_webp() {
        let photo = |head: &[u8]| MediaFormat::detect_photo(head).map(|format| format.ext);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&[0; 16]);
        assert_eq!(photo(&png), Some("png"));
        assert_eq!(photo(b"\xFF\xD8\xFF\xE0\0\x10JFIF\0"), Some("jpg"));
        assert_eq!(photo(b"RIFF\x24\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(photo(b"GIF89a\x01\0\x01\0"), None);
        assert_eq!(photo(b"ID3\x04\0\0\0\0\0\0"), None);
        assert_eq!(photo(br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#), None);
    }

    #[test]
    fn nama_asal_dibersihkan() {
        assert_eq!(original_name(None), None);
        assert_eq!(original_name(Some("  \t ")), None);
        assert_eq!(
            original_name(Some(" foto\u{0}\nsoal.png ")).as_deref(),
            Some("fotosoal.png")
        );
        let long = "a".repeat(300);
        assert_eq!(
            original_name(Some(&long)).map(|n| n.chars().count()),
            Some(MAX_ORIGINAL_NAME_CHARS)
        );
    }

    #[test]
    fn golongan_teks() {
        for kind in [MediaKind::Image, MediaKind::Audio, MediaKind::Video] {
            assert_eq!(MediaKind::parse(kind.as_str()), Ok(kind));
        }
        for category in [
            MediaCategory::Media,
            MediaCategory::Photos,
            MediaCategory::Signatures,
        ] {
            assert_eq!(MediaCategory::parse(category.as_str()), Ok(category));
        }
    }

    fn part(start: u64, end: u64) -> RangeRequest {
        RangeRequest::Partial(ByteRange { start, end })
    }

    #[test]
    fn satu_rentang_dilayani() {
        assert_eq!(byte_range(Some("bytes=0-99"), 1000), part(0, 99));
        assert_eq!(byte_range(Some("bytes=500-"), 1000), part(500, 999));
        assert_eq!(byte_range(Some("bytes=-100"), 1000), part(900, 999));
        assert_eq!(byte_range(Some("bytes=990-5000"), 1000), part(990, 999));
        assert_eq!(byte_range(Some("bytes=-5000"), 1000), part(0, 999));
        assert_eq!(byte_range(Some(" Bytes = 7 - 7 "), 1000), part(7, 7));
        assert_eq!(byte_range(Some("bytes=0-"), 1), part(0, 0));
        assert_eq!(ByteRange { start: 10, end: 19 }.byte_count(), 10);
    }

    #[test]
    fn rentang_di_luar_ukuran_tidak_bisa_dipenuhi() {
        assert_eq!(
            byte_range(Some("bytes=1000-"), 1000),
            RangeRequest::Unsatisfiable
        );
        assert_eq!(
            byte_range(Some("bytes=1000-1001"), 1000),
            RangeRequest::Unsatisfiable
        );
        assert_eq!(
            byte_range(Some("bytes=-0"), 1000),
            RangeRequest::Unsatisfiable
        );
        assert_eq!(byte_range(Some("bytes=0-"), 0), RangeRequest::Unsatisfiable);
        assert_eq!(
            byte_range(Some("bytes=-10"), 0),
            RangeRequest::Unsatisfiable
        );
    }

    #[test]
    fn header_rusak_atau_ganda_memberi_berkas_utuh() {
        for header in [
            None,
            Some(""),
            Some("bytes"),
            Some("bytes=-"),
            Some("bytes=5-1"),
            Some("bytes=a-b"),
            Some("bytes=+1-2"),
            Some("bytes=0-1,5-6"),
            Some("items=0-1"),
            Some("bytes=99999999999999999999-"),
        ] {
            assert_eq!(byte_range(header, 1000), RangeRequest::Full, "{header:?}");
        }
    }
}
