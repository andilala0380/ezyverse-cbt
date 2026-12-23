//! Status peserta ujian (PRD EXM-11, 6.5; BE §13.5; Q-130 opsi a). Empat status disimpan;
//! status kelima *Sudah Masuk/Login* tidak disimpan, melainkan diturunkan dari presence dan status
//! `terjadwal` (BE §7.4), sehingga tidak ada perpindahan ke atau darinya.

use time::{Duration, OffsetDateTime};

use crate::identity::UserId;
use crate::question_bank::{QuestionId, QuestionPartId, QuestionType};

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

/// Hasil siswa menekan Mulai (Q-131).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Begin {
    /// Perpindahan `start` dari `terjadwal`.
    Start,
    /// Sudah `berlangsung`: melanjutkan tanpa perpindahan (misalnya setelah memuat ulang).
    Resume,
}

/// Mulai dari `from`: `berlangsung` melanjutkan; selain itu perpindahan `start`, yang menolak
/// `diblokir` dan `selesai` (Q-131).
pub fn begin(from: ParticipantStatus) -> Result<Begin, InvalidTransition> {
    match from {
        ParticipantStatus::Berlangsung => Ok(Begin::Resume),
        _ => transition(from, ParticipantEvent::Start).map(|_| Begin::Start),
    }
}

/// Satu soal ujian sebagai bahan urutan peserta: opsi dan pasangan urut `sort_order`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderSource {
    pub question_id: QuestionId,
    pub kind: QuestionType,
    pub option_ids: Vec<QuestionPartId>,
    pub pair_ids: Vec<QuestionPartId>,
}

/// Satu baris `participant_question_orders` (PRD 8; Q-131).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOrder {
    pub question_id: QuestionId,
    /// Mulai dari 1.
    pub position: u32,
    /// Opsi PG dan PG Kompleks (diacak bila `shuffle_options`) atau Benar-Salah (urut
    /// `sort_order`); kosong untuk tipe lain.
    pub option_ids: Vec<QuestionPartId>,
    /// Urutan sisi kanan menjodohkan, selalu diacak; kosong untuk tipe lain.
    pub pair_ids: Vec<QuestionPartId>,
}

/// Fisher–Yates; `below(n)` memberi bilangan acak seragam `0..n`.
fn shuffle<T>(items: &mut [T], below: &mut impl FnMut(usize) -> usize) {
    for i in (1..items.len()).rev() {
        items.swap(i, below(i + 1));
    }
}

/// Urutan soal dan opsi peserta dari soal ujian urut `exam_questions.sort_order` (Q-131). Acak
/// diambil dari `below` (CSPRNG di adapter). Pernyataan `multiple_true_false` tetap urut
/// `sort_order` dan tidak disimpan.
pub fn build_order(
    mut questions: Vec<OrderSource>,
    shuffle_questions: bool,
    shuffle_options: bool,
    below: &mut impl FnMut(usize) -> usize,
) -> Vec<QuestionOrder> {
    if shuffle_questions {
        shuffle(&mut questions, below);
    }
    questions
        .into_iter()
        .zip(1..)
        .map(|(source, position)| {
            let option_ids = match source.kind {
                QuestionType::MultipleChoice | QuestionType::ComplexMultipleChoice => {
                    let mut ids = source.option_ids;
                    if shuffle_options {
                        shuffle(&mut ids, below);
                    }
                    ids
                }
                QuestionType::TrueFalse => source.option_ids,
                QuestionType::MultipleTrueFalse | QuestionType::Matching | QuestionType::Essay => {
                    Vec::new()
                }
            };
            let pair_ids = if source.kind == QuestionType::Matching {
                let mut ids = source.pair_ids;
                shuffle(&mut ids, below);
                ids
            } else {
                Vec::new()
            };
            QuestionOrder {
                question_id: source.question_id,
                position,
                option_ids,
                pair_ids,
            }
        })
        .collect()
}

/// Masa berlaku URL media paper sesudah tenggat peserta (BE §14).
pub const PAPER_MEDIA_GRACE: Duration = Duration::minutes(60);

