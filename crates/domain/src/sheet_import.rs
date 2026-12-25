//! Bagian bersama import berkas `.xlsx` (Q-115, Q-118, Q-143): sheet pertama, baris 1 header.
//!
//! Kolom dikenali dari nama header tanpa membedakan huruf besar/kecil dan urutannya bebas; header
//! tak dikenal diabaikan. Setiap jenis import punya enum kolomnya sendiri ([`SheetColumn`]) dan
//! pemeriksa barisnya sendiri; penolakan dilaporkan per baris dengan [`RowError`].

use std::collections::HashSet;
use std::fmt;
use std::hash::Hash;

use uuid::Uuid;

use crate::authz::constraints::ConstraintCode;
use crate::tenant::TenantId;

/// Ukuran berkas terbesar (Q-115: 5 MB).
pub const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;
/// Jumlah baris data terbesar, tanpa header dan baris kosong (Q-115).
pub const MAX_IMPORT_ROWS: usize = 5_000;
/// Jumlah entri laporan galat terbesar (Q-118).
pub const MAX_ROW_ERRORS: usize = 5_000;
/// Isi sel yang lebih panjang dari ini tidak disalin utuh dan selalu tidak sah: batas field
/// terpanjang (Q-114, Q-142) adalah 100 karakter.
pub const MAX_CELL_CHARS: usize = 255;
/// `Content-Type` objek berkas import.
pub const XLSX_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Kunci objek berkas import: `tenants/{tenant_id}/imports/{id}.xlsx` (BE §14, Q-115).
pub fn storage_key(tenant: TenantId, id: Uuid) -> String {
    format!("tenants/{tenant}/imports/{id}.xlsx")
}

/// Magic bytes ZIP (`PK\x03\x04`), wadah berkas `.xlsx` (Q-115).
pub fn is_zip(head: &[u8]) -> bool {
    head.starts_with(b"PK\x03\x04")
}

/// Kolom sebuah jenis berkas import.
pub trait SheetColumn: Copy + Eq + Hash + fmt::Debug + Send + Sync + 'static {
    /// Semua kolom, sesuai urutan laporan galat dalam satu baris.
    const ALL: &'static [Self];

    /// Nama header, juga nilai `field` di laporan galat.
    fn name(self) -> &'static str;

    /// Kolom dari teks header, dipangkas dan tanpa membedakan huruf besar/kecil.
    fn from_header(text: &str) -> Option<Self> {
        let text = text.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|column| column.name().eq_ignore_ascii_case(text))
    }
}

/// Kolom setiap posisi sel di baris header. Header yang muncul dua kali: yang pertama dipakai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header<C> {
    columns: Vec<Option<C>>,
}

impl<C: SheetColumn> Header<C> {
    /// `cells[i]` = teks sel header kolom ke-`i` (mulai 0), `None` bila kosong.
    pub fn from_cells<'a>(cells: impl IntoIterator<Item = Option<&'a str>>) -> Self {
        let mut seen = HashSet::new();
        let columns = cells
            .into_iter()
            .map(|cell| cell.and_then(C::from_header).filter(|c| seen.insert(*c)))
            .collect();
        Self { columns }
    }

    /// Kolom pada posisi `index` (mulai 0).
    pub fn column(&self, index: usize) -> Option<C> {
        self.columns.get(index).copied().flatten()
    }
}

/// Isi satu sel kolom yang dikenali.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Cell {
    #[default]
    Empty,
    Text(String),
    /// Lebih panjang dari [`MAX_CELL_CHARS`] atau sel galat Excel; selalu tidak sah.
    Unreadable,
}

impl fmt::Debug for Cell {
    // Sel `password` tidak boleh tercetak di log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Text(_) => f.write_str("Text(..)"),
            Self::Unreadable => f.write_str("Unreadable"),
        }
    }
}

