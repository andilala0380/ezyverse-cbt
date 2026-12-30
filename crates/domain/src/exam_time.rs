//! Batas waktu ujian (PRD EXM-07, EXM-10, PRC-10; BE §13.2). Satu-satunya tempat menghitung
//! jendela sesi dan tenggat peserta.
//!
//! Tambahan waktu juga memperpanjang jendela sesi, seperti v1.6 (Q-001 opsi b).
//!
//! Berbeda dari v1.6 menurut BE §13.2: batas simpan jawaban ikut dipotong keterlambatan. Server
//! v1.6 hanya memotong sisa waktu di layar, sedangkan jawaban tetap diterima selama durasi penuh.

use time::{Duration, OffsetDateTime};

/// Submit masih diterima selama ini sesudah jendela sesi berakhir (EXM-10).
const SUBMIT_GRACE: Duration = Duration::minutes(15);

/// Jeda sesudah tenggat peserta sebelum server mengumpulkan sendiri (PRC-10).
const AUTO_SUBMIT_GRACE: Duration = Duration::minutes(2);

/// Sisa waktu yang harus dilampaui agar ujian bisa dibuka kembali (PRC-06, ADR-0030).
const REOPEN_MARGIN: Duration = Duration::seconds(30);

/// Tambahan waktu terbanyak dalam satu tindakan, dalam menit (PRC-04).
pub const EXTENSION_MAX_MINUTES: i32 = 120;

/// Batas panjang alasan tambah waktu dalam karakter (PRC-04).
pub const EXTENSION_REASON_MAX_CHARS: usize = 200;

/// Aturan waktu satu ujian bagi satu peserta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExamTime {
    /// Awal jendela sesi.
    pub starts_at: OffsetDateTime,
    /// Akhir jendela sesi, sebelum tambahan waktu.
    pub ends_at: OffsetDateTime,
    pub duration_minutes: i32,
    /// Potong Waktu Keterlambatan (EXM-07).
    pub late_cut: bool,
    /// Jumlah semua tambahan waktu peserta.
    pub extension_minutes: u32,
}

/// Ujian mulai dipantau selama ini sebelum jendela sesinya dibuka (ADR-0024; sama dengan ABAC-06).
pub const MONITOR_LEAD: Duration = Duration::minutes(30);

impl ExamTime {
    fn extension(&self) -> Duration {
        Duration::minutes(i64::from(self.extension_minutes))
    }

    /// Akhir jendela sesi, termasuk tambahan waktunya (Q-001).
    pub fn window_ends_at(&self) -> OffsetDateTime {
        self.ends_at + self.extension()
    }

    /// Jendela sesi sedang terbuka; kedua ujungnya termasuk.
    pub fn is_open(&self, now: OffsetDateTime) -> bool {
        self.starts_at <= now && now <= self.window_ends_at()
    }

    /// Jendela sesi sudah berakhir, termasuk tambahan waktunya.
    pub fn is_over(&self, now: OffsetDateTime) -> bool {
        now > self.window_ends_at()
    }

    /// Durasi peserta setelah dipotong keterlambatan dan ditambah; negatif bila ia terlambat
    /// melebihi durasinya.
    fn allowance(&self, started_at: OffsetDateTime) -> Duration {
        let late = if self.late_cut {
            (started_at - self.starts_at).max(Duration::ZERO)
        } else {
            Duration::ZERO
        };
        Duration::minutes(i64::from(self.duration_minutes)) - late + self.extension()
    }

    /// Tenggat peserta. Durasi efektif tidak pernah negatif, sehingga tenggat tidak pernah
    /// mendahului `started_at`.
    pub fn deadline(&self, started_at: OffsetDateTime) -> OffsetDateTime {
        started_at + self.allowance(started_at).max(Duration::ZERO)
    }

