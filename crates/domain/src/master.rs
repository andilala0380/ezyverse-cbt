//! Data master tenant (PRD 6.3, 8). F1-01.1: tahun ajaran (MST-07, Q-110).

use time::{Date, Month};

id_type!(
    /// ID tahun ajaran.
    AcademicYearId
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MasterError {
    #[error("nama tahun ajaran harus YYYY/YYYY dengan tahun kedua = tahun pertama + 1")]
    InvalidAcademicYearName,
    #[error("tanggal mulai tahun ajaran harus sebelum tanggal selesai")]
    InvalidAcademicYearPeriod,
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
