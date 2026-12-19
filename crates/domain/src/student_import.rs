//! Import Excel siswa (PRD MST-02, 3.4; Q-115, Q-118).
//!
//! Berkas `.xlsx`, sheet pertama, baris 1 header. Kolom dikenali dari nama header tanpa membedakan
//! huruf besar/kecil dan urutannya bebas; header tak dikenal diabaikan. Nilai diperiksa dengan
//! aturan Q-114; `kelas` dicocokkan dengan kode kelas setelah normalisasi Q-111, `sesi` dan `ruang`
//! dengan nama tanpa membedakan huruf besar/kecil. Penolakan dilaporkan per baris.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::authz::constraints::ConstraintCode;
use crate::master::{ClassCode, ClassId, RoomId, SessionSlotId};
use crate::student::{CardPassword, Nisn, StudentName, StudentUsername};
use crate::tenant::TenantId;

/// Ukuran berkas terbesar (Q-115: 5 MB).
pub const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;
/// Jumlah baris data terbesar, tanpa header dan baris kosong (Q-115).
pub const MAX_IMPORT_ROWS: usize = 5_000;
/// Jumlah entri laporan galat terbesar (Q-118).
pub const MAX_ROW_ERRORS: usize = 5_000;
/// Isi sel yang lebih panjang dari ini tidak disalin utuh dan selalu tidak sah: batas field
/// terpanjang Q-114 adalah 100 karakter.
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

/// Kolom berkas import (Q-115). `username`, `nama`, `kelas` wajib; sisanya opsional.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column {
    Username,
    Nama,
    Kelas,
    Nisn,
    Agama,
    Sesi,
    Ruang,
    Password,
}

impl Column {
    /// Urutan laporan galat dalam satu baris.
    pub const ALL: [Self; 8] = [
        Self::Username,
        Self::Nama,
        Self::Kelas,
        Self::Nisn,
        Self::Agama,
        Self::Sesi,
        Self::Ruang,
        Self::Password,
    ];

    /// Nama header, juga nilai `field` di laporan galat.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Username => "username",
            Self::Nama => "nama",
            Self::Kelas => "kelas",
            Self::Nisn => "nisn",
            Self::Agama => "agama",
            Self::Sesi => "sesi",
            Self::Ruang => "ruang",
            Self::Password => "password",
        }
    }

    /// Kolom dari teks header, dipangkas dan tanpa membedakan huruf besar/kecil.
    pub fn from_header(text: &str) -> Option<Self> {
        let text = text.trim();
        Self::ALL
            .into_iter()
            .find(|column| column.as_str().eq_ignore_ascii_case(text))
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// Kolom setiap posisi sel di baris header. Header yang muncul dua kali: yang pertama dipakai.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    columns: Vec<Option<Column>>,
}

impl Header {
    /// `cells[i]` = teks sel header kolom ke-`i` (mulai 0), `None` bila kosong.
    pub fn from_cells<'a>(cells: impl IntoIterator<Item = Option<&'a str>>) -> Self {
        let mut seen = HashSet::new();
        let columns = cells
            .into_iter()
            .map(|cell| {
                cell.and_then(Column::from_header)
                    .filter(|c| seen.insert(*c))
            })
            .collect();
        Self { columns }
    }

    /// Kolom pada posisi `index` (mulai 0).
    pub fn column(&self, index: usize) -> Option<Column> {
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

impl std::fmt::Debug for Cell {
    // Sel `password` tidak boleh tercetak di log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
pub struct RawRow {
    pub number: u32,
    cells: [Cell; 8],
}

impl RawRow {
    pub fn new(number: u32) -> Self {
        Self {
            number,
            cells: Default::default(),
        }
    }

    pub fn set(&mut self, column: Column, cell: Cell) {
        self.cells[column.index()] = cell;
    }

    pub fn get(&self, column: Column) -> &Cell {
        &self.cells[column.index()]
    }
}

/// Alasan penolakan satu field (Q-115).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowErrorCode {
    Required,
    Invalid,
    /// Username milik siswa terhapus, atau NISN dipakai siswa lain.
    Taken,
    /// Username milik akun yang bukan siswa.
    RoleConflict,
    /// Username sudah muncul di baris sebelumnya.
    DuplicateInFile,
    /// Siswa memegang peran staf (SSD sistem, Q-060).
    SsdStudentStaff,
}

impl RowErrorCode {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Invalid => "invalid",
            Self::Taken => "taken",
            Self::RoleConflict => "role_conflict",
            Self::DuplicateInFile => "duplicate_in_file",
            Self::SsdStudentStaff => "constraint_violation",
        }
    }

    /// `constraint` untuk kode `constraint_violation` (Q-061).
    pub const fn constraint(self) -> Option<&'static str> {
        match self {
            Self::SsdStudentStaff => Some(ConstraintCode::SsdStudentStaff.as_str()),
            _ => None,
        }
    }
}

