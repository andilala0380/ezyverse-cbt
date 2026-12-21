//! Status peserta ujian (PRD EXM-11, 6.5; BE §13.5; Q-130 opsi a). Empat status disimpan;
//! status kelima *Sudah Masuk/Login* tidak disimpan, melainkan diturunkan dari presence dan status
//! `terjadwal` (BE §7.4), sehingga tidak ada perpindahan ke atau darinya.

use crate::identity::UserId;

id_type!(
    /// ID peserta ujian (`exam_participants.id`).
    ParticipantId
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParticipantError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

text_enum!(ParticipantError;
    /// Status peserta (`exam_participants.status`).
    ParticipantStatus, "status", {
        Terjadwal => "terjadwal",
        Berlangsung => "berlangsung",
        Diblokir => "diblokir",
        Selesai => "selesai",
    }
);

text_enum!(ParticipantError;
    /// Peristiwa yang memindahkan status peserta (`participant_status_history.event`): `start`
    /// siswa mulai (F1-11.1), `block` strike mencapai batas (F1-14.1), `unblock` buka blokir
    /// (PRC-05), `submit` siswa mengumpulkan, `force_submit` paksa kumpul staf (PRC-07),
    /// `auto_submit` kumpul otomatis waktu habis (PRC-10), `reopen` Buka Kembali (PRC-06),
    /// `kick` Keluarkan (PRC-08).
    ParticipantEvent, "event", {
        Start => "start",
        Block => "block",
        Unblock => "unblock",
        Submit => "submit",
        ForceSubmit => "force_submit",
        AutoSubmit => "auto_submit",
        Reopen => "reopen",
        Kick => "kick",
    }
);

/// Pelaku perpindahan status (`participant_status_history.actor_type`/`actor_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticipantActor {
    User(UserId),
    System,
}

/// Perpindahan yang tidak ada di diagram EXM-11 (`invalid_transition`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("perpindahan {event:?} dari {from:?} tidak diizinkan")]
pub struct InvalidTransition {
    pub from: ParticipantStatus,
    pub event: ParticipantEvent,
}

/// Status tujuan perpindahan `event` dari `from` menurut diagram EXM-11 (Q-130): delapan
/// perpindahan; selain itu [`InvalidTransition`], termasuk Keluarkan dari `selesai`.
pub fn transition(
    from: ParticipantStatus,
    event: ParticipantEvent,
) -> Result<ParticipantStatus, InvalidTransition> {
    use ParticipantEvent as E;
    use ParticipantStatus as S;
    match (from, event) {
        (S::Terjadwal, E::Start) | (S::Diblokir, E::Unblock) | (S::Selesai, E::Reopen) => {
            Ok(S::Berlangsung)
        }
        (S::Berlangsung, E::Block) => Ok(S::Diblokir),
        (S::Berlangsung, E::Submit | E::ForceSubmit | E::AutoSubmit)
        | (S::Diblokir, E::ForceSubmit | E::AutoSubmit) => Ok(S::Selesai),
        (S::Berlangsung | S::Diblokir, E::Kick) => Ok(S::Terjadwal),
        _ => Err(InvalidTransition { from, event }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUSES: [ParticipantStatus; 4] = [
        ParticipantStatus::Terjadwal,
        ParticipantStatus::Berlangsung,
        ParticipantStatus::Diblokir,
        ParticipantStatus::Selesai,
    ];
    const EVENTS: [ParticipantEvent; 8] = [
        ParticipantEvent::Start,
        ParticipantEvent::Block,
        ParticipantEvent::Unblock,
        ParticipantEvent::Submit,
        ParticipantEvent::ForceSubmit,
        ParticipantEvent::AutoSubmit,
        ParticipantEvent::Reopen,
        ParticipantEvent::Kick,
    ];

    #[test]
    fn hanya_delapan_perpindahan_diagram_yang_diizinkan() {
        use ParticipantEvent as E;
        use ParticipantStatus as S;
        let allowed = [
            (S::Terjadwal, E::Start, S::Berlangsung),
            (S::Berlangsung, E::Block, S::Diblokir),
            (S::Diblokir, E::Unblock, S::Berlangsung),
            (S::Berlangsung, E::Submit, S::Selesai),
            (S::Berlangsung, E::ForceSubmit, S::Selesai),
            (S::Berlangsung, E::AutoSubmit, S::Selesai),
            (S::Diblokir, E::ForceSubmit, S::Selesai),
            (S::Diblokir, E::AutoSubmit, S::Selesai),
            (S::Selesai, E::Reopen, S::Berlangsung),
            (S::Berlangsung, E::Kick, S::Terjadwal),
            (S::Diblokir, E::Kick, S::Terjadwal),
        ];
        for from in STATUSES {
            for event in EVENTS {
                let expected = allowed
                    .iter()
                    .find(|(f, e, _)| *f == from && *e == event)
                    .map(|(_, _, to)| *to)
                    .ok_or(InvalidTransition { from, event });
                assert_eq!(transition(from, event), expected, "{from:?} + {event:?}");
            }
        }
        // Delapan pasangan status asal → tujuan (EXM-11).
        let mut pairs: Vec<_> = allowed.iter().map(|(f, _, t)| (*f, *t)).collect();
        pairs.dedup();
        assert_eq!(pairs.len(), 8);
    }

    #[test]
    fn keluarkan_dari_selesai_dan_kumpul_siswa_terblokir_ditolak() {
        for (from, event) in [
            (ParticipantStatus::Selesai, ParticipantEvent::Kick),
            (ParticipantStatus::Diblokir, ParticipantEvent::Submit),
            (ParticipantStatus::Terjadwal, ParticipantEvent::Kick),
            (ParticipantStatus::Berlangsung, ParticipantEvent::Start),
        ] {
            assert_eq!(
                transition(from, event),
                Err(InvalidTransition { from, event })
            );
        }
    }

    #[test]
    fn teks_status_dan_peristiwa_bolak_balik() {
        for status in STATUSES {
            assert_eq!(ParticipantStatus::parse(status.as_str()), Ok(status));
        }
        for event in EVENTS {
            assert_eq!(ParticipantEvent::parse(event.as_str()), Ok(event));
        }
        assert_eq!(
            ParticipantStatus::parse("sudah_login"),
            Err(ParticipantError::UnknownValue {
                field: "status",
                value: "sudah_login".to_owned()
            })
        );
    }
}
