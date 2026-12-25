//! Import Excel siswa (PRD MST-02, 3.4; Q-115, Q-118).
//!
//! Format berkas ada di [`crate::sheet_import`]. Nilai diperiksa dengan aturan Q-114; `kelas`
//! dicocokkan dengan kode kelas setelah normalisasi Q-111, `sesi` dan `ruang` dengan nama tanpa
//! membedakan huruf besar/kecil. Penolakan dilaporkan per baris.

use std::collections::HashMap;

use crate::master::{ClassCode, ClassId, RoomId, SessionSlotId};
use crate::sheet_import::{RawRow, RowError, RowReader, SeenUsernames, SheetColumn};
use crate::student::{CardPassword, Nisn, StudentName, StudentUsername};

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

impl SheetColumn for Column {
    const ALL: &'static [Self] = &[
        Self::Username,
        Self::Nama,
        Self::Kelas,
        Self::Nisn,
        Self::Agama,
        Self::Sesi,
        Self::Ruang,
        Self::Password,
    ];

    fn name(self) -> &'static str {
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

/// Pemeriksa baris berurutan; mengingat username yang sudah muncul (`duplicate_in_file`).
#[derive(Debug, Default)]
pub struct RowChecker {
    seen: SeenUsernames,
}

impl RowChecker {
    /// Baris yang sah, atau semua galat field-nya. Username yang sudah muncul di baris sebelumnya
    /// (dipangkas, tanpa membedakan huruf besar/kecil) ditolak `duplicate_in_file` saja.
    pub fn check(
        &mut self,
        row: &RawRow<Column>,
        lookups: &ImportLookups,
    ) -> Result<ImportStudent, Vec<RowError<Column>>> {
        self.seen
            .check(row, Column::Username)
            .map_err(|error| vec![error])?;
        let mut cells = RowReader::new(row);
        let username = cells.required(Column::Username, |t| StudentUsername::parse(t).ok());
        let name = cells.required(Column::Nama, |t| StudentName::parse(t).ok());
        let class_id = cells.required(Column::Kelas, |t| {
            let code = ClassCode::parse(t).ok()?;
            lookups.classes.get(code.as_str()).copied()
        });
        let nisn = cells.optional(Column::Nisn, |t| Nisn::parse(t).ok());
        let religion = cells.optional(Column::Agama, |t| {
            let t = t.trim();
            lookups.religions.iter().find(|known| *known == t).cloned()
        });
        let session_slot_id = cells.optional(Column::Sesi, |t| {
            lookups.slots.get(&t.trim().to_lowercase()).copied()
        });
        let room_id = cells.optional(Column::Ruang, |t| {
            lookups.rooms.get(&t.trim().to_lowercase()).copied()
        });
        let password = cells.optional(Column::Password, |t| CardPassword::parse(t).ok());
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
            ) => Ok(ImportStudent {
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
            _ => Err(cells.into_errors()),
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::sheet_import::Cell;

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
}