/// Satu entri laporan galat import: `{row, field, code}` (Q-115).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowError {
    pub row: u32,
    pub field: Column,
    pub code: RowErrorCode,
}

/// Data master tenant untuk mencocokkan baris.
#[derive(Debug, Clone, Default)]
pub struct ImportLookups {
    religions: Vec<String>,
    classes: HashMap<String, ClassId>,
    slots: HashMap<String, SessionSlotId>,
    rooms: HashMap<String, RoomId>,
}

impl ImportLookups {
    /// `classes` dengan kode kelas tersimpan; `slots` dan `rooms` dengan nama tersimpan. Hanya yang
    /// belum dihapus.
    pub fn new(
        religions: Vec<String>,
        classes: impl IntoIterator<Item = (String, ClassId)>,
        slots: impl IntoIterator<Item = (String, SessionSlotId)>,
        rooms: impl IntoIterator<Item = (String, RoomId)>,
    ) -> Self {
        Self {
            religions,
            classes: classes.into_iter().collect(),
            slots: slots
                .into_iter()
                .map(|(name, id)| (name.to_lowercase(), id))
                .collect(),
            rooms: rooms
                .into_iter()
                .map(|(name, id)| (name.to_lowercase(), id))
                .collect(),
        }
    }
}

/// Baris yang lolos pemeriksaan. Field opsional `None` = sel kosong (saat memperbarui: tidak
/// diubah; saat membuat: tidak diisi, password dibuat server).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportStudent {
    pub row: u32,
    pub username: StudentUsername,
    pub nisn: Option<Nisn>,
    pub name: StudentName,
    pub religion: Option<String>,
    pub class_id: ClassId,
    pub session_slot_id: Option<SessionSlotId>,
    pub room_id: Option<RoomId>,
    pub password: Option<CardPassword>,
}

/// Pengumpul galat satu baris.
struct Errors {
    row: u32,
    found: Vec<RowError>,
}

impl Errors {
    fn push(&mut self, field: Column, code: RowErrorCode) {
        self.found.push(RowError {
            row: self.row,
            field,
            code,
        });
    }

    /// Sel wajib: kosong → `required`; `check` gagal atau sel tak terbaca → `invalid`.
    fn required<T>(
        &mut self,
        row: &RawRow,
        column: Column,
        check: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        match row.get(column) {
            Cell::Empty => {
                self.push(column, RowErrorCode::Required);
                None
            }
            cell => self.checked(column, cell, check),
        }
    }

    /// Sel opsional: kosong → `Some(None)`; `check` gagal → `invalid` dan `None`.
    fn optional<T>(
        &mut self,
        row: &RawRow,
        column: Column,
        check: impl FnOnce(&str) -> Option<T>,
    ) -> Option<Option<T>> {
        match row.get(column) {
            Cell::Empty => Some(None),
            cell => self.checked(column, cell, check).map(Some),
        }
    }

