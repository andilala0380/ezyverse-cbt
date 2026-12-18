//! Data master tenant (PRD 6.3, 8). F1-01.1: tahun ajaran (MST-07, Q-110). F1-01.2: kelas
//! (MST-04, Q-111). F1-01.3: mata pelajaran dan jenis ujian berkode (MST-09, Q-112). F1-01.4: sesi
//! dan ruang ujian (MST-06, Q-113).

use time::{Date, Month};
use uuid::Uuid;

id_type!(
    /// ID tahun ajaran.
    AcademicYearId
);

id_type!(
    /// ID kelas.
    ClassId
);

id_type!(
    /// ID mata pelajaran.
    SubjectId
);

id_type!(
    /// ID jenis ujian.
    ExamTypeId
);

id_type!(
    /// ID sesi ujian.
    SessionSlotId
);

id_type!(
    /// ID ruang ujian.
    RoomId
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MasterError {
    #[error("nama tahun ajaran harus YYYY/YYYY dengan tahun kedua = tahun pertama + 1")]
    InvalidAcademicYearName,
    #[error("tanggal mulai tahun ajaran harus sebelum tanggal selesai")]
    InvalidAcademicYearPeriod,
    #[error(
        "kode kelas hanya A–Z, 0–9, dan tanda hubung tunggal di antaranya, paling banyak 32 karakter"
    )]
    InvalidClassCode,
    #[error("jurusan paling banyak 64 karakter")]
    InvalidClassMajor,
    #[error("kode hanya A–Z dan 0–9, 1–10 karakter")]
    InvalidMasterCode,
    #[error("nama wajib dan paling banyak 100 karakter")]
    InvalidMasterName,
    #[error("nama sesi atau ruang wajib dan paling banyak 64 karakter")]
    InvalidSlotName,
    #[error("kapasitas harus bilangan bulat 1–9999")]
    InvalidSlotCapacity,
}

/// Nama tahun ajaran, misalnya `2026/2027` (Q-110).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AcademicYearName(String);

impl AcademicYearName {
    pub fn parse(value: &str) -> Result<Self, MasterError> {
        let year = |text: &str| -> Option<u16> {
            (text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit()))
                .then(|| text.parse().ok())
                .flatten()
        };
        let consecutive = value
            .split_once('/')
            .and_then(|(first, second)| Some((year(first)?, year(second)?)))
            .is_some_and(|(first, second)| first.checked_add(1) == Some(second));
        consecutive
            .then(|| Self(value.to_owned()))
            .ok_or(MasterError::InvalidAcademicYearName)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Rentang tanggal tahun ajaran; mulai selalu sebelum selesai (Q-110).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcademicYearPeriod {
    start: Date,
    end: Date,
}

impl AcademicYearPeriod {
    pub fn new(start: Date, end: Date) -> Result<Self, MasterError> {
        if start < end {
            Ok(Self { start, end })
        } else {
            Err(MasterError::InvalidAcademicYearPeriod)
        }
    }

    pub const fn start(&self) -> Date {
        self.start
    }

    pub const fn end(&self) -> Date {
        self.end
    }
}

/// Kode kelas yang sudah dinormalisasi, misalnya `X-IPA-1` (PRD MST-04, Q-111).
///
/// Spasi di awal dan akhir dibuang, huruf dijadikan kapital, dan setiap deret spasi atau garis
/// bawah menjadi satu `-`. Hasilnya hanya `A–Z`, `0–9`, dan `-` (tidak di awal, akhir, atau
/// berurutan), 1–32 karakter. Keunikan per tenant dibandingkan pada bentuk ini.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClassCode(String);

impl ClassCode {
    pub const MAX_LEN: usize = 32;

