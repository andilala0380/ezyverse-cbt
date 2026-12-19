//! Upload ZIP foto siswa massal (PRD MST-03; BE §12, §14; Q-121).
//!
//! Tiap entri berkas dicocokkan dari namanya: folder di dalam ZIP diabaikan, ekstensi dibuang,
//! lalu nama itu dicocokkan dengan `username` siswa yang belum dihapus tanpa membedakan huruf
//! besar/kecil, dan bila tidak ada, dengan NISN. Entri folder, `__MACOSX/`, dan berkas berawalan
//! `.` dilewati. Dua entri untuk siswa yang sama keduanya ditolak `duplicate_in_file`.

use std::collections::HashMap;

use uuid::Uuid;

use crate::archive::ZipEntryInfo;
use crate::media::original_name;
use crate::student::StudentId;
use crate::tenant::TenantId;

/// Ukuran ZIP terbesar (Q-121: 100 MB).
pub const MAX_ZIP_BYTES: u64 = 100 * 1024 * 1024;
/// Jumlah entri terbesar di direktori pusat ZIP, termasuk yang dilewati (Q-121).
pub const MAX_ZIP_ENTRIES: usize = 5_000;
/// Bawaan `PHOTO_MAX_BYTES`: ukuran foto terbesar setelah dekompresi (Q-121: 2 MB).
pub const DEFAULT_PHOTO_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// `Content-Type` objek ZIP yang diunggah.
pub const ZIP_CONTENT_TYPE: &str = "application/zip";

/// Kunci objek ZIP yang menunggu job: `tenants/{tenant_id}/imports/{id}.zip` (BE §14).
pub fn storage_key(tenant: TenantId, id: Uuid) -> String {
    format!("tenants/{tenant}/imports/{id}.zip")
}

/// Nama yang dicocokkan dengan siswa: komponen terakhir jalur tanpa ekstensi terakhir. `None`
/// untuk entri yang dilewati (folder, `__MACOSX/`, berkas berawalan `.`).
pub fn photo_stem(entry: &ZipEntryInfo) -> Option<&str> {
    let name = entry.name.as_str();
    if entry.is_dir || name.ends_with(['/', '\\']) {
        return None;
    }
    let mut segments = name.split(['/', '\\']);
    if segments.clone().any(|segment| segment == "__MACOSX") {
        return None;
    }
    let file = segments.next_back()?;
    if file.starts_with('.') {
        return None;
    }
    Some(file.rsplit_once('.').map_or(file, |(stem, _)| stem))
}

/// Siswa yang belum dihapus, dicari dari nama entri.
#[derive(Debug, Clone, Default)]
pub struct PhotoTargets {
    usernames: HashMap<String, StudentId>,
    nisns: HashMap<String, StudentId>,
}

impl PhotoTargets {
    /// Dari `(id, username, nisn)` setiap siswa yang belum dihapus.
    pub fn new(students: impl IntoIterator<Item = (StudentId, String, Option<String>)>) -> Self {
        let mut targets = Self::default();
        for (id, username, nisn) in students {
            targets.usernames.insert(username.to_lowercase(), id);
            if let Some(nisn) = nisn {
                targets.nisns.insert(nisn, id);
            }
        }
        targets
    }

    /// Siswa dengan username `stem` (tanpa membedakan huruf besar/kecil), atau NISN `stem`.
    pub fn find(&self, stem: &str) -> Option<StudentId> {
        self.usernames
            .get(&stem.to_lowercase())
            .or_else(|| self.nisns.get(stem))
            .copied()
    }
}

/// Alasan penolakan satu entri (Q-121).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoErrorCode {
    /// Tidak ada siswa dengan username atau NISN itu.
    NotFound,
    /// Siswa yang sama dituju entri lain di ZIP.
    DuplicateInFile,
    /// Bukan jpg, png, atau webp; atau entri tidak dapat dibaca.
    TypeNotAllowed,
    /// Lebih besar dari `PHOTO_MAX_BYTES` setelah dekompresi.
    TooLarge,
}

impl PhotoErrorCode {
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::DuplicateInFile => "duplicate_in_file",
            Self::TypeNotAllowed => "type_not_allowed",
            Self::TooLarge => "too_large",
        }
    }
}

/// Satu entri yang akan diproses, dengan siswa tujuannya atau alasan penolakannya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedPhoto {
    /// Posisi entri di direktori pusat, mulai 0.
    pub index: usize,
    /// Nomor entri untuk laporan (`index + 1`).
    pub row: u32,
    /// Nama entri untuk laporan: tanpa karakter kontrol, maks. 255 karakter.
    pub name: String,
    pub target: Result<StudentId, PhotoErrorCode>,
}