    /// Tambahan menit terkecil agar ujian yang sudah dikumpulkan bisa dibuka kembali: sisa waktu
    /// menurut tenggat peserta dan jendela sesi lebih dari 30 detik (ADR-0030). 0 bila sudah cukup.
    pub fn minutes_to_reopen(&self, started_at: OffsetDateTime, now: OffsetDateTime) -> i64 {
        let ends_at = (started_at + self.allowance(started_at)).min(self.window_ends_at());
        let short = REOPEN_MARGIN - (ends_at - now);
        if short.is_negative() {
            0
        } else {
            short.whole_minutes() + 1
        }
    }

    /// Jawaban diterima sejak sesi mulai sampai tenggat peserta atau akhir jendela, mana yang
    /// lebih dulu, ditambah toleransi tenant.
    pub fn accepts_answer(
        &self,
        started_at: OffsetDateTime,
        tolerance: Duration,
        now: OffsetDateTime,
    ) -> bool {
        let until = self.deadline(started_at).min(self.window_ends_at()) + tolerance;
        self.starts_at <= now && now <= until
    }

    /// Submit diterima sejak sesi mulai sampai 15 menit sesudah jendela berakhir.
    pub fn accepts_submit(&self, now: OffsetDateTime) -> bool {
        self.starts_at <= now && now <= self.window_ends_at() + SUBMIT_GRACE
    }

