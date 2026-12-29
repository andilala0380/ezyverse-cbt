//! Teguran pengawas (PRD PRC-03, STU-11; Q-165 opsi a, ADR-0028).

use crate::participant::ParticipantStatus;

id_type!(
    /// ID teguran (`exam_warnings.id`).
    WarningId
);

/// Batas panjang pesan teguran dalam karakter, sama dengan v1.6.
pub const WARNING_MAX_CHARS: usize = 300;

/// Peserta berstatus `status` dapat ditegur: hanya yang layar ujiannya masih terbuka.
pub const fn can_be_warned(status: ParticipantStatus) -> bool {
    matches!(
        status,
        ParticipantStatus::Berlangsung | ParticipantStatus::Diblokir
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hanya_peserta_yang_ujiannya_terbuka_dapat_ditegur() {
        assert!(can_be_warned(ParticipantStatus::Berlangsung));
        assert!(can_be_warned(ParticipantStatus::Diblokir));
        assert!(!can_be_warned(ParticipantStatus::Terjadwal));
        assert!(!can_be_warned(ParticipantStatus::Selesai));
    }
}
