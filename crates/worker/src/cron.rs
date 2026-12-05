//! Ekspresi cron 5 kolom (menit, jam, tanggal, bulan, hari) dihitung dalam UTC (Q-049).
//!
//! Setiap kolom menerima `*`, angka, rentang `a-b`, langkah `*/n` / `a-b/n` / `a/n`, dan daftar
//! dengan koma. Hari 0 dan 7 sama-sama Minggu. Seperti cron standar, bila kolom tanggal dan hari
//! sama-sama dibatasi (tidak diawali `*`), cukup salah satu yang cocok. Nama bulan/hari dan
//! makro (`@daily`) tidak didukung.

use std::fmt;

use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronError(String);

impl fmt::Display for CronError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cron tidak valid: {}", self.0)
    }
}

impl std::error::Error for CronError {}

/// Ekspresi cron yang sudah diurai; setiap kolom berupa bitset nilai yang cocok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u64,
    days_of_month: u64,
    months: u64,
    days_of_week: u64,
    dom_star: bool,
    dow_star: bool,
}

/// Batas pencarian [`Cron::next_after`]; ekspresi yang tidak pernah cocok (misalnya 31 Februari)
/// menghasilkan `None` setelah batas ini.
const SEARCH_YEARS: i32 = 5;

impl Cron {
    pub fn parse(text: &str) -> Result<Self, CronError> {
        let fields: Vec<&str> = text.split_whitespace().collect();
        let [minute, hour, dom, month, dow] = fields.as_slice() else {
            return Err(CronError(format!(
                "butuh 5 kolom, ada {} dalam `{text}`",
                fields.len()
            )));
        };
        let mut days_of_week = field(dow, 0, 7)?;
        // 7 = Minggu = 0.
        if days_of_week & (1 << 7) != 0 {
            days_of_week = (days_of_week & !(1 << 7)) | 1;
        }
        Ok(Self {
            minutes: field(minute, 0, 59)?,
            hours: field(hour, 0, 23)?,
            days_of_month: field(dom, 1, 31)?,
            months: field(month, 1, 12)?,
            days_of_week,
            dom_star: dom.starts_with('*'),
            dow_star: dow.starts_with('*'),
        })
    }

    /// Waktu pertama setelah `after` (lebih besar, resolusi menit) yang cocok, dalam UTC.
    pub fn next_after(&self, after: OffsetDateTime) -> Option<OffsetDateTime> {
        let after = after.to_offset(time::UtcOffset::UTC);
        let start = PrimitiveDateTime::new(after.date(), after.time())
            .replace_second(0)
            .ok()?
            .replace_nanosecond(0)
            .ok()?
            .checked_add(Duration::minutes(1))?;
        let limit_year = start.year() + SEARCH_YEARS;
        let mut t = start;
        while t.year() <= limit_year {
            if !bit(self.months, u8::from(t.month())) {
                t = first_of_next_month(t.date())?;
            } else if !self.day_matches(t.date()) {
                t = PrimitiveDateTime::new(t.date().next_day()?, Time::MIDNIGHT);
            } else if !bit(self.hours, t.hour()) {
                t = t.replace_minute(0).ok()?.checked_add(Duration::hours(1))?;
            } else if !bit(self.minutes, t.minute()) {
                t = t.checked_add(Duration::minutes(1))?;
            } else {
                return Some(t.assume_utc());
            }
        }
        None
    }

    fn day_matches(&self, date: Date) -> bool {
        let dom = bit(self.days_of_month, date.day());
        let dow = bit(self.days_of_week, date.weekday().number_days_from_sunday());
        if self.dom_star || self.dow_star {
            dom && dow
        } else {
            dom || dow
        }
    }
}

fn bit(set: u64, value: u8) -> bool {
    set & (1u64 << value) != 0
}

fn first_of_next_month(date: Date) -> Option<PrimitiveDateTime> {
    let (year, month) = match date.month() {
        Month::December => (date.year() + 1, Month::January),
        m => (date.year(), m.next()),
    };
    Some(PrimitiveDateTime::new(
        Date::from_calendar_date(year, month, 1).ok()?,
        Time::MIDNIGHT,
    ))
}

fn number(text: &str, min: u8, max: u8) -> Result<u8, CronError> {
    let value: u8 = text
        .parse()
        .map_err(|_| CronError(format!("`{text}` bukan angka")))?;
    if value < min || value > max {
        return Err(CronError(format!("{value} di luar {min}-{max}")));
    }
    Ok(value)
}