    fn checked<T>(
        &mut self,
        column: Column,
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

/// Pemeriksa baris berurutan; mengingat username yang sudah muncul (`duplicate_in_file`).
#[derive(Debug, Default)]
pub struct RowChecker {
    seen: HashSet<String>,
}

impl RowChecker {
    /// Baris yang sah, atau semua galat field-nya. Username yang sudah muncul di baris sebelumnya
    /// (dipangkas, tanpa membedakan huruf besar/kecil) ditolak `duplicate_in_file` saja.
    pub fn check(
        &mut self,
        row: &RawRow,
        lookups: &ImportLookups,
    ) -> Result<ImportStudent, Vec<RowError>> {
        let mut errors = Errors {
            row: row.number,
            found: Vec::new(),
        };
        if let Cell::Text(username) = row.get(Column::Username)
            && !self.seen.insert(username.trim().to_lowercase())
        {
            errors.push(Column::Username, RowErrorCode::DuplicateInFile);
            return Err(errors.found);
        }
        let username = errors.required(row, Column::Username, |t| StudentUsername::parse(t).ok());
        let name = errors.required(row, Column::Nama, |t| StudentName::parse(t).ok());
        let class_id = errors.required(row, Column::Kelas, |t| {
            let code = ClassCode::parse(t).ok()?;
            lookups.classes.get(code.as_str()).copied()
        });
        let nisn = errors.optional(row, Column::Nisn, |t| Nisn::parse(t).ok());
        let religion = errors.optional(row, Column::Agama, |t| {
            let t = t.trim();
            lookups.religions.iter().find(|known| *known == t).cloned()
        });
        let session_slot_id = errors.optional(row, Column::Sesi, |t| {
            lookups.slots.get(&t.trim().to_lowercase()).copied()
        });
        let room_id = errors.optional(row, Column::Ruang, |t| {
            lookups.rooms.get(&t.trim().to_lowercase()).copied()
        });
        let password = errors.optional(row, Column::Password, |t| CardPassword::parse(t).ok());
        match (
            username,
            name,
            class_id,
            nisn,
            religion,
            session_slot_id,
            room_id,
            password,
        ) {
            (
                Some(username),
                Some(name),
                Some(class_id),
                Some(nisn),
                Some(religion),
                Some(session_slot_id),
                Some(room_id),
                Some(password),
            ) if errors.found.is_empty() => Ok(ImportStudent {
                row: row.number,
                username,
                nisn,
                name,
                religion,
                class_id,
                session_slot_id,
                room_id,
                password,
            }),
            _ => Err(errors.found),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASS: ClassId = ClassId::from_uuid(Uuid::from_u128(1));
    const SLOT: SessionSlotId = SessionSlotId::from_uuid(Uuid::from_u128(2));
    const ROOM: RoomId = RoomId::from_uuid(Uuid::from_u128(3));

    fn lookups() -> ImportLookups {
        ImportLookups::new(
            vec!["Islam".to_owned(), "Kristen".to_owned()],
            [("X-IPA-1".to_owned(), CLASS)],
            [("Sesi 1".to_owned(), SLOT)],
            [("Lab Komputer".to_owned(), ROOM)],
        )
    }

    fn row(number: u32, cells: &[(Column, &str)]) -> RawRow {
        let mut row = RawRow::new(number);
        for (column, text) in cells {
            row.set(*column, Cell::from_text(text));
        }
        row
    }

    fn codes(errors: &[RowError]) -> Vec<(&'static str, &'static str)> {
        errors
            .iter()
            .map(|e| (e.field.as_str(), e.code.code()))
            .collect()
    }

    #[test]
    fn header_tanpa_huruf_besar_kecil_dan_yang_pertama_dipakai() {
        let header = Header::from_cells([
            Some(" USERNAME "),
            None,
            Some("Nama"),
            Some("catatan"),
            Some("username"),
            Some("Kelas"),
        ]);
        assert_eq!(header.column(0), Some(Column::Username));
        assert_eq!(header.column(1), None);
        assert_eq!(header.column(2), Some(Column::Nama));
        assert_eq!(header.column(3), None);
        assert_eq!(header.column(4), None);
        assert_eq!(header.column(5), Some(Column::Kelas));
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
    fn baris_lengkap_dicocokkan_dengan_master() {
        let mut checker = RowChecker::default();
        let student = checker
            .check(
                &row(
                    2,
                    &[
                        (Column::Username, " ani.01 "),
                        (Column::Nama, "Ani"),
                        (Column::Kelas, "x ipa_1"),
                        (Column::Nisn, "0012345678"),
                        (Column::Agama, "Islam"),
                        (Column::Sesi, "SESI 1"),
                        (Column::Ruang, "lab komputer"),
                        (Column::Password, "rahasia1"),
                    ],
                ),
                &lookups(),
            )
            .expect("sah");
        assert_eq!(student.row, 2);
        assert_eq!(student.username.as_str(), "ani.01");
        assert_eq!(student.class_id, CLASS);
        assert_eq!(student.religion.as_deref(), Some("Islam"));
        assert_eq!(student.session_slot_id, Some(SLOT));
        assert_eq!(student.room_id, Some(ROOM));
        assert_eq!(
            student.password.map(|p| p.expose().to_owned()).as_deref(),
            Some("rahasia1")
        );
    }

    #[test]
    fn sel_opsional_kosong_tidak_diisi() {
        let student = RowChecker::default()
            .check(
                &row(
                    3,
                    &[
                        (Column::Username, "budi"),
                        (Column::Nama, "Budi"),
                        (Column::Kelas, "X-IPA-1"),
                    ],
                ),
                &lookups(),
            )
            .expect("sah");
        assert_eq!(student.nisn, None);
        assert_eq!(student.religion, None);
        assert_eq!(student.session_slot_id, None);
        assert_eq!(student.room_id, None);
        assert_eq!(student.password, None);
    }

    #[test]
    fn semua_galat_field_dilaporkan_urut_kolom() {
        let mut long = row(4, &[(Column::Agama, "islam"), (Column::Sesi, "Sesi 9")]);
        long.set(Column::Nisn, Cell::Unreadable);
        long.set(Column::Kelas, Cell::from_text("XII-IPS-9"));
        long.set(Column::Password, Cell::from_text("123"));
        let errors = RowChecker::default()
            .check(&long, &lookups())
            .expect_err("ditolak");
        assert!(errors.iter().all(|e| e.row == 4));
        assert_eq!(
            codes(&errors),
            [
                ("username", "required"),
                ("nama", "required"),
                ("kelas", "invalid"),
                ("nisn", "invalid"),
                ("agama", "invalid"),
                ("sesi", "invalid"),
                ("password", "invalid"),
            ]
        );
    }

    #[test]
    fn username_kedua_di_berkas_ditolak() {
        let mut checker = RowChecker::default();
        let first = row(
            2,
            &[
                (Column::Username, "Ani"),
                (Column::Nama, "Ani"),
                (Column::Kelas, "X-IPA-1"),
            ],
        );
        let again = row(5, &[(Column::Username, " ani "), (Column::Nama, "Ani 2")]);
        assert!(checker.check(&first, &lookups()).is_ok());
        let errors = checker.check(&again, &lookups()).expect_err("ganda");
        assert_eq!(codes(&errors), [("username", "duplicate_in_file")]);
    }

    #[test]
    fn kode_galat_dan_batasan() {
        assert_eq!(RowErrorCode::SsdStudentStaff.code(), "constraint_violation");
        assert_eq!(
            RowErrorCode::SsdStudentStaff.constraint(),
            Some("ssd_student_staff")
        );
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
