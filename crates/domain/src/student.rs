//! Siswa (PRD MST-01, AUTH-10; Q-114). Akun login siswa adalah baris `users` peran `siswa`;
//! data sekolahnya di `students`. Password Kartu Login hanya ada sebagai hash (login) dan
//! ciphertext (cetak ulang, BE §8.6), tidak pernah sebagai teks biasa di penyimpanan atau log.

use std::fmt;

id_type!(
    /// ID siswa (`students.id`); bagian AAD ciphertext password Kartu Login (BE §8.6).
    StudentId
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StudentError {
    #[error("NISN harus tepat 10 digit")]
    InvalidNisn,
    #[error("nama siswa wajib dan paling banyak 100 karakter")]
    InvalidName,
    #[error("username 3–50 karakter A–Z, a–z, 0–9, titik, garis bawah, atau tanda hubung")]
    InvalidUsername,
    #[error("password Kartu Login 6–64 karakter")]
    InvalidCardPassword,
}

/// NISN: tepat 10 digit setelah dipangkas (Q-114). Unik per tenant di antara siswa yang belum
/// dihapus; keunikan dijaga penyimpanan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Nisn(String);

impl Nisn {
    pub const LEN: usize = 10;

    pub fn parse(input: &str) -> Result<Self, StudentError> {
        let nisn = input.trim();
        if nisn.len() == Self::LEN && nisn.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Self(nisn.to_owned()))
        } else {
            Err(StudentError::InvalidNisn)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Nama siswa: wajib, dipangkas, 1–100 karakter (Q-114).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StudentName(String);

impl StudentName {
    pub const MAX_CHARS: usize = 100;

    pub fn parse(input: &str) -> Result<Self, StudentError> {
        let name = input.trim();
        if name.is_empty() || name.chars().count() > Self::MAX_CHARS {
            Err(StudentError::InvalidName)
        } else {
            Ok(Self(name.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Username siswa: dipangkas, 3–50 karakter `A–Z`, `a–z`, `0–9`, `.`, `_`, `-` (Q-114). Unik per
/// tenant terhadap semua akun tanpa membedakan huruf besar/kecil; keunikan dijaga penyimpanan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StudentUsername(String);

impl StudentUsername {
    pub const MIN_LEN: usize = 3;
    pub const MAX_LEN: usize = 50;

    pub fn parse(input: &str) -> Result<Self, StudentError> {
        let username = input.trim();
        let valid = (Self::MIN_LEN..=Self::MAX_LEN).contains(&username.len())
            && username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        valid
            .then(|| Self(username.to_owned()))
            .ok_or(StudentError::InvalidUsername)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Password Kartu Login dalam bentuk teks, hanya hidup di memori: sejak diterima atau dibuat sampai
/// di-hash dan dienkripsi (AUTH-10), atau sejak dibuka sampai dikirim untuk dicetak (ADM-01).
/// `Debug` tidak menampilkan isinya.
#[derive(Clone, PartialEq, Eq)]
pub struct CardPassword(String);

impl fmt::Debug for CardPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CardPassword(<disembunyikan>)")
    }
}

impl CardPassword {
    pub const MIN_CHARS: usize = 6;
    pub const MAX_CHARS: usize = 64;
    /// Panjang password yang dibuat server (Q-114).
    pub const GENERATED_LEN: usize = 8;
    /// Huruf password yang dibuat server: `A–Z` dan `2–9` tanpa `O` dan `I` (Q-114).
    pub const GENERATED_ALPHABET: &'static [u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

    /// Password yang diketik admin: 6–64 karakter, tidak dipangkas.
    pub fn parse(input: &str) -> Result<Self, StudentError> {
        let chars = input.chars().count();
        if (Self::MIN_CHARS..=Self::MAX_CHARS).contains(&chars) {
            Ok(Self(input.to_owned()))
        } else {
            Err(StudentError::InvalidCardPassword)
        }
    }

    /// Password yang dibuka kembali dari penyimpanan. Panjangnya tidak diperiksa: password yang
    /// sudah tersimpan tetap harus bisa dicetak walau aturannya berubah.
    pub fn stored(password: String) -> Self {
        Self(password)
    }

    /// Password dari `pick(n)` yang mengembalikan indeks acak `0..n` untuk setiap huruf; sumber
    /// acaknya milik adapter.
    pub fn generate(mut pick: impl FnMut(usize) -> usize) -> Self {
        let alphabet = Self::GENERATED_ALPHABET;
        let password = (0..Self::GENERATED_LEN)
            .map(|_| {
                let index = pick(alphabet.len()) % alphabet.len();
                alphabet.get(index).copied().map_or('A', char::from)
            })
            .collect();
        Self(password)
    }

    /// Isi password, hanya untuk hash, enkripsi, dan jawaban bagi pemegang `credentials:decrypt`.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_tersimpan_diterima_apa_adanya_dan_tidak_tampil_di_debug() {
        let short = CardPassword::stored("abc".to_owned());
        assert!(CardPassword::parse("abc").is_err());
        assert_eq!(short.expose(), "abc");
        assert!(!format!("{short:?}").contains("abc"));
    }

    #[test]
    fn nisn_tepat_sepuluh_digit() {
        assert_eq!(
            Nisn::parse(" 0012345678 ").map(|n| n.0),
            Ok("0012345678".to_owned())
        );
        for bad in [
            "",
            "123456789",
            "12345678901",
            "12345 6789",
            "123456789a",
            "１２３４５６７８９０",
        ] {
            assert_eq!(Nisn::parse(bad), Err(StudentError::InvalidNisn), "{bad:?}");
        }
    }

    #[test]
    fn nama_wajib_dipangkas() {
        assert_eq!(
            StudentName::parse("  Ani Lestari ").map(|n| n.0),
            Ok("Ani Lestari".to_owned())
        );
        let longest = "é".repeat(StudentName::MAX_CHARS);
        assert_eq!(
            StudentName::parse(&longest).map(|n| n.0),
            Ok(longest.clone())
        );
        for bad in [String::new(), "   ".to_owned(), format!("{longest}x")] {
            assert_eq!(StudentName::parse(&bad), Err(StudentError::InvalidName));
        }
    }

    #[test]
    fn username_karakter_dan_panjang() {
        for good in ["ani", " Ani.Lestari_10-a ", &"a".repeat(50)] {
            assert_eq!(
                StudentUsername::parse(good).map(|u| u.0),
                Ok(good.trim().to_owned()),
                "{good:?}"
            );
        }
        for bad in [
            "ab",
            "",
            "ani lestari",
            "ani@sekolah",
            "anï",
            &"a".repeat(51),
        ] {
            assert_eq!(
                StudentUsername::parse(bad),
                Err(StudentError::InvalidUsername),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn password_kartu_tidak_dipangkas_dan_tersembunyi() {
        assert_eq!(
            CardPassword::parse(" abc12 ").map(|p| p.0),
            Ok(" abc12 ".to_owned())
        );
        assert_eq!(
            CardPassword::parse(&"é".repeat(64)).map(|p| p.0.chars().count()),
            Ok(64)
        );
        for bad in ["abcde".to_owned(), String::new(), "x".repeat(65)] {
            assert_eq!(
                CardPassword::parse(&bad),
                Err(StudentError::InvalidCardPassword)
            );
        }
        let secret = CardPassword::parse("rahasia123").expect("sah");
        assert!(!format!("{secret:?}").contains("rahasia"));
    }

    #[test]
    fn password_dibuat_dari_alfabet_tanpa_huruf_mirip() {
        let mut n = 0;
        let password = CardPassword::generate(|len| {
            n += 7;
            n % len
        });
        assert_eq!(password.expose().len(), CardPassword::GENERATED_LEN);
        assert!(
            password
                .expose()
                .bytes()
                .all(|b| CardPassword::GENERATED_ALPHABET.contains(&b))
        );
        for confusing in *b"OI01" {
            assert!(!CardPassword::GENERATED_ALPHABET.contains(&confusing));
        }
        assert_eq!(CardPassword::GENERATED_ALPHABET.len(), 32);
    }
}
