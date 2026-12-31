//! Batas waktu penugasan pengawas (ABAC-06, PRD 3.5; ADR-0035).

use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// Jendela satu sesi ujian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionWindow {
    pub session_slot_id: Uuid,
    pub starts_at: OffsetDateTime,
    /// Sudah termasuk Tambah Waktu.
    pub ends_at: OffsetDateTime,
}

/// `tenant_settings.proctor_assignment_before_minutes` dan `proctor_assignment_after_minutes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignmentLimits {
    pub before: Duration,
    pub after: Duration,
}

/// Izin yang tetap berlaku sesudah jendela berakhir: Laporan Pelanggaran, Daftar Hadir, dan Berita
/// Acara biasanya diselesaikan sesudah ujian.
const OPEN_AFTER_EXAM: &[&str] = &[
    "violations:view",
    "administration:view",
    "administration:update",
];

impl AssignmentLimits {
    /// `permission` boleh dipakai pada `now`: `[mulai − before, selesai + after)` sesi `slot`, atau
    /// dari sesi pertama sampai sesi terakhir tanpa jeda bila `slot` kosong. Tanpa jendela, tertutup.
    pub fn is_open(
        &self,
        permission: &str,
        windows: &[SessionWindow],
        slot: Option<Uuid>,
        now: OffsetDateTime,
    ) -> bool {
        let relevant = || {
            windows
                .iter()
                .filter(move |window| slot.is_none_or(|slot| slot == window.session_slot_id))
        };
        let starts_at = relevant().map(|window| window.starts_at).min();
        let ends_at = relevant().map(|window| window.ends_at).max();
        let (Some(starts_at), Some(ends_at)) = (starts_at, ends_at) else {
            return false;
        };
        starts_at - self.before <= now
            && (now < ends_at + self.after || OPEN_AFTER_EXAM.contains(&permission))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authz::policy::ActionGroup;

    const PAGI: Uuid = Uuid::from_u128(1);
    const SIANG: Uuid = Uuid::from_u128(2);
    const DEFAULT: AssignmentLimits = AssignmentLimits {
        before: Duration::minutes(30),
        after: Duration::minutes(60),
    };
    const TICK: Duration = Duration::microseconds(1);

    fn at(hour: i64, minute: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::hours(hour) + Duration::minutes(minute)
    }

    /// Sesi pagi 07.30–09.00 dan sesi siang 13.00–14.30.
    fn windows() -> [SessionWindow; 2] {
        [
            SessionWindow {
                session_slot_id: PAGI,
                starts_at: at(7, 30),
                ends_at: at(9, 0),
            },
            SessionWindow {
                session_slot_id: SIANG,
                starts_at: at(13, 0),
                ends_at: at(14, 30),
            },
        ]
    }

    /// Terbuka tepat di `from` dan sesaat sebelum `until`, tertutup sesaat sebelum `from` dan tepat
    /// di `until`.
    fn assert_edges(
        limits: AssignmentLimits,
        slot: Option<Uuid>,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) {
        let open = |now| limits.is_open("exams:monitor", &windows(), slot, now);
        assert_eq!(
            [from - TICK, from, until - TICK, until].map(open),
            [false, true, true, false]
        );
    }

    #[test]
    fn batas_tepat_di_tepi_jendela() {
        assert_edges(DEFAULT, Some(PAGI), at(7, 0), at(10, 0));
        assert_edges(DEFAULT, Some(SIANG), at(12, 30), at(15, 30));
        // Seluruh ujian: dari sesi pertama sampai terakhir, termasuk jeda di antaranya.
        assert_edges(DEFAULT, None, at(7, 0), at(15, 30));
        let open = |slot| DEFAULT.is_open("exams:monitor", &windows(), slot, at(11, 0));
        assert!(open(None));
        assert!(!open(Some(PAGI)));
    }

    #[test]
    fn batas_mengikuti_pengaturan() {
        let limits = AssignmentLimits {
            before: Duration::ZERO,
            after: Duration::minutes(5),
        };
        assert_edges(limits, Some(PAGI), at(7, 30), at(9, 5));
    }

    #[test]
    fn dokumen_tidak_ditutup_sesudah_ujian() {
        let mut open_later = Vec::new();
        for def in ActionGroup::ProctoringActions.members() {
            let open = |now| DEFAULT.is_open(def.key, &windows(), None, now);
            assert!(!open(at(6, 59)), "{}", def.key);
            if open(at(24 * 30, 0)) {
                open_later.push(def.key);
            }
        }
        open_later.sort_unstable();
        let mut expected = OPEN_AFTER_EXAM.to_vec();
        expected.sort_unstable();
        assert_eq!(open_later, expected);
    }

    #[test]
    fn tanpa_jendela_tertutup() {
        assert!(!DEFAULT.is_open("violations:view", &[], None, at(8, 0)));
        let other = Some(Uuid::from_u128(3));
        assert!(!DEFAULT.is_open("exams:monitor", &windows(), other, at(8, 0)));
    }
}
