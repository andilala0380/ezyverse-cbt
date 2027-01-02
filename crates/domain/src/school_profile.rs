//! Profil sekolah dan kepala sekolah untuk kop dan dokumen cetak (PRD SET-01, ADM-06; Q-184).

use crate::media::MediaCategory;

/// Ukuran logo atau tanda tangan terbesar: 2 MB.
pub const MAX_PROFILE_IMAGE_BYTES: u64 = 2 * 1024 * 1024;

pub const NAME_MAX_CHARS: usize = 200;
pub const ADDRESS_MAX_CHARS: usize = 300;
pub const CITY_MAX_CHARS: usize = 100;
pub const PHONE_MAX_CHARS: usize = 30;
pub const PRINCIPAL_NAME_MAX_CHARS: usize = 150;
pub const PRINCIPAL_NIP_MAX_CHARS: usize = 30;

/// Isian teks profil. Selain `name`, teks kosong berarti belum diisi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileText {
    pub name: String,
    pub address: String,
    pub city: String,
    pub phone: String,
    pub principal_name: String,
    /// Teks bebas: sekolah swasta bisa memakai nomor lain.
    pub principal_nip: String,
}

impl ProfileText {
    /// Setiap isian dipangkas; galatnya `(field, kode)` berurutan: `required` untuk nama yang
    /// kosong, `invalid` untuk teks yang terlalu panjang atau memuat karakter kontrol.
    pub fn validated(self) -> Result<Self, Vec<(&'static str, &'static str)>> {
        let mut errors = Vec::new();
        let mut text = |field, value: String, max: usize| {
            let value = value.trim().to_owned();
            if value.chars().count() > max || value.chars().any(char::is_control) {
                errors.push((field, "invalid"));
            } else if field == "name" && value.is_empty() {
                errors.push((field, "required"));
            }
            value
        };
        let profile = Self {
            name: text("name", self.name, NAME_MAX_CHARS),
            address: text("address", self.address, ADDRESS_MAX_CHARS),
            city: text("city", self.city, CITY_MAX_CHARS),
            phone: text("phone", self.phone, PHONE_MAX_CHARS),
            principal_name: text(
                "principal_name",
                self.principal_name,
                PRINCIPAL_NAME_MAX_CHARS,
            ),
            principal_nip: text("principal_nip", self.principal_nip, PRINCIPAL_NIP_MAX_CHARS),
        };
        if errors.is_empty() {
            Ok(profile)
        } else {
            Err(errors)
        }
    }

    /// Nama field dan isinya, untuk membandingkan dua profil.
    pub fn fields(&self) -> [(&'static str, &str); 6] {
        [
            ("name", &self.name),
            ("address", &self.address),
            ("city", &self.city),
            ("phone", &self.phone),
            ("principal_name", &self.principal_name),
            ("principal_nip", &self.principal_nip),
        ]
    }
}

/// Gambar di profil sekolah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileImage {
    Logo,
    /// Tanda tangan atau stempel kepala sekolah.
    Signature,
}

impl ProfileImage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Logo => "logo",
            Self::Signature => "signature",
        }
    }

    /// Kategori kunci objeknya (BE §14).
    pub const fn category(self) -> MediaCategory {
        match self {
            Self::Logo => MediaCategory::Media,
            Self::Signature => MediaCategory::Signatures,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> ProfileText {
        ProfileText {
            name: name.to_owned(),
            ..ProfileText::default()
        }
    }

    #[test]
    fn hanya_nama_yang_wajib_dan_semua_dipangkas() {
        let text = ProfileText {
            address: "  Jalan Contoh 1 ".to_owned(),
            principal_nip: "\t19700101 200003 1 001\n".to_owned(),
            ..named(" SMA Contoh ")
        }
        .validated()
        .expect("sah");
        assert_eq!(text.name, "SMA Contoh");
        assert_eq!(text.address, "Jalan Contoh 1");
        assert_eq!(text.principal_nip, "19700101 200003 1 001");
        assert_eq!(named("  ").validated(), Err(vec![("name", "required")]));
    }

    #[test]
    fn batas_panjang_dihitung_per_karakter() {
        let sized = |extra: usize| ProfileText {
            name: "é".repeat(200 + extra),
            address: "é".repeat(300 + extra),
            city: "é".repeat(100 + extra),
            phone: "0".repeat(30 + extra),
            principal_name: "é".repeat(150 + extra),
            principal_nip: "1".repeat(30 + extra),
        };
        assert_eq!(sized(0).validated(), Ok(sized(0)));
        let fields = sized(0).fields().map(|(field, _)| (field, "invalid"));
        assert_eq!(sized(1).validated(), Err(fields.to_vec()));
    }

    #[test]
    fn karakter_kontrol_ditolak() {
        for bad in ["a\0b", "a\nb"] {
            assert_eq!(named(bad).validated(), Err(vec![("name", "invalid")]));
        }
    }
}
