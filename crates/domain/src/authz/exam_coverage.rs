//! Bagian sebuah ujian yang boleh diawasi pelaku (ADR-0034, ADR-0036).

use std::collections::BTreeSet;

use uuid::Uuid;

/// Cakupan satu izin atas satu ujian. Ditolak seluruhnya dinyatakan pemanggil dengan `Option` atau
/// galat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExamCoverage {
    Whole,
    /// Hanya siswa yang kini berada di salah satu sesi atau ruang ini.
    Parts {
        session_slots: BTreeSet<Uuid>,
        rooms: BTreeSet<Uuid>,
    },
}

impl ExamCoverage {
    pub const fn is_whole(&self) -> bool {
        matches!(self, Self::Whole)
    }

    pub fn session_slots(&self) -> Vec<Uuid> {
        match self {
            Self::Whole => Vec::new(),
            Self::Parts { session_slots, .. } => session_slots.iter().copied().collect(),
        }
    }

    pub fn rooms(&self) -> Vec<Uuid> {
        match self {
            Self::Whole => Vec::new(),
            Self::Parts { rooms, .. } => rooms.iter().copied().collect(),
        }
    }

    /// Penugasan yang ada di kedua cakupan; `None` bila tidak ada.
    pub fn intersection(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Whole, rest) | (rest, Self::Whole) => Some(rest),
            (
                Self::Parts {
                    session_slots,
                    rooms,
                },
                Self::Parts {
                    session_slots: other_slots,
                    rooms: other_rooms,
                },
            ) => {
                let session_slots: BTreeSet<_> = &session_slots & &other_slots;
                let rooms: BTreeSet<_> = &rooms & &other_rooms;
                (!session_slots.is_empty() || !rooms.is_empty()).then_some(Self::Parts {
                    session_slots,
                    rooms,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(slots: &[u128], rooms: &[u128]) -> ExamCoverage {
        let ids = |ids: &[u128]| ids.iter().copied().map(Uuid::from_u128).collect();
        ExamCoverage::Parts {
            session_slots: ids(slots),
            rooms: ids(rooms),
        }
    }

    #[test]
    fn irisan_hanya_berisi_penugasan_di_keduanya() {
        let whole = ExamCoverage::Whole;
        assert_eq!(
            whole.clone().intersection(whole.clone()),
            Some(whole.clone())
        );
        assert_eq!(
            whole.clone().intersection(parts(&[1], &[3])),
            Some(parts(&[1], &[3]))
        );
        assert_eq!(
            parts(&[1], &[3]).intersection(whole),
            Some(parts(&[1], &[3]))
        );
        assert_eq!(
            parts(&[1, 2], &[3]).intersection(parts(&[2], &[4])),
            Some(parts(&[2], &[]))
        );
        assert_eq!(parts(&[1], &[3]).intersection(parts(&[2], &[4])), None);
    }
}
