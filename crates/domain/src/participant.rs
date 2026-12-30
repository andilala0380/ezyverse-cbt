//! Status peserta ujian (PRD EXM-11, 6.5; BE §13.5; Q-130 opsi a). Empat status disimpan;
//! status kelima *Sudah Masuk/Login* tidak disimpan, melainkan diturunkan dari presence dan status
//! `terjadwal` (BE §7.4), sehingga tidak ada perpindahan ke atau darinya.

use time::Duration;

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

text_enum!(ParticipantError;
    /// Status peserta di layar pengawas (PRD PRC-01) dan di `participant_status`: status tersimpan,
    /// ditambah `sudah_login` yang diturunkan dari presence (BE §11.7).
    MonitorStatus, "status", {
        Terjadwal => "terjadwal",
        SudahLogin => "sudah_login",
        Berlangsung => "berlangsung",
        Diblokir => "diblokir",
        Selesai => "selesai",
    }
);

impl MonitorStatus {
    /// Status `stored` siswa yang `online` (presence ada) atau tidak: presence hanya berarti
    /// selama siswa belum mulai.
    pub const fn of(stored: ParticipantStatus, online: bool) -> Self {
        match stored {
            ParticipantStatus::Terjadwal if online => Self::SudahLogin,
            ParticipantStatus::Terjadwal => Self::Terjadwal,
            ParticipantStatus::Berlangsung => Self::Berlangsung,
            ParticipantStatus::Diblokir => Self::Diblokir,
            ParticipantStatus::Selesai => Self::Selesai,
        }
    }
}

/// `exam_force_submits.reason` dan `reason` di `force_submitted`: dikumpulkan sistem karena waktunya
/// habis (ADR-0031, Q-171).
pub const TIME_OVER: &str = "time_over";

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

/// Tindakan pengawas untuk banyak peserta sekaligus (PRC-05, PRC-07). Tiap peserta mengikuti aturan
/// tindakan satuannya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkAction {
    /// *Buka Semua Blokir*.
    Unblock,
    /// *Paksa Kumpul* massal.
    ForceSubmit,
}

text_enum!(ParticipantError;
    /// Alasan seorang peserta dilewati tindakan massal (`skipped[].reason`, PRD 9; Q-170).
    BulkSkip, "reason", {
        // Tidak ada di ujian itu.
        NotFound => "not_found",
        // Di luar cakupan penugasan pengawas.
        Forbidden => "forbidden",
        // Buka Blokir: tidak `diblokir`.
        NotBlocked => "not_blocked",
        // Paksa Kumpul: belum mulai atau sudah dikeluarkan.
        NotRunning => "not_running",
        // Sudah `selesai`.
        Finished => "finished",
        // Gangguan server pada peserta itu; yang lain tetap diproses.
        Failed => "failed",
    }
);

impl BulkAction {
    pub const fn event(self) -> ParticipantEvent {
        match self {
            Self::Unblock => ParticipantEvent::Unblock,
            Self::ForceSubmit => ParticipantEvent::ForceSubmit,
        }
    }

    /// Alasan melewati peserta yang statusnya `from` tidak dapat ditindak.
    pub const fn skip(self, from: ParticipantStatus) -> BulkSkip {
        match (from, self) {
            (ParticipantStatus::Selesai, _) => BulkSkip::Finished,
            (_, Self::Unblock) => BulkSkip::NotBlocked,
            (_, Self::ForceSubmit) => BulkSkip::NotRunning,
        }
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
    fn presence_hanya_mengubah_status_terjadwal() {
        for status in STATUSES {
            let offline = MonitorStatus::of(status, false);
            assert_eq!(offline.as_str(), status.as_str());
            let online = MonitorStatus::of(status, true);
            if status == ParticipantStatus::Terjadwal {
                assert_eq!(online.as_str(), "sudah_login");
            } else {
                assert_eq!(online, offline);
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

    #[test]
    fn tindakan_massal_melewati_tepat_yang_ditolak_satuannya() {
        use BulkAction as A;
        use BulkSkip as K;
        use ParticipantStatus as S;
        for (action, from, skip) in [
            (A::Unblock, S::Terjadwal, Some(K::NotBlocked)),
            (A::Unblock, S::Berlangsung, Some(K::NotBlocked)),
            (A::Unblock, S::Diblokir, None),
            (A::Unblock, S::Selesai, Some(K::Finished)),
            (A::ForceSubmit, S::Terjadwal, Some(K::NotRunning)),
            (A::ForceSubmit, S::Berlangsung, None),
            (A::ForceSubmit, S::Diblokir, None),
            (A::ForceSubmit, S::Selesai, Some(K::Finished)),
        ] {
            let refused = transition(from, action.event())
                .err()
                .map(|refused| action.skip(refused.from));
            assert_eq!(refused, skip, "{action:?} dari {from:?}");
        }
    }
}
