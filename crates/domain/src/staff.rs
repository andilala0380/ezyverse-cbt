//! Guru dan staf (PRD MST-08, SET-05; Q-142). Akun login staf adalah baris `users` selain peran
//! `siswa`; namanya di `staff_profiles`.

use std::fmt;

use crate::identity::looks_like_password_hash;
use crate::student::{StudentName, StudentUsername};

/// Nama staf: aturan sama dengan nama siswa (Q-142).
pub type StaffName = StudentName;
/// Username staf: aturan sama dengan username siswa (Q-142), unik di antara semua akun tenant.
pub type StaffUsername = StudentUsername;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("password staf 8–64 karakter")]
pub struct InvalidStaffPassword;

/// Password staf dalam bentuk teks, hanya hidup di memori sampai di-hash (Q-142). `Debug` tidak
/// menampilkan isinya.
#[derive(Clone, PartialEq, Eq)]
pub struct StaffPassword(String);

impl fmt::Debug for StaffPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StaffPassword(<disembunyikan>)")
    }
}

impl StaffPassword {
    pub const MIN_CHARS: usize = 8;
    pub const MAX_CHARS: usize = 64;

    /// Password yang diketik admin, tidak dipangkas. Teks berbentuk hash ditolak karena login
    /// selalu menolaknya (BE §8.2).
    pub fn parse(input: &str) -> Result<Self, InvalidStaffPassword> {
        let chars = input.chars().count();
        if (Self::MIN_CHARS..=Self::MAX_CHARS).contains(&chars) && !looks_like_password_hash(input)
        {
            Ok(Self(input.to_owned()))
        } else {
            Err(InvalidStaffPassword)
        }
    }

    /// Isi password, hanya untuk hash.
    pub fn into_inner(self) -> String {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_delapan_sampai_64_karakter_tanpa_dipangkas() {
        for ok in ["12345678", " spasi  ", &"é".repeat(64)] {
            assert_eq!(
                StaffPassword::parse(ok).map(StaffPassword::into_inner),
                Ok(ok.to_owned())
            );
        }
        let bcrypt = format!("$2b$12${}", "a".repeat(53));
        for bad in ["", "1234567", &"a".repeat(65), &bcrypt] {
            assert_eq!(StaffPassword::parse(bad), Err(InvalidStaffPassword));
        }
    }

    #[test]
    fn debug_tidak_menampilkan_password() {
        let password = StaffPassword::parse("rahasia-guru").expect("sah");
        assert!(!format!("{password:?}").contains("rahasia"));
    }
}