impl Cell {
    /// Teks sel; teks yang hanya berisi spasi dianggap kosong, isinya tidak dipangkas (password).
    pub fn from_text(text: &str) -> Self {
        if text.trim().is_empty() {
            Self::Empty
        } else if text.chars().count() > MAX_CELL_CHARS {
            Self::Unreadable
        } else {
            Self::Text(text.to_owned())
        }
    }
}

/// Satu baris data: nomor baris spreadsheet (header = 1) dan sel kolom yang dikenali.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRow<C> {
    pub number: u32,
    /// Hanya sel yang terisi; kolom lain kosong.
    cells: Vec<(C, Cell)>,
}

impl<C: SheetColumn> RawRow<C> {
    pub fn new(number: u32) -> Self {
        Self {
            number,
            cells: Vec::new(),
        }
    }

    pub fn set(&mut self, column: C, cell: Cell) {
        match self.cells.iter_mut().find(|(found, _)| *found == column) {
            Some((_, current)) => *current = cell,
            None => self.cells.push((column, cell)),
        }
    }

    pub fn get(&self, column: C) -> &Cell {
        self.cells
            .iter()
            .find(|(found, _)| *found == column)
            .map_or(&Cell::Empty, |(_, cell)| cell)
    }
}

/// Alasan penolakan satu field (Q-115, Q-143).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowErrorCode {
    Required,
    Invalid,
    /// Username milik akun terhapus, atau NISN dipakai siswa lain.
    Taken,
    /// Username milik akun dari jenis lain (staf pada import siswa, siswa pada import staf).
    RoleConflict,
    /// Username sudah muncul di baris sebelumnya.
    DuplicateInFile,
    /// Peran di berkas berbeda dari peran akun staf yang sudah ada (Q-143).
    RoleChangeNotAllowed,
    /// Pengimpor tidak memegang izin yang dibutuhkan baris ini (Q-143).
    Forbidden,
    /// Batasan RBAC (PRD 3.4, Q-061).
    Constraint(ConstraintCode),
}

impl RowErrorCode {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Invalid => "invalid",
            Self::Taken => "taken",
            Self::RoleConflict => "role_conflict",
            Self::DuplicateInFile => "duplicate_in_file",
            Self::RoleChangeNotAllowed => "role_change_not_allowed",
            Self::Forbidden => "forbidden",
            Self::Constraint(_) => "constraint_violation",
        }
    }

    /// `constraint` untuk kode `constraint_violation` (Q-061).
    pub const fn constraint(self) -> Option<&'static str> {
        match self {
            Self::Constraint(code) => Some(code.as_str()),
            _ => None,
        }
    }
}

/// Satu entri laporan galat import: `{row, field, code}` (Q-115).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowError<C> {
    pub row: u32,
    pub field: C,
    pub code: RowErrorCode,
}

/// Pembaca sel satu baris yang mengumpulkan galatnya.
pub(crate) struct RowReader<'a, C> {
    row: &'a RawRow<C>,
    found: Vec<RowError<C>>,
}

impl<'a, C: SheetColumn> RowReader<'a, C> {
    pub(crate) fn new(row: &'a RawRow<C>) -> Self {
        Self {
            row,
            found: Vec::new(),
        }
    }

    /// Galat yang terkumpul, urut pemeriksaan.
    pub(crate) fn into_errors(self) -> Vec<RowError<C>> {
        self.found
    }

    fn push(&mut self, field: C, code: RowErrorCode) {
        self.found.push(RowError {
            row: self.row.number,
            field,
            code,
        });
    }

    /// Sel wajib: kosong → `required`; `check` gagal atau sel tak terbaca → `invalid`.
    pub(crate) fn required<T>(
        &mut self,
        column: C,
        check: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        match self.row.get(column) {
            Cell::Empty => {
                self.push(column, RowErrorCode::Required);
                None
            }
            cell => self.checked(column, cell, check),
        }
    }

    /// Sel opsional: kosong → `Some(None)`; `check` gagal → `invalid` dan `None`.
    pub(crate) fn optional<T>(
        &mut self,
        column: C,
        check: impl FnOnce(&str) -> Option<T>,
    ) -> Option<Option<T>> {
        match self.row.get(column) {
            Cell::Empty => Some(None),
            cell => self.checked(column, cell, check).map(Some),
        }
    }