    /// Peserta lewat tenggat lebih dari 2 menit dan boleh dikumpulkan otomatis.
    pub fn auto_submit_due(&self, started_at: OffsetDateTime, now: OffsetDateTime) -> bool {
        now > self.deadline(started_at) + AUTO_SUBMIT_GRACE
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use time::UtcOffset;

    use super::*;

    const TOLERANCE: Duration = Duration::minutes(5);

    fn at(minutes: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::minutes(minutes)
    }

    /// Sesi menit 0–120, durasi 90.
    fn exam(late_cut: bool, extension_minutes: u32) -> ExamTime {
        ExamTime {
            starts_at: at(0),
            ends_at: at(120),
            duration_minutes: 90,
            late_cut,
            extension_minutes,
        }
    }

    const SECOND: Duration = Duration::SECOND;

    #[test]
    fn tenggat_durasi_penuh_tanpa_potong_keterlambatan() {
        assert_eq!(exam(false, 0).deadline(at(20)), at(110));
        assert_eq!(exam(false, 10).deadline(at(20)), at(120));
    }

    #[test]
    fn potong_keterlambatan_mengurangi_durasi() {
        assert_eq!(exam(true, 0).deadline(at(20)), at(90));
        // Mulai sebelum jendela dibuka tidak menambah waktu.
        assert_eq!(exam(true, 0).deadline(at(-5)), at(85));
        // Terlambat melebihi durasi: tenggat = saat mulai, tidak mundur.
        assert_eq!(exam(true, 0).deadline(at(100)), at(100));
        // Tambahan waktu menutup kekurangannya dahulu.
        assert_eq!(exam(true, 15).deadline(at(100)), at(105));
    }

    #[test]
    fn jendela_termasuk_kedua_ujung_dan_ikut_tambahan_waktu() {
        let exam_time = exam(false, 0);
        assert!(!exam_time.is_open(at(0) - SECOND));
        assert!(exam_time.is_open(at(0)));
        assert!(exam_time.is_open(at(120)));
        assert!(!exam_time.is_open(at(120) + SECOND));
        assert!(exam(false, 30).is_open(at(150)));
        assert!(!exam(false, 30).is_open(at(150) + SECOND));
    }

    #[test]
    fn jawaban_dibatasi_tenggat_atau_jendela_ditambah_toleransi() {
        let accepts = |e: ExamTime, start, now| e.accepts_answer(at(start), TOLERANCE, now);
        // Tenggat peserta (menit 90) lebih dulu.
        assert!(!accepts(exam(false, 0), 0, at(0) - SECOND));
        assert!(accepts(exam(false, 0), 0, at(95)));
        assert!(!accepts(exam(false, 0), 0, at(95) + SECOND));
        // Akhir jendela (menit 120) lebih dulu.
        assert!(accepts(exam(false, 0), 60, at(125)));
        assert!(!accepts(exam(false, 0), 60, at(125) + SECOND));
        // Potong keterlambatan juga memajukan batas simpan.
        assert!(accepts(exam(true, 0), 20, at(95)));
        assert!(!accepts(exam(true, 0), 20, at(95) + SECOND));
    }

    #[test]
    fn submit_sampai_15_menit_sesudah_jendela() {
        assert!(!exam(false, 0).accepts_submit(at(0) - SECOND));
        assert!(exam(false, 0).accepts_submit(at(135)));
        assert!(!exam(false, 0).accepts_submit(at(135) + SECOND));
        assert!(exam(false, 10).accepts_submit(at(145)));
    }

    #[test]
    fn kumpul_otomatis_sesudah_lewat_2_menit() {
        assert!(!exam(false, 0).auto_submit_due(at(0), at(92)));
        assert!(exam(false, 0).auto_submit_due(at(0), at(92) + SECOND));
    }

    #[test]
    fn buka_kembali_perlu_sisa_lebih_dari_30_detik() {
        let half = Duration::seconds(30);
        // Tenggat peserta (menit 90) lebih dulu.
        let needed = |now| exam(false, 0).minutes_to_reopen(at(0), now);
        assert_eq!(needed(at(90) - half - SECOND), 0);
        assert_eq!(needed(at(90) - half), 1);
        assert_eq!(needed(at(90)), 1);
        assert_eq!(needed(at(90) + half - SECOND), 1);
        assert_eq!(needed(at(90) + half), 2);
        assert_eq!(exam(false, 5).minutes_to_reopen(at(0), at(94)), 0);
        // Akhir jendela (menit 120) lebih dulu, walaupun durasinya masih 60 menit.
        assert_eq!(exam(false, 0).minutes_to_reopen(at(60), at(120)), 1);
        // Terlambat 100 menit dari durasi 90: kekurangan 10 menit itu ikut dihitung.
        assert_eq!(exam(true, 0).minutes_to_reopen(at(100), at(100)), 11);
    }

    /// Aturan acuan v1.6, disalin dari `exam_time.go` dan `student_exam_usecase.go`.
    mod v16 {
        use super::*;

        /// `remainingExamTime` untuk peserta yang sudah mulai.
        pub fn remaining(e: &ExamTime, entry: OffsetDateTime, now: OffsetDateTime) -> Duration {
            let duration = Duration::minutes(i64::from(e.duration_minutes)) + e.extension();
            let mut remaining = duration - (now - entry);
            if e.late_cut {
                let late = now - e.starts_at;
                if late > Duration::ZERO && duration - late < remaining {
                    remaining = duration - late;
                }
            }
            remaining.max(Duration::ZERO)
        }

        pub fn can_start(e: &ExamTime, now: OffsetDateTime) -> bool {
            !(now < e.starts_at || now > e.ends_at + e.extension())
        }

        pub fn can_save(e: &ExamTime, entry: OffsetDateTime, now: OffsetDateTime) -> bool {
            let duration = Duration::minutes(i64::from(e.duration_minutes));
            !(now < e.starts_at
                || now > e.ends_at + Duration::minutes(5) + e.extension()
                || now > entry + duration + e.extension() + Duration::minutes(5))
        }

        pub fn can_submit(e: &ExamTime, now: OffsetDateTime) -> bool {
            !(now < e.starts_at || now > e.ends_at + Duration::minutes(15) + e.extension())
        }
    }

    /// Kasus `TestRemainingExamTime` v1.6 untuk peserta yang sudah mulai; `now` = menit 0.
    #[test]
    fn paritas_kasus_uji_v16() {
        let now = at(0);
        // (nama, potong, mulai, awal sesi, tambahan, sisa)
        let cases = [
            ("30 menit berjalan", false, -30, -30, 0, 60),
            ("30 menit berjalan, +10", false, -30, -30, 10, 70),
            ("waktu habis, +20 menyisakan 15", false, -95, -95, 20, 15),
            ("tidak pernah negatif", false, -200, -200, 0, 0),
            ("terlambat, tambahan tetap dihitung", true, -10, -40, 15, 65),
        ];
        for (name, late_cut, entry, start, extension_minutes, expected) in cases {
            let e = ExamTime {
                starts_at: at(start),
                ends_at: at(start + 240),
                duration_minutes: 90,
                late_cut,
                extension_minutes,
            };
            let left = (e.deadline(at(entry)) - now).max(Duration::ZERO);
            assert_eq!(left, Duration::minutes(expected), "{name}");
            assert_eq!(v16::remaining(&e, at(entry), now), left, "acuan: {name}");
        }
    }

    /// Waktu dalam detik terhadap awal sesi, agar batas menit ikut terlewati.
    fn sec(seconds: i64) -> OffsetDateTime {
        at(0) + Duration::seconds(seconds)
    }

    prop_compose! {
        fn exam_times()(
            window in 1i64..600,
            duration_minutes in 1i32..600,
            late_cut: bool,
            extension_minutes in 0u32..240,
        ) -> ExamTime {
            ExamTime {
                starts_at: at(0),
                ends_at: at(window),
                duration_minutes,
                late_cut,
                extension_minutes,
            }
        }
    }

    proptest! {
        #[test]
        fn durasi_efektif_tidak_pernah_negatif(e in exam_times(), start in -3_600i64..72_000) {
            prop_assert!(e.deadline(sec(start)) >= sec(start));
        }

        #[test]
        fn tambahan_waktu_tidak_pernah_memajukan_batas(
            e in exam_times(), start in 0i64..36_000, now in 0i64..100_000, more in 0u32..=120,
        ) {
            let longer = ExamTime { extension_minutes: e.extension_minutes + more, ..e };
            let (start, now) = (sec(start), sec(now));
            prop_assert!(longer.deadline(start) >= e.deadline(start));
            prop_assert!(!e.is_open(now) || longer.is_open(now));
            prop_assert!(!e.accepts_submit(now) || longer.accepts_submit(now));
            prop_assert!(!e.accepts_answer(start, TOLERANCE, now)
                || longer.accepts_answer(start, TOLERANCE, now));
        }

        #[test]
        fn hasil_sama_untuk_wib_wita_wit(
            e in exam_times(), start in 0i64..36_000, now in -3_600i64..100_000,
        ) {
            let (start, now) = (sec(start), sec(now));
            for hours in [7, 8, 9] {
                let zone = UtcOffset::from_hms(hours, 0, 0).unwrap();
                let local = ExamTime {
                    starts_at: e.starts_at.to_offset(zone),
                    ends_at: e.ends_at.to_offset(zone),
                    ..e
                };
                let (s, n) = (start.to_offset(zone), now.to_offset(zone));
                prop_assert_eq!(local.deadline(s), e.deadline(start));
                prop_assert_eq!(local.is_open(n), e.is_open(now));
                prop_assert_eq!(local.accepts_answer(s, TOLERANCE, n),
                    e.accepts_answer(start, TOLERANCE, now));
                prop_assert_eq!(local.accepts_submit(n), e.accepts_submit(now));
                prop_assert_eq!(local.auto_submit_due(s, n), e.auto_submit_due(start, now));
            }
        }

        #[test]
        fn paritas_v16(
            e in exam_times(), start in 0i64..36_000, after in 0i64..72_000, now in -3_600i64..100_000,
        ) {
            let start = sec(start);
            // Sisa waktu hanya bermakna sesudah peserta mulai.
            let later = start + Duration::seconds(after);
            prop_assert_eq!((e.deadline(start) - later).max(Duration::ZERO),
                v16::remaining(&e, start, later));
            let now = sec(now);
            prop_assert_eq!(e.is_open(now), v16::can_start(&e, now));
            prop_assert_eq!(e.accepts_submit(now), v16::can_submit(&e, now));
            // Tanpa potong keterlambatan batas simpan sama; dengan potongan, v2 lebih ketat.
            let full = ExamTime { late_cut: false, ..e };
            prop_assert_eq!(full.accepts_answer(start, TOLERANCE, now),
                v16::can_save(&full, start, now));
            prop_assert!(!e.accepts_answer(start, TOLERANCE, now) || v16::can_save(&e, start, now));
        }
    }
}