/// Bitset nilai `min..=max` yang cocok dengan satu kolom.
fn field(text: &str, min: u8, max: u8) -> Result<u64, CronError> {
    let mut set = 0u64;
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => {
                let step: u8 = step
                    .parse()
                    .map_err(|_| CronError(format!("langkah `{step}` bukan angka")))?;
                if step == 0 {
                    return Err(CronError("langkah 0".into()));
                }
                (range, Some(step))
            }
            None => (part, None),
        };
        let (low, high) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (number(a, min, max)?, number(b, min, max)?)
        } else {
            let a = number(range, min, max)?;
            // `a/n` berarti dari a sampai batas atas.
            (a, if step.is_some() { max } else { a })
        };
        if low > high {
            return Err(CronError(format!("rentang `{range}` terbalik")));
        }
        let step = step.unwrap_or(1);
        let mut v = low;
        while v <= high {
            set |= 1u64 << v;
            match v.checked_add(step) {
                Some(next) => v = next,
                None => break,
            }
        }
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn next(expr: &str, after: OffsetDateTime) -> OffsetDateTime {
        Cron::parse(expr)
            .expect("parse")
            .next_after(after)
            .expect("ada waktu berikutnya")
    }

    #[test]
    fn jadwal_partition_maintenance_tiap_18_utc() {
        assert_eq!(
            next("0 18 * * *", datetime!(2026-12-05 10:31:12 UTC)),
            datetime!(2026-12-05 18:00 UTC)
        );
        // Tepat di waktu jadwal: berikutnya hari esok (lebih besar, bukan sama).
        assert_eq!(
            next("0 18 * * *", datetime!(2026-12-05 18:00 UTC)),
            datetime!(2026-12-06 18:00 UTC)
        );
    }

    #[test]
    fn langkah_dan_daftar() {
        assert_eq!(
            next("*/5 * * * *", datetime!(2026-12-05 10:31 UTC)),
            datetime!(2026-12-05 10:35 UTC)
        );
        assert_eq!(
            next("10,40 * * * *", datetime!(2026-12-05 10:40 UTC)),
            datetime!(2026-12-05 11:10 UTC)
        );
        assert_eq!(
            next("0 9-17/4 * * *", datetime!(2026-12-05 13:00 UTC)),
            datetime!(2026-12-05 17:00 UTC)
        );
        assert_eq!(
            next("30/15 * * * *", datetime!(2026-12-05 10:50 UTC)),
            datetime!(2026-12-05 11:30 UTC)
        );
    }

    #[test]
    fn pergantian_bulan_tahun_dan_kabisat() {
        assert_eq!(
            next("0 0 1 * *", datetime!(2026-12-31 23:59 UTC)),
            datetime!(2027-01-01 00:00 UTC)
        );
        assert_eq!(
            next("15 6 29 2 *", datetime!(2027-03-01 00:00 UTC)),
            datetime!(2028-02-29 06:15 UTC)
        );
        assert_eq!(
            next("0 0 31 * *", datetime!(2027-04-01 00:00 UTC)),
            datetime!(2027-05-31 00:00 UTC)
        );
    }

    #[test]
    fn tanggal_dan_hari_dibatasi_cukup_salah_satu() {
        // 2026-12-05 Sabtu. Tanggal 10 atau hari Senin: Senin 7 Desember lebih dulu.
        assert_eq!(
            next("0 0 10 * 1", datetime!(2026-12-05 00:00 UTC)),
            datetime!(2026-12-07 00:00 UTC)
        );
        // Hari saja (tanggal `*`): hanya Minggu; 7 sama dengan 0.
        assert_eq!(
            next("0 0 * * 7", datetime!(2026-12-05 00:00 UTC)),
            datetime!(2026-12-06 00:00 UTC)
        );
        assert_eq!(
            Cron::parse("0 0 * * 7").expect("7"),
            Cron::parse("0 0 * * 0").expect("0")
        );
    }

    #[test]
    fn zona_lain_dihitung_dalam_utc() {
        // 00.30 WIB tanggal 6 = 17.30 UTC tanggal 5.
        assert_eq!(
            next("0 18 * * *", datetime!(2026-12-06 00:30 +07:00)),
            datetime!(2026-12-05 18:00 UTC)
        );
    }

    #[test]
    fn tidak_pernah_cocok_menghasilkan_none() {
        let cron = Cron::parse("0 0 31 2 *").expect("parse");
        assert_eq!(cron.next_after(datetime!(2026-12-05 00:00 UTC)), None);
    }

    #[test]
    fn ekspresi_tidak_valid_ditolak() {
        for expr in [
            "",
            "* * * *",
            "* * * * * *",
            "60 * * * *",
            "* 24 * * *",
            "* * 0 * *",
            "* * * 13 *",
            "* * * * 8",
            "*/0 * * * *",
            "5-1 * * * *",
            "a * * * *",
            "@daily",
            "0 0 * JAN *",
        ] {
            assert!(Cron::parse(expr).is_err(), "{expr:?} harus ditolak");
        }
    }
}