    pub fn parse(input: &str) -> Result<Self, MasterError> {
        let mut code = String::with_capacity(input.len());
        let mut gap = false;
        for c in input.trim().chars() {
            if c.is_whitespace() || c == '_' {
                gap = true;
                continue;
            }
            if gap {
                code.push('-');
                gap = false;
            }
            code.push(c.to_ascii_uppercase());
        }
        if gap {
            code.push('-');
        }
        let valid = !code.is_empty()
            && code.len() <= Self::MAX_LEN
            && code
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
            && !code.starts_with('-')
            && !code.ends_with('-')
            && !code.contains("--");
        valid
            .then_some(Self(code))
            .ok_or(MasterError::InvalidClassCode)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Jurusan kelas, teks bebas yang dipangkas (Q-111).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClassMajor(String);

impl ClassMajor {
    pub const MAX_CHARS: usize = 64;

    /// `None` bila kosong setelah dipangkas: kelas tanpa jurusan.
    pub fn parse(input: &str) -> Result<Option<Self>, MasterError> {
        let major = input.trim();
        if major.is_empty() {
            Ok(None)
        } else if major.chars().count() > Self::MAX_CHARS {
            Err(MasterError::InvalidClassMajor)
        } else {
            Ok(Some(Self(major.to_owned())))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Data master yang berbentuk sama untuk beberapa entitas: kode dan nama (MST-09, Q-112) untuk
/// mata pelajaran dan jenis ujian, nama dan kapasitas (MST-06, Q-113) untuk sesi dan ruang. Tipe
/// ini membedakan ID dan nama entitas di galat `not_found`.
pub trait MasterEntity:
    std::fmt::Debug + Clone + Copy + PartialEq + Eq + Send + Sync + 'static
{
    type Id: std::fmt::Debug
        + std::fmt::Display
        + Clone
        + Copy
        + PartialEq
        + Eq
        + Send
        + Sync
        + 'static;

    /// Nama entitas di galat `not_found` (BE §7.2).
    const ENTITY: &'static str;

    fn id_from_uuid(id: Uuid) -> Self::Id;

    fn id_as_uuid(id: Self::Id) -> Uuid;
}

/// Mata pelajaran, misalnya `BING` (MST-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {}

impl MasterEntity for Subject {
    type Id = SubjectId;
    const ENTITY: &'static str = "subject";

    fn id_from_uuid(id: Uuid) -> SubjectId {
        SubjectId::from_uuid(id)
    }

    fn id_as_uuid(id: SubjectId) -> Uuid {
        id.as_uuid()
    }
}

/// Jenis ujian, misalnya `PSAT` (MST-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExamType {}

impl MasterEntity for ExamType {
    type Id = ExamTypeId;
    const ENTITY: &'static str = "exam_type";

    fn id_from_uuid(id: Uuid) -> ExamTypeId {
        ExamTypeId::from_uuid(id)
    }

    fn id_as_uuid(id: ExamTypeId) -> Uuid {
        id.as_uuid()
    }
}

/// Sesi ujian, misalnya `Sesi 1` (MST-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionSlot {}

impl MasterEntity for SessionSlot {
    type Id = SessionSlotId;
    const ENTITY: &'static str = "session_slot";

    fn id_from_uuid(id: Uuid) -> SessionSlotId {
        SessionSlotId::from_uuid(id)
    }

    fn id_as_uuid(id: SessionSlotId) -> Uuid {
        id.as_uuid()
    }
}

/// Ruang ujian, misalnya `Ruang 1` (MST-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {}

impl MasterEntity for Room {
    type Id = RoomId;
    const ENTITY: &'static str = "room";

    fn id_from_uuid(id: Uuid) -> RoomId {
        RoomId::from_uuid(id)
    }

    fn id_as_uuid(id: RoomId) -> Uuid {
        id.as_uuid()
    }
}

/// Kode mata pelajaran atau jenis ujian, bagian kode paket `MAPEL-TINGKAT-JENIS-NNN` (QB-01,
/// Q-112): dipangkas lalu dikapitalkan, hanya `A–Z` dan `0–9` (tanpa `-`, pemisah kode paket),
/// 1–10 karakter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MasterCode(String);

impl MasterCode {
    pub const MAX_LEN: usize = 10;

    pub fn parse(input: &str) -> Result<Self, MasterError> {
        let code = input.trim().to_ascii_uppercase();
        let valid = !code.is_empty()
            && code.len() <= Self::MAX_LEN
            && code
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        valid
            .then_some(Self(code))
            .ok_or(MasterError::InvalidMasterCode)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Nama mata pelajaran atau jenis ujian: wajib, dipangkas, 1–100 karakter, tidak harus unik
/// (Q-112).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MasterName(String);

impl MasterName {
    pub const MAX_CHARS: usize = 100;

    pub fn parse(input: &str) -> Result<Self, MasterError> {
        let name = input.trim();
        if name.is_empty() || name.chars().count() > Self::MAX_CHARS {
            Err(MasterError::InvalidMasterName)
        } else {
            Ok(Self(name.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Nama sesi atau ruang: wajib, dipangkas, 1–64 karakter. Unik per tenant tanpa membedakan huruf
/// besar/kecil (Q-113); keunikan dijaga penyimpanan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SlotName(String);

impl SlotName {
    pub const MAX_CHARS: usize = 64;

    pub fn parse(input: &str) -> Result<Self, MasterError> {
        let name = input.trim();
        if name.is_empty() || name.chars().count() > Self::MAX_CHARS {
            Err(MasterError::InvalidSlotName)
        } else {
            Ok(Self(name.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Kapasitas sesi atau ruang: bilangan bulat 1–9999 (Q-113). Di F1-01.4 hanya disimpan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlotCapacity(u16);

impl SlotCapacity {
    pub const MAX: u16 = 9999;

    pub fn new(value: i64) -> Result<Self, MasterError> {
        u16::try_from(value)
            .ok()
            .filter(|v| (1..=Self::MAX).contains(v))
            .map(Self)
            .ok_or(MasterError::InvalidSlotCapacity)
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

/// Tanggal kalender `YYYY-MM-DD` (BE §10.2); bentuk lain ISO 8601 ditolak.
pub fn parse_date(text: &str) -> Option<Date> {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shaped {
        return None;
    }
    let year = text.get(0..4)?.parse().ok()?;
    let month = Month::try_from(text.get(5..7)?.parse::<u8>().ok()?).ok()?;
    let day = text.get(8..10)?.parse().ok()?;
    Date::from_calendar_date(year, month, day).ok()
}

/// Kebalikan [`parse_date`].
pub fn format_date(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        parse_date(text).expect("tanggal")
    }

    #[test]
    fn nama_tahun_ajaran_berurutan() {
        for ok in ["2026/2027", "1999/2000", "0000/0001"] {
            assert_eq!(AcademicYearName::parse(ok).map(|n| n.0), Ok(ok.to_owned()));
        }
        for bad in [
            "",
            "2026",
            "2026/2026",
            "2026/2028",
            "2027/2026",
            "2026-2027",
            "26/27",
            "2026/2027 ",
            " 2026/2027",
            "2026//2027",
            "+026/2027",
            "９０２６/2027",
            "9999/10000",
        ] {
            assert_eq!(
                AcademicYearName::parse(bad),
                Err(MasterError::InvalidAcademicYearName),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn periode_mulai_sebelum_selesai() {
        let period = AcademicYearPeriod::new(date("2026-07-13"), date("2027-06-30"));
        assert_eq!(
            period.map(|p| (p.start(), p.end())),
            Ok((date("2026-07-13"), date("2027-06-30")))
        );
        for (start, end) in [("2026-07-13", "2026-07-13"), ("2027-06-30", "2026-07-13")] {
            assert_eq!(
                AcademicYearPeriod::new(date(start), date(end)),
                Err(MasterError::InvalidAcademicYearPeriod)
            );
        }
    }

    #[test]
    fn kode_kelas_dinormalisasi() {
        for (input, code) in [
            ("X-IPA-1", "X-IPA-1"),
            ("x ipa 1", "X-IPA-1"),
            (" x  ipa_1 ", "X-IPA-1"),
            ("xi\tips__2", "XI-IPS-2"),
            ("7a", "7A"),
            ("a", "A"),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZ-01234",
                "ABCDEFGHIJKLMNOPQRSTUVWXYZ-01234",
            ),
        ] {
            assert_eq!(
                ClassCode::parse(input).map(|c| c.0),
                Ok(code.to_owned()),
                "{input:?}"
            );
        }
        for bad in [
            "",
            "   ",
            "_",
            "-X",
            "X-",
            "_X",
            "X_",
            "X--IPA",
            "X - IPA",
            "X.IPA",
            "X/IPA",
            "kelas é",
            "ＸＩ",
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ-012345",
        ] {
            assert_eq!(
                ClassCode::parse(bad),
                Err(MasterError::InvalidClassCode),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn jurusan_opsional_dipangkas() {
        assert_eq!(ClassMajor::parse(""), Ok(None));
        assert_eq!(ClassMajor::parse("   "), Ok(None));
        assert_eq!(
            ClassMajor::parse("  Teknik Komputer dan Jaringan "),
            Ok(Some(ClassMajor("Teknik Komputer dan Jaringan".to_owned())))
        );
        let longest = "é".repeat(ClassMajor::MAX_CHARS);
        assert_eq!(
            ClassMajor::parse(&longest).map(|m| m.map(|m| m.0)),
            Ok(Some(longest.clone()))
        );
        assert_eq!(
            ClassMajor::parse(&format!("{longest}x")),
            Err(MasterError::InvalidClassMajor)
        );
    }

    #[test]
    fn kode_master_kapital_tanpa_pemisah() {
        for (input, code) in [
            ("BING", "BING"),
            (" psat ", "PSAT"),
            ("ipa7", "IPA7"),
            ("ABCDEFGHIJ", "ABCDEFGHIJ"),
        ] {
            assert_eq!(
                MasterCode::parse(input).map(|c| c.0),
                Ok(code.to_owned()),
                "{input:?}"
            );
        }
        for bad in [
            "",
            "   ",
            "B-ING",
            "B ING",
            "B_ING",
            "BING.",
            "ABCDEFGHIJK",
            "BAHASAé",
            "ＢＩＮＧ",
        ] {
            assert_eq!(
                MasterCode::parse(bad),
                Err(MasterError::InvalidMasterCode),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn nama_master_wajib_dipangkas() {
        assert_eq!(
            MasterName::parse("  Bahasa Inggris ").map(|n| n.0),
            Ok("Bahasa Inggris".to_owned())
        );
        let longest = "é".repeat(MasterName::MAX_CHARS);
        assert_eq!(
            MasterName::parse(&longest).map(|n| n.0),
            Ok(longest.clone())
        );
        for bad in [String::new(), "  ".to_owned(), format!("{longest}x")] {
            assert_eq!(
                MasterName::parse(&bad),
                Err(MasterError::InvalidMasterName),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn entitas_master_membedakan_id() {
        let id = Uuid::from_u128(5);
        assert_eq!(Subject::id_as_uuid(Subject::id_from_uuid(id)), id);
        assert_eq!(ExamType::id_as_uuid(ExamType::id_from_uuid(id)), id);
        assert_eq!(SessionSlot::id_as_uuid(SessionSlot::id_from_uuid(id)), id);
        assert_eq!(Room::id_as_uuid(Room::id_from_uuid(id)), id);
        assert_eq!(
            (
                Subject::ENTITY,
                ExamType::ENTITY,
                SessionSlot::ENTITY,
                Room::ENTITY
            ),
            ("subject", "exam_type", "session_slot", "room")
        );
    }

    #[test]
    fn nama_sesi_ruang_wajib_dipangkas() {
        assert_eq!(
            SlotName::parse("  Sesi 1 ").map(|n| n.0),
            Ok("Sesi 1".to_owned())
        );
        let longest = "é".repeat(SlotName::MAX_CHARS);
        assert_eq!(SlotName::parse(&longest).map(|n| n.0), Ok(longest.clone()));
        for bad in [String::new(), " \t ".to_owned(), format!("{longest}x")] {
            assert_eq!(
                SlotName::parse(&bad),
                Err(MasterError::InvalidSlotName),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn kapasitas_satu_sampai_9999() {
        assert_eq!(SlotCapacity::new(1).map(SlotCapacity::get), Ok(1));
        assert_eq!(SlotCapacity::new(9999).map(SlotCapacity::get), Ok(9999));
        for bad in [0, -1, 10_000, i64::MAX, i64::MIN] {
            assert_eq!(
                SlotCapacity::new(bad),
                Err(MasterError::InvalidSlotCapacity),
                "{bad}"
            );
        }
    }

    #[test]
    fn tanggal_kalender_ketat() {
        assert_eq!(format_date(date("2028-02-29")), "2028-02-29");
        assert_eq!(format_date(date("0999-01-05")), "0999-01-05");
        for bad in [
            "",
            "2027-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-7-13",
            "2026-07-13T00:00:00Z",
            "2026-W28-1",
            "2026-194",
            "+2026-07-13",
            "2026/07/13",
            "2026-07-1a",
        ] {
            assert_eq!(parse_date(bad), None, "{bad:?}");
        }
    }
}
