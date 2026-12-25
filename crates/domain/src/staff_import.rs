//! Import Excel guru dan staf (PRD MST-08, 3.4; Q-143).
//!
//! Format berkas ada di [`crate::sheet_import`]. Nilai diperiksa dengan aturan Q-142. `peran` dan
//! `password` hanya wajib untuk akun baru, sehingga kekosongannya diputuskan setelah pemilik
//! username diketahui.

use crate::authz::catalog::SYSTEM_ROLES;
use crate::identity::UserRole;
use crate::sheet_import::{RawRow, RowError, RowReader, SeenUsernames, SheetColumn};
use crate::staff::{StaffName, StaffPassword, StaffUsername};

/// Kolom berkas import (Q-143). `username` dan `nama` selalu wajib; `peran` dan `password` wajib
/// untuk akun baru.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column {
    Username,
    Nama,
    Peran,
    Password,
}

impl SheetColumn for Column {
    const ALL: &'static [Self] = &[Self::Username, Self::Nama, Self::Peran, Self::Password];

    fn name(self) -> &'static str {
        match self {
            Self::Username => "username",
            Self::Nama => "nama",
            Self::Peran => "peran",
            Self::Password => "password",
        }
    }
}

/// Peran staf dari kode (`guru`) atau nama peran sistem ("Guru"), dipangkas dan tanpa membedakan
/// huruf besar/kecil. `siswa` bukan staf.
fn staff_role(text: &str) -> Option<UserRole> {
    let text = text.trim();
    SYSTEM_ROLES
        .iter()
        .filter(|def| def.role != UserRole::Siswa)
        .find(|def| def.key().eq_ignore_ascii_case(text) || def.name.eq_ignore_ascii_case(text))
        .map(|def| def.role)
}

/// Baris yang lolos pemeriksaan; `None` = sel kosong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportStaff {
    pub row: u32,
    pub username: StaffUsername,
    pub name: StaffName,
    pub role: Option<UserRole>,
    pub password: Option<StaffPassword>,
}

/// Pemeriksa baris berurutan; mengingat username yang sudah muncul (`duplicate_in_file`).
#[derive(Debug, Default)]
pub struct RowChecker {
    seen: SeenUsernames,
}

impl RowChecker {
    /// Baris yang sah, atau semua galat field-nya. Username yang sudah muncul di baris sebelumnya
    /// ditolak `duplicate_in_file` saja.
    pub fn check(&mut self, row: &RawRow<Column>) -> Result<ImportStaff, Vec<RowError<Column>>> {
        self.seen
            .check(row, Column::Username)
            .map_err(|error| vec![error])?;
        let mut cells = RowReader::new(row);
        let username = cells.required(Column::Username, |t| StaffUsername::parse(t).ok());
        let name = cells.required(Column::Nama, |t| StaffName::parse(t).ok());
        let role = cells.optional(Column::Peran, staff_role);
        let password = cells.optional(Column::Password, |t| StaffPassword::parse(t).ok());
        match (username, name, role, password) {
            (Some(username), Some(name), Some(role), Some(password)) => Ok(ImportStaff {
                row: row.number,
                username,
                name,
                role,
                password,
            }),
            _ => Err(cells.into_errors()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet_import::Cell;

    fn row(number: u32, cells: &[(Column, &str)]) -> RawRow<Column> {
        let mut row = RawRow::new(number);
        for (column, text) in cells {
            row.set(*column, Cell::from_text(text));
        }
        row
    }

    fn codes(errors: &[RowError<Column>]) -> Vec<(&'static str, &'static str)> {
        errors
            .iter()
            .map(|e| (e.field.name(), e.code.code()))
            .collect()
    }

    #[test]
    fn peran_dari_kode_atau_nama_tanpa_huruf_besar_kecil() {
        for def in SYSTEM_ROLES
            .iter()
            .filter(|def| def.role != UserRole::Siswa)
        {
            assert_eq!(staff_role(def.key()), Some(def.role));
            assert_eq!(
                staff_role(&format!(" {} ", def.name.to_uppercase())),
                Some(def.role)
            );
        }
        for bad in ["siswa", "Siswa", "support", "kepala sekolah"] {
            assert_eq!(staff_role(bad), None, "{bad}");
        }
    }

    #[test]
    fn baris_lengkap_dan_sel_opsional_kosong() {
        let mut checker = RowChecker::default();
        let staff = checker
            .check(&row(
                2,
                &[
                    (Column::Username, " budi.santoso "),
                    (Column::Nama, " Budi Santoso "),
                    (Column::Peran, "Koordinator Kurikulum"),
                    (Column::Password, " rahasia-guru "),
                ],
            ))
            .expect("sah");
        assert!(!format!("{staff:?}").contains("rahasia"));
        assert_eq!(staff.row, 2);
        assert_eq!(staff.username.as_str(), "budi.santoso");
        assert_eq!(staff.name.as_str(), "Budi Santoso");
        assert_eq!(staff.role, Some(UserRole::KoordinatorKurikulum));
        // Password tidak dipangkas.
        assert_eq!(
            staff.password.map(StaffPassword::into_inner).as_deref(),
            Some(" rahasia-guru ")
        );

        let staff = checker
            .check(&row(
                3,
                &[(Column::Username, "sari"), (Column::Nama, "Sari")],
            ))
            .expect("sah");
        assert_eq!((staff.role, staff.password), (None, None));
    }

    #[test]
    fn semua_galat_field_dilaporkan_urut_kolom() {
        let errors = RowChecker::default()
            .check(&row(
                4,
                &[(Column::Peran, "siswa"), (Column::Password, "pendek")],
            ))
            .expect_err("ditolak");
        assert!(errors.iter().all(|e| e.row == 4));
        assert_eq!(
            codes(&errors),
            [
                ("username", "required"),
                ("nama", "required"),
                ("peran", "invalid"),
                ("password", "invalid"),
            ]
        );
    }

    #[test]
    fn username_kedua_di_berkas_ditolak() {
        let mut checker = RowChecker::default();
        let first = row(2, &[(Column::Username, "Budi"), (Column::Nama, "Budi")]);
        let again = row(5, &[(Column::Username, " budi ")]);
        assert!(checker.check(&first).is_ok());
        let errors = checker.check(&again).expect_err("ganda");
        assert_eq!(codes(&errors), [("username", "duplicate_in_file")]);
    }
}