/// Tenggat peserta menurut BE §13.2 tanpa tambahan waktu (Q-132 opsi a; fitur Tambah Waktu belum
/// ada): `started_at + durasi − (late_cut ? max(0, started_at − awal sesi) : 0)`. Durasi efektif
/// tidak pernah negatif, sehingga tenggat tidak pernah mendahului `started_at`. Diserap
/// `domain::exam_time` (F1-09.1).
pub fn deadline(
    started_at: OffsetDateTime,
    duration_minutes: i32,
    session_starts_at: OffsetDateTime,
    late_cut: bool,
) -> OffsetDateTime {
    let duration = Duration::minutes(i64::from(duration_minutes.max(0)));
    let late = if late_cut {
        (started_at - session_starts_at).max(Duration::ZERO)
    } else {
        Duration::ZERO
    };
    started_at + (duration - late).max(Duration::ZERO)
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
    fn mulai_dari_berlangsung_melanjutkan_dan_dari_diblokir_atau_selesai_ditolak() {
        use ParticipantStatus as S;
        assert_eq!(begin(S::Terjadwal), Ok(Begin::Start));
        assert_eq!(begin(S::Berlangsung), Ok(Begin::Resume));
        for from in [S::Diblokir, S::Selesai] {
            assert_eq!(
                begin(from),
                Err(InvalidTransition {
                    from,
                    event: ParticipantEvent::Start
                })
            );
        }
    }

    fn part(n: u128) -> QuestionPartId {
        QuestionPartId::from_uuid(uuid::Uuid::from_u128(n))
    }

    fn source(n: u128, kind: QuestionType, options: &[u128], pairs: &[u128]) -> OrderSource {
        OrderSource {
            question_id: QuestionId::from_uuid(uuid::Uuid::from_u128(n)),
            kind,
            option_ids: options.iter().copied().map(part).collect(),
            pair_ids: pairs.iter().copied().map(part).collect(),
        }
    }

    fn sources() -> Vec<OrderSource> {
        vec![
            source(1, QuestionType::MultipleChoice, &[11, 12, 13], &[]),
            source(2, QuestionType::TrueFalse, &[21, 22], &[]),
            source(3, QuestionType::Matching, &[], &[31, 32, 33]),
            source(4, QuestionType::MultipleTrueFalse, &[], &[]),
            source(5, QuestionType::Essay, &[], &[]),
        ]
    }

    fn at(minutes: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::minutes(minutes)
    }

    #[test]
    fn tenggat_durasi_penuh_tanpa_potong_keterlambatan() {
        // Sesi mulai menit 0, siswa mulai menit 20, durasi 90.
        assert_eq!(deadline(at(20), 90, at(0), false), at(110));
    }

    #[test]
    fn potong_keterlambatan_mengurangi_durasi() {
        assert_eq!(deadline(at(20), 90, at(0), true), at(90));
        // Mulai sebelum jendela dibuka tidak menambah waktu.
        assert_eq!(deadline(at(-5), 90, at(0), true), at(85));
        // Terlambat melebihi durasi: tenggat = saat mulai, tidak mundur.
        assert_eq!(deadline(at(120), 90, at(0), true), at(120));
    }

    fn ids(order: &[QuestionOrder]) -> Vec<u128> {
        order
            .iter()
            .map(|o| o.question_id.as_uuid().as_u128())
            .collect()
    }

    fn parts(ids: &[QuestionPartId]) -> Vec<u128> {
        ids.iter().map(|id| id.as_uuid().as_u128()).collect()
    }

    #[test]
    fn tanpa_acak_soal_dan_opsi_hanya_sisi_kanan_menjodohkan_diacak() {
        // `below` selalu 0: Fisher–Yates menjadi rotasi kiri yang dapat diperiksa.
        let mut calls = Vec::new();
        let order = build_order(sources(), false, false, &mut |n| {
            calls.push(n);
            0
        });
        assert_eq!(ids(&order), vec![1, 2, 3, 4, 5]);
        assert_eq!(
            order.iter().map(|o| o.position).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5]
        );
        assert_eq!(parts(&order[0].option_ids), vec![11, 12, 13]);
        assert_eq!(parts(&order[1].option_ids), vec![21, 22]);
        assert_eq!(parts(&order[2].pair_ids), vec![32, 33, 31]);
        for o in [&order[2], &order[3], &order[4]] {
            assert!(o.option_ids.is_empty());
        }
        for o in [&order[0], &order[1], &order[3], &order[4]] {
            assert!(o.pair_ids.is_empty());
        }
        assert_eq!(calls, vec![3, 2], "hanya pasangan menjodohkan");
    }

    #[test]
    fn acak_soal_dan_opsi_pg_tetapi_benar_salah_tetap() {
        let order = build_order(sources(), true, true, &mut |_| 0);
        assert_eq!(ids(&order), vec![2, 3, 4, 5, 1]);
        assert_eq!(
            order.iter().map(|o| o.position).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5]
        );
        assert_eq!(parts(&order[0].option_ids), vec![21, 22]);
        assert_eq!(parts(&order[4].option_ids), vec![12, 13, 11]);
    }

    proptest::proptest! {
        #[test]
        fn urutan_selalu_permutasi_dari_soal_dan_opsi(seed in proptest::collection::vec(0usize..1000, 64)) {
            let mut next = seed.into_iter().cycle();
            let order = build_order(sources(), true, true, &mut |n| next.next().unwrap_or(0) % n);
            let mut got = ids(&order);
            got.sort_unstable();
            proptest::prop_assert_eq!(got, vec![1, 2, 3, 4, 5]);
            for o in &order {
                let mut options = parts(&o.option_ids);
                options.sort_unstable();
                let mut pairs = parts(&o.pair_ids);
                pairs.sort_unstable();
                match o.question_id.as_uuid().as_u128() {
                    1 => proptest::prop_assert_eq!(options, vec![11, 12, 13]),
                    2 => proptest::prop_assert_eq!(options, vec![21, 22]),
                    3 => proptest::prop_assert_eq!(pairs, vec![31, 32, 33]),
                    _ => proptest::prop_assert!(options.is_empty() && pairs.is_empty()),
                }
            }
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