    fn checked<T>(
        &mut self,
        column: C,
        cell: &Cell,
        check: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        let value = match cell {
            Cell::Text(text) => check(text),
            Cell::Empty | Cell::Unreadable => None,
        };
        if value.is_none() {
            self.push(column, RowErrorCode::Invalid);
        }
        value
    }
}

/// Username yang sudah muncul di berkas.
#[derive(Debug, Default)]
pub(crate) struct SeenUsernames(HashSet<String>);

impl SeenUsernames {
    /// `duplicate_in_file` bila username di `column` (dipangkas, tanpa membedakan huruf
    /// besar/kecil) sudah muncul di baris sebelumnya.
    pub(crate) fn check<C: SheetColumn>(
        &mut self,
        row: &RawRow<C>,
        column: C,
    ) -> Result<(), RowError<C>> {
        match row.get(column) {
            Cell::Text(username) if !self.0.insert(username.trim().to_lowercase()) => {
                Err(RowError {
                    row: row.number,
                    field: column,
                    code: RowErrorCode::DuplicateInFile,
                })
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    enum Column {
        Username,
        Nama,
    }

    impl SheetColumn for Column {
        const ALL: &'static [Self] = &[Self::Username, Self::Nama];

        fn name(self) -> &'static str {
            match self {
                Self::Username => "username",
                Self::Nama => "nama",
            }
        }
    }

    #[test]
    fn header_tanpa_huruf_besar_kecil_dan_yang_pertama_dipakai() {
        let header = Header::<Column>::from_cells([
            Some(" USERNAME "),
            None,
            Some("Nama"),
            Some("catatan"),
            Some("username"),
        ]);
        assert_eq!(header.column(0), Some(Column::Username));
        assert_eq!(header.column(1), None);
        assert_eq!(header.column(2), Some(Column::Nama));
        assert_eq!(header.column(3), None);
        assert_eq!(header.column(4), None);
        assert_eq!(header.column(99), None);
    }

    #[test]
    fn sel_kosong_panjang_dan_password_tidak_dipangkas() {
        assert_eq!(Cell::from_text("   "), Cell::Empty);
        assert_eq!(Cell::from_text(&"a".repeat(256)), Cell::Unreadable);
        assert_eq!(
            Cell::from_text(" rahasia "),
            Cell::Text(" rahasia ".to_owned())
        );
        assert_eq!(format!("{:?}", Cell::from_text("rahasia")), "Text(..)");
    }

    #[test]
    fn sel_diganti_dan_kolom_lain_kosong() {
        let mut row = RawRow::new(2);
        row.set(Column::Username, Cell::from_text("ani"));
        row.set(Column::Username, Cell::from_text("budi"));
        assert_eq!(*row.get(Column::Username), Cell::from_text("budi"));
        assert_eq!(*row.get(Column::Nama), Cell::Empty);
    }

    #[test]
    fn kode_galat_dan_batasan() {
        let ssd = RowErrorCode::Constraint(ConstraintCode::SsdStudentStaff);
        assert_eq!(ssd.code(), "constraint_violation");
        assert_eq!(ssd.constraint(), Some("ssd_student_staff"));
        assert_eq!(RowErrorCode::RoleConflict.code(), "role_conflict");
        assert_eq!(RowErrorCode::Taken.constraint(), None);
    }

    #[test]
    fn kunci_objek_dan_magic_zip() {
        let tenant = TenantId::from_uuid(Uuid::from_u128(0xa));
        let id = Uuid::from_u128(0xb);
        assert_eq!(
            storage_key(tenant, id),
            format!("tenants/{tenant}/imports/{id}.xlsx")
        );
        assert!(is_zip(b"PK\x03\x04rest"));
        assert!(!is_zip(b"%PDF-1.7"));
    }
}
