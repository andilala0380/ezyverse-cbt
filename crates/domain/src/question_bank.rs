//! Bank soal (PRD 6.4). F1-05.1: paket soal (QB-01, QB-02, QB-15; Q-125 opsi a), dengan kode
//! `MAPEL-TINGKAT-JENIS-NNN` (misalnya `BING-X-PSAT-001`) dan berbagi lihat atau salin.

id_type!(
    /// ID paket soal.
    QuestionPackageId
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestionBankError {
    #[error("nama paket wajib dan paling banyak 200 karakter")]
    InvalidPackageName,
    #[error("tingkat harus 1–12")]
    InvalidGrade,
    #[error("nilai tidak dikenal untuk {field}: {value}")]
    UnknownValue { field: &'static str, value: String },
}

/// Panjang nama paket terbesar setelah dipangkas (Q-125).
pub const MAX_PACKAGE_NAME_CHARS: usize = 200;

/// Nama paket: wajib, dipangkas, 1–200 karakter, tidak harus unik (Q-125).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageName(String);

impl PackageName {
    pub fn parse(input: &str) -> Result<Self, QuestionBankError> {
        let name = input.trim();
        if name.is_empty() || name.chars().count() > MAX_PACKAGE_NAME_CHARS {
            return Err(QuestionBankError::InvalidPackageName);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Tingkat paket 1–12; kecocokannya dengan jenjang tenant diperiksa use case (Q-125).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackageGrade(u8);

const ROMAN: [&str; 12] = [
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
];

impl PackageGrade {
    pub fn new(level: u8) -> Result<Self, QuestionBankError> {
        if (1..=12).contains(&level) {
            Ok(Self(level))
        } else {
            Err(QuestionBankError::InvalidGrade)
        }
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    /// Bagian TINGKAT kode paket dalam angka Romawi, misalnya `X` untuk kelas 10.
    pub fn roman(self) -> &'static str {
        ROMAN
            .get(usize::from(self.0).saturating_sub(1))
            .copied()
            .unwrap_or("I")
    }
}

/// Awalan kode paket `MAPEL-TINGKAT-JENIS`, kunci penghitung NNN per tenant (Q-125). Kode mapel
/// dan jenis ujian tiba dari database, sudah berbentuk `A–Z0–9` (Q-112), sehingga tanda hubung
/// selalu menjadi pemisah.
pub fn package_code_prefix(
    subject_code: &str,
    grade: PackageGrade,
    exam_type_code: &str,
) -> String {
    format!("{subject_code}-{}-{exam_type_code}", grade.roman())
}

/// Kode paket lengkap: NNN minimal tiga digit, lebih dari 999 menjadi empat digit atau lebih.
pub fn package_code(prefix: &str, number: u32) -> String {
    format!("{prefix}-{number:03}")
}

text_enum!(QuestionBankError;
    /// Mode berbagi paket (QB-15, Q-125): `copy` mencakup `view`. Keduanya tidak memberi hak
    /// mengubah paket.
    ShareMode, "mode", {
        View => "view",
        Copy => "copy",
    }
);

impl ShareMode {
    /// Penerima boleh menyalin paket menjadi miliknya.
    pub const fn allows_copy(self) -> bool {
        matches!(self, Self::Copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_dipangkas_dan_dibatasi() {
        assert_eq!(
            PackageName::parse("  PSAT Bahasa Inggris ").map(|n| n.as_str().to_owned()),
            Ok("PSAT Bahasa Inggris".to_owned())
        );
        assert!(PackageName::parse("   ").is_err());
        assert!(PackageName::parse(&"a".repeat(200)).is_ok());
        assert!(PackageName::parse(&"é".repeat(201)).is_err());
    }

    #[test]
    fn tingkat_romawi_satu_sampai_dua_belas() {
        let romans: Vec<_> = (1..=12)
            .map(|level| PackageGrade::new(level).map(PackageGrade::roman))
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            romans,
            [
                "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"
            ]
        );
        assert!(PackageGrade::new(0).is_err());
        assert!(PackageGrade::new(13).is_err());
    }

    #[test]
    fn kode_paket_mengikuti_pola_qb_01() {
        let prefix = package_code_prefix("BING", PackageGrade::new(10).unwrap(), "PSAT");
        assert_eq!(prefix, "BING-X-PSAT");
        assert_eq!(package_code(&prefix, 1), "BING-X-PSAT-001");
        assert_eq!(package_code(&prefix, 42), "BING-X-PSAT-042");
        assert_eq!(package_code(&prefix, 999), "BING-X-PSAT-999");
        assert_eq!(package_code(&prefix, 1000), "BING-X-PSAT-1000");
    }

    #[test]
    fn mode_berbagi() {
        assert_eq!(ShareMode::parse("view"), Ok(ShareMode::View));
        assert_eq!(ShareMode::parse("copy"), Ok(ShareMode::Copy));
        assert!(ShareMode::parse("edit").is_err());
        assert!(ShareMode::Copy.allows_copy());
        assert!(!ShareMode::View.allows_copy());
    }
}