/// Entri yang diproses, berurutan; entri yang dilewati tidak ikut.
pub fn plan(entries: &[ZipEntryInfo], targets: &PhotoTargets) -> Vec<PlannedPhoto> {
    let mut planned: Vec<PlannedPhoto> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let stem = photo_stem(entry)?;
            Some(PlannedPhoto {
                index,
                row: u32::try_from(index + 1).unwrap_or(u32::MAX),
                name: original_name(Some(&entry.name)).unwrap_or_default(),
                target: targets.find(stem).ok_or(PhotoErrorCode::NotFound),
            })
        })
        .collect();
    let mut uses: HashMap<StudentId, usize> = HashMap::new();
    for id in planned.iter().filter_map(|photo| photo.target.ok()) {
        *uses.entry(id).or_default() += 1;
    }
    for photo in &mut planned {
        if let Ok(id) = photo.target
            && uses.get(&id).is_some_and(|count| *count > 1)
        {
            photo.target = Err(PhotoErrorCode::DuplicateInFile);
        }
    }
    planned
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> ZipEntryInfo {
        ZipEntryInfo {
            name: name.to_owned(),
            is_dir: false,
            compressed_size: 10,
            size: 10,
        }
    }

    fn student(n: u128) -> StudentId {
        StudentId::from_uuid(Uuid::from_u128(n))
    }

    fn targets() -> PhotoTargets {
        PhotoTargets::new([
            (student(1), "Budi".to_owned(), Some("0012345678".to_owned())),
            (student(2), "siti".to_owned(), None),
            (
                student(3),
                "0099999999".to_owned(),
                Some("0011111111".to_owned()),
            ),
        ])
    }

    #[test]
    fn nama_tanpa_folder_dan_ekstensi() {
        assert_eq!(photo_stem(&file("budi.jpg")), Some("budi"));
        assert_eq!(photo_stem(&file("kelas 7/a/budi.JPG")), Some("budi"));
        assert_eq!(photo_stem(&file("kelas\\budi.png")), Some("budi"));
        assert_eq!(photo_stem(&file("budi.foto.webp")), Some("budi.foto"));
        assert_eq!(photo_stem(&file("budi")), Some("budi"));
    }

    #[test]
    fn folder_macosx_dan_berkas_tersembunyi_dilewati() {
        assert_eq!(photo_stem(&file("kelas7/")), None);
        let mut dir = file("kelas7");
        dir.is_dir = true;
        assert_eq!(photo_stem(&dir), None);
        assert_eq!(photo_stem(&file("__MACOSX/._budi.jpg")), None);
        assert_eq!(photo_stem(&file("foto/__MACOSX/budi.jpg")), None);
        assert_eq!(photo_stem(&file(".DS_Store")), None);
        assert_eq!(photo_stem(&file("foto/.budi.jpg")), None);
    }

    #[test]
    fn username_tanpa_huruf_besar_kecil_lalu_nisn() {
        let targets = targets();
        assert_eq!(targets.find("budi"), Some(student(1)));
        assert_eq!(targets.find("SITI"), Some(student(2)));
        assert_eq!(targets.find("0012345678"), Some(student(1)));
        // Username didahulukan dari NISN siswa lain.
        assert_eq!(targets.find("0099999999"), Some(student(3)));
        assert_eq!(targets.find("0011111111"), Some(student(3)));
        assert_eq!(targets.find("andi"), None);
        assert_eq!(targets.find(""), None);
    }

    #[test]
    fn rencana_entri_dengan_nomor_dan_duplikat() {
        let entries = [
            file("foto/"),
            file("budi.jpg"),
            file("__MACOSX/._budi.jpg"),
            file("andi.png"),
            file("Siti.webp"),
            file("0012345678.png"),
            file("x\u{0}y.jpg"),
        ];
        let planned = plan(&entries, &targets());
        let summary: Vec<(usize, u32, &str, Result<StudentId, PhotoErrorCode>)> = planned
            .iter()
            .map(|p| (p.index, p.row, p.name.as_str(), p.target))
            .collect();
        assert_eq!(
            summary,
            [
                (1, 2, "budi.jpg", Err(PhotoErrorCode::DuplicateInFile)),
                (3, 4, "andi.png", Err(PhotoErrorCode::NotFound)),
                (4, 5, "Siti.webp", Ok(student(2))),
                (5, 6, "0012345678.png", Err(PhotoErrorCode::DuplicateInFile)),
                (6, 7, "xy.jpg", Err(PhotoErrorCode::NotFound)),
            ]
        );
    }

    #[test]
    fn nama_laporan_dipotong() {
        let long = format!("{}.jpg", "a".repeat(300));
        let planned = plan(&[file(&long)], &targets());
        assert_eq!(planned[0].name.chars().count(), 255);
    }

    #[test]
    fn kode_galat_dan_kunci() {
        assert_eq!(PhotoErrorCode::NotFound.code(), "not_found");
        assert_eq!(PhotoErrorCode::DuplicateInFile.code(), "duplicate_in_file");
        assert_eq!(PhotoErrorCode::TypeNotAllowed.code(), "type_not_allowed");
        assert_eq!(PhotoErrorCode::TooLarge.code(), "too_large");
        let tenant = TenantId::from_uuid(Uuid::from_u128(0xa));
        let id = Uuid::from_u128(0xb);
        assert_eq!(
            storage_key(tenant, id),
            format!("tenants/{tenant}/imports/{id}.zip")
        );
    }
}
