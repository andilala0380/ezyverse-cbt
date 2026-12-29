//! Penilaian otomatis (PRD RES-01; BE §13.4; ADR-0006; Q-146 opsi a). Aturannya diporting apa
//! adanya dari v1.6, termasuk urutan operasi hitungnya, sehingga nilai hasil hitung ulang data v1.x
//! sama persis.

use serde_json::{Map, Value};

use crate::answer::{AnswerValue, contains};
use crate::question_bank::QuestionPartId;

/// Kunci jawaban satu soal. Tanpa `Debug`: kunci tidak boleh masuk log.
pub enum AnswerKey {
    /// Pilihan Ganda dan Benar/Salah: opsi yang benar.
    SingleChoice { correct: Vec<QuestionPartId> },
    /// PG Kompleks: opsi yang benar.
    ComplexChoice { correct: Vec<QuestionPartId> },
    /// Benar/Salah Majemuk: setiap pernyataan dan nilainya.
    Statements(Vec<(QuestionPartId, bool)>),
    /// Menjodohkan: setiap pasangan dan teks kanannya, serta urutan sisi kanan yang dilihat peserta.
    Matching {
        pairs: Vec<(QuestionPartId, String)>,
        right_order: Vec<QuestionPartId>,
    },
    /// Uraian: dinilai guru; 0 selama belum dikoreksi.
    Essay,
}

impl AnswerKey {
    /// Kunci dalam bentuk jawabannya (ADR-0027), kecuali `SingleChoice` yang berupa daftar ID
    /// opsi; `None` untuk uraian.
    pub fn as_answer(&self) -> Option<Value> {
        let ids = |ids: &[QuestionPartId]| {
            Value::Array(ids.iter().map(|id| id.to_string().into()).collect())
        };
        Some(match self {
            Self::SingleChoice { correct } | Self::ComplexChoice { correct } => ids(correct),
            Self::Statements(statements) => Value::Object(
                statements
                    .iter()
                    .map(|(id, truth)| (id.to_string(), Value::Bool(*truth)))
                    .collect(),
            ),
            Self::Matching { pairs, right_order } => {
                let mut matches = Map::new();
                for (pair, _) in pairs {
                    if let Some(index) = right_order.iter().position(|right| right == pair) {
                        matches.insert(pair.to_string(), index.into());
                    }
                }
                Value::Object(matches)
            }
            Self::Essay => return None,
        })
    }
}

/// Hasil penilaian satu soal yang dijawab (ADR-0027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Skor penuh.
    Correct,
    /// Skor di antara 0 dan bobot.
    Partial,
    /// Skor 0.
    Wrong,
    /// Uraian: dinilai guru.
    Ungraded,
}

impl Mark {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Correct => "correct",
            Self::Partial => "partial",
            Self::Wrong => "wrong",
            Self::Ungraded => "ungraded",
        }
    }
}

/// Skor otomatis satu soal.
struct Score {
    points: f64,
    /// Semua bagian tepat, dari jumlah bagiannya: skor pecahan bisa meleset tipis dari bobot.
    full: bool,
}

impl Score {
    const ZERO: Self = Self {
        points: 0.0,
        full: false,
    };
}

/// Satu soal paper peserta beserta jawabannya; `None` bila tidak pernah dijawab.
pub struct ScoredQuestion {
    pub weight: f64,
    pub key: AnswerKey,
    pub answer: Option<AnswerValue>,
}

impl ScoredQuestion {
    /// Hasil dan skor soal ini, dari penilaian yang sama dengan [`final_score`]; `None` bila belum
    /// dijawab atau dikosongkan. Uraian tidak punya skor.
    pub fn mark(&self) -> Option<(Mark, Option<f64>)> {
        if self.answer.as_ref().is_none_or(AnswerValue::is_blank) {
            return None;
        }
        if matches!(self.key, AnswerKey::Essay) {
            return Some((Mark::Ungraded, None));
        }
        let Score { points, full } = self.score();
        let mark = if full {
            Mark::Correct
        } else if points > 0.0 {
            Mark::Partial
        } else {
            Mark::Wrong
        };
        Some((mark, Some(points)))
    }

    /// Skor soal ini, dari 0 sampai bobotnya.
    fn score(&self) -> Score {
        let Some(AnswerValue(answer)) = &self.answer else {
            return Score::ZERO;
        };
        match (&self.key, answer) {
            (AnswerKey::SingleChoice { correct }, Value::String(id)) if contains(correct, id) => {
                Score {
                    points: self.weight,
                    full: true,
                }
            }
            (AnswerKey::ComplexChoice { correct }, Value::Array(chosen)) if !correct.is_empty() => {
                let right = count(chosen.iter(), |id| {
                    id.as_str().is_some_and(|id| contains(correct, id))
                });
                let wrong = chosen.len() as f64 - right;
                let ratio = (right - wrong) / correct.len() as f64;
                if ratio > 0.0 {
                    Score {
                        points: ratio * self.weight,
                        full: wrong == 0.0 && right == correct.len() as f64,
                    }
                } else {
                    Score::ZERO
                }
            }
            (AnswerKey::Statements(statements), Value::Object(marks)) if !statements.is_empty() => {
                let right = count(statements.iter(), |(id, truth)| {
                    marks.get(&id.to_string()).and_then(Value::as_bool) == Some(*truth)
                });
                self.share(right, statements.len())
            }
            (AnswerKey::Matching { pairs, right_order }, Value::Object(matches))
                if !pairs.is_empty() =>
            {
                let right_text = |id: &QuestionPartId| {
                    pairs
                        .iter()
                        .find(|(pair, _)| pair == id)
                        .map(|(_, text)| text.trim())
                };
                // Teks yang dibandingkan, bukan ID: sisi kanan yang isinya sama saling menggantikan.
                let right = count(pairs.iter(), |(left, text)| {
                    matches
                        .get(&left.to_string())
                        .and_then(Value::as_u64)
                        .and_then(|index| right_order.get(usize::try_from(index).ok()?))
                        .and_then(right_text)
                        == Some(text.trim())
                });
                self.share(right, pairs.len())
            }
            _ => Score::ZERO,
        }
    }

    /// Bobot dibagi rata per bagian.
    fn share(&self, right: f64, parts: usize) -> Score {
        let parts = parts as f64;
        Score {
            points: right * (self.weight / parts),
            full: right == parts,
        }
    }
}

fn count<T>(items: impl Iterator<Item = T>, matches: impl Fn(&T) -> bool) -> f64 {
    items.filter(matches).count() as f64
}

/// Nilai akhir 0–100 tanpa pembulatan: jumlah skor dibagi jumlah bobot semua soal paper, termasuk
/// yang tidak dijawab. Paper tanpa soal bernilai 0.
pub fn final_score(questions: &[ScoredQuestion]) -> f64 {
    let (mut total, mut max) = (0.0, 0.0);
    for question in questions {
        max += question.weight;
        total += question.score().points;
    }
    if max > 0.0 {
        (total / max * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    fn part(n: usize) -> QuestionPartId {
        QuestionPartId::from_uuid(Uuid::from_u128(n as u128 + 1))
    }

    fn id(n: usize) -> String {
        part(n).to_string()
    }

    /// Skor satu soal berbobot 4.
    fn points(key: AnswerKey, answer: Value) -> f64 {
        ScoredQuestion {
            weight: 4.0,
            key,
            answer: Some(AnswerValue(answer)),
        }
        .score()
        .points
    }

    fn mark(weight: f64, key: AnswerKey, answer: Option<Value>) -> Option<(Mark, Option<f64>)> {
        ScoredQuestion {
            weight,
            key,
            answer: answer.map(AnswerValue),
        }
        .mark()
    }

    #[test]
    fn hasil_per_soal_dari_jumlah_bagian_yang_tepat() {
        let complex = || AnswerKey::ComplexChoice {
            correct: vec![part(0), part(1)],
        };
        let marked = |answer| mark(4.0, complex(), Some(answer));
        assert_eq!(
            marked(json!([id(1), id(0)])),
            Some((Mark::Correct, Some(4.0)))
        );
        // Semua yang benar dipilih, tetapi satu pilihan salah ikut.
        assert_eq!(
            marked(json!([id(0), id(1), id(2)])),
            Some((Mark::Partial, Some(2.0)))
        );
        assert_eq!(marked(json!([id(2)])), Some((Mark::Wrong, Some(0.0))));

        // 49 × (1 / 49) kurang tipis dari 1, tetapi semua pernyataan tepat.
        let statements = || AnswerKey::Statements((0..49).map(|n| (part(n), true)).collect());
        let all: Map<_, _> = (0..49).map(|n| (id(n), json!(true))).collect();
        let (result, points) = mark(1.0, statements(), Some(all.into())).expect("dijawab");
        assert_eq!(result, Mark::Correct);
        assert!(points.expect("skor") < 1.0);

        assert_eq!(
            mark(2.0, AnswerKey::Essay, Some(json!("Uraian"))),
            Some((Mark::Ungraded, None))
        );
        for blank in [
            None,
            Some(Value::Null),
            Some(json!("")),
            Some(json!([])),
            Some(json!({})),
        ] {
            assert_eq!(mark(1.0, statements(), blank.clone()), None);
            assert_eq!(mark(1.0, AnswerKey::Essay, blank), None);
        }
    }

    #[test]
    fn kunci_dalam_bentuk_jawaban_bernilai_penuh() {
        let keys = [
            AnswerKey::ComplexChoice {
                correct: vec![part(0), part(2)],
            },
            AnswerKey::Statements(vec![(part(0), true), (part(1), false)]),
            AnswerKey::Matching {
                pairs: vec![(part(0), "Jawa".to_owned()), (part(1), "Bali".to_owned())],
                right_order: vec![part(1), part(0)],
            },
        ];
        for key in keys {
            let answer = key.as_answer();
            let (result, _) = mark(3.0, key, answer).expect("dijawab");
            assert_eq!(result, Mark::Correct);
        }
        let single = AnswerKey::SingleChoice {
            correct: vec![part(1)],
        };
        assert_eq!(single.as_answer(), Some(json!([id(1)])));
        assert_eq!(AnswerKey::Essay.as_answer(), None);
    }

    #[test]
    fn pilihan_tunggal_penuh_atau_nol() {
        let key = || AnswerKey::SingleChoice {
            correct: vec![part(1)],
        };
        assert_eq!(points(key(), json!(id(1))), 4.0);
        assert_eq!(points(key(), json!(id(2))), 0.0);
        assert_eq!(points(key(), Value::Null), 0.0);
    }

    #[test]
    fn pg_kompleks_dikurangi_pilihan_salah_paling_rendah_nol() {
        let score = |chosen: &[usize]| {
            let key = AnswerKey::ComplexChoice {
                correct: vec![part(1), part(2)],
            };
            points(
                key,
                json!(chosen.iter().map(|n| id(*n)).collect::<Vec<_>>()),
            )
        };
        assert_eq!(score(&[1, 2]), 4.0);
        assert_eq!(score(&[1]), 2.0);
        assert_eq!(score(&[1, 2, 3]), 2.0);
        assert_eq!(score(&[1, 3]), 0.0);
        assert_eq!(score(&[3, 4]), 0.0);
        assert_eq!(score(&[]), 0.0);
    }

    #[test]
    fn pernyataan_majemuk_sebanding_yang_benar() {
        let key = || AnswerKey::Statements((0..4).map(|n| (part(n), n % 2 == 0)).collect());
        let all = json!({ (id(0)): true, (id(1)): false, (id(2)): true, (id(3)): false });
        assert_eq!(points(key(), all), 4.0);
        // Pernyataan yang tidak dijawab tidak dianggap "salah" yang benar.
        assert_eq!(points(key(), json!({ (id(0)): true, (id(1)): true })), 1.0);
        assert_eq!(points(key(), json!({})), 0.0);
    }

    #[test]
    fn menjodohkan_lewat_urutan_kanan_peserta_dan_teks_kembar() {
        let key = || AnswerKey::Matching {
            pairs: vec![
                (part(0), "Jawa".to_owned()),
                (part(1), "Bali".to_owned()),
                (part(2), " Jawa ".to_owned()),
                (part(3), "Papua".to_owned()),
            ],
            right_order: vec![part(3), part(2), part(1), part(0)],
        };
        let all = json!({ (id(0)): 3, (id(1)): 2, (id(2)): 1, (id(3)): 0 });
        assert_eq!(points(key(), all), 4.0);
        // Pasangan 0 dan 2 bertukar sisi kanan yang teksnya sama.
        assert_eq!(points(key(), json!({ (id(0)): 1, (id(2)): 3 })), 2.0);
        assert_eq!(points(key(), json!({ (id(0)): 0, (id(1)): 9 })), 0.0);
    }

    #[test]
    fn soal_tak_dijawab_dan_uraian_tetap_menjadi_pembagi() {
        let question = |weight, key, answer: Option<Value>| ScoredQuestion {
            weight,
            key,
            answer: answer.map(AnswerValue),
        };
        let single = || AnswerKey::SingleChoice {
            correct: vec![part(1)],
        };
        let questions = [
            question(1.0, single(), Some(json!(id(1)))),
            question(1.0, single(), None),
            question(2.0, AnswerKey::Essay, Some(json!("Uraian"))),
        ];
        assert_eq!(final_score(&questions), 25.0);
        assert_eq!(final_score(&[]), 0.0);
    }

    /// Salinan rumus v1.6 (`usecase/exam_scoring.go`, commit `bddbeec`) dengan bentuk datanya: opsi
    /// dan pernyataan sebagai `(benar, dipilih)`, pasangan sebagai `(teks kanan, teks jawaban)`.
    enum V16<'a> {
        Single(&'a [(bool, bool)]),
        MultiAnswer(&'a [(bool, bool)]),
        ComplexTrueFalse(&'a [(bool, Option<bool>)]),
        Matching(Vec<(&'a str, Option<&'a str>)>),
    }

    fn v16(questions: &[(f64, V16<'_>)]) -> f64 {
        let (mut total, mut max) = (0.0, 0.0);
        for (weight, question) in questions {
            max += weight;
            match question {
                V16::Single(options) => {
                    if options.iter().any(|(correct, chosen)| *correct && *chosen) {
                        total += weight;
                    }
                }
                V16::MultiAnswer(options) => {
                    let (mut correct, mut right, mut wrong) = (0i32, 0i32, 0i32);
                    for (is_correct, chosen) in *options {
                        if *is_correct {
                            correct += 1;
                            right += i32::from(*chosen);
                        } else {
                            wrong += i32::from(*chosen);
                        }
                    }
                    if correct > 0 {
                        let ratio = f64::from(right - wrong) / f64::from(correct);
                        if ratio > 0.0 {
                            total += ratio * weight;
                        }
                    }
                }
                V16::ComplexTrueFalse(options) => {
                    let mut right = 0.0;
                    for (truth, choice) in *options {
                        if *choice == Some(*truth) {
                            right += 1.0;
                        }
                    }
                    let per_option = weight / options.len() as f64;
                    total += right * per_option;
                }
                V16::Matching(pairs) => {
                    let mut right = 0.0;
                    for (text, answer) in pairs {
                        if answer.is_some_and(|answer| answer.trim() == text.trim()) {
                            right += 1.0;
                        }
                    }
                    let per_pair = weight / pairs.len() as f64;
                    total += right * per_pair;
                }
            }
        }
        let score = if max > 0.0 {
            (total / max) * 100.0
        } else {
            0.0
        };
        score.clamp(0.0, 100.0)
    }

    /// Soal acak: jenis 0–3, bobot dalam perseratus seperti `numeric(6,2)`, dan per bagian
    /// `(kunci, dijawab, pilihan, teks kanan)`.
    type Draft = (u8, u32, Vec<(bool, bool, usize, usize)>);

    const TEXTS: [&str; 4] = ["satu", " satu", "dua", "tiga "];

    fn drafts() -> impl Strategy<Value = Vec<Draft>> {
        let part = (any::<bool>(), any::<bool>(), 0..10usize, 0..TEXTS.len());
        prop::collection::vec(
            (0..4u8, 1..=999_999u32, prop::collection::vec(part, 1..10)),
            0..12,
        )
    }

    proptest! {
        #[test]
        fn sama_persis_dengan_v16_dan_selalu_0_sampai_100(drafts in drafts()) {
            let mut questions = Vec::new();
            let options: Vec<Vec<(bool, bool)>> = drafts
                .iter()
                .map(|(_, _, parts)| parts.iter().map(|p| (p.0, p.1)).collect())
                .collect();
            let marks: Vec<Vec<(bool, Option<bool>)>> = drafts
                .iter()
                .map(|(_, _, parts)| {
                    parts.iter().map(|p| (p.0, p.1.then_some(p.2 % 2 == 0))).collect()
                })
                .collect();
            let mut old = Vec::new();
            for (at, (kind, cents, parts)) in drafts.iter().enumerate() {
                let weight = f64::from(*cents) / 100.0;
                let correct = || -> Vec<_> {
                    (0..parts.len()).filter(|n| parts[*n].0).map(part).collect()
                };
                let (key, answer, v16) = match kind {
                    0 => {
                        // Satu pilihan: opsi pertama yang ditandai dipilih.
                        let chosen = parts.iter().position(|p| p.1);
                        let single: Vec<_> = chosen.map(|n| (parts[n].0, true)).into_iter().collect();
                        let hit = single.first() == Some(&(true, true));
                        (
                            AnswerKey::SingleChoice { correct: correct() },
                            chosen.map_or(Value::Null, |n| json!(id(n))),
                            V16::Single(if hit { &[(true, true)] } else { &[] }),
                        )
                    }
                    1 => {
                        let chosen: Vec<_> =
                            (0..parts.len()).filter(|n| parts[*n].1).map(id).collect();
                        (
                            AnswerKey::ComplexChoice { correct: correct() },
                            json!(chosen),
                            V16::MultiAnswer(&options[at]),
                        )
                    }
                    2 => {
                        let answer = marks[at]
                            .iter()
                            .enumerate()
                            .filter_map(|(n, (_, mark))| Some((id(n), json!((*mark)?))))
                            .collect::<serde_json::Map<_, _>>();
                        (
                            AnswerKey::Statements(
                                parts.iter().enumerate().map(|(n, p)| (part(n), p.0)).collect(),
                            ),
                            Value::Object(answer),
                            V16::ComplexTrueFalse(&marks[at]),
                        )
                    }
                    _ => {
                        // Sisi kanan terbalik di layar peserta: indeks i = pasangan terakhir − i.
                        let last = parts.len() - 1;
                        let chosen = |p: &(bool, bool, usize, usize)| {
                            p.1.then_some(p.2 % parts.len())
                        };
                        let answer = parts
                            .iter()
                            .enumerate()
                            .filter_map(|(n, p)| Some((id(n), json!(chosen(p)?))))
                            .collect::<serde_json::Map<_, _>>();
                        (
                            AnswerKey::Matching {
                                pairs: parts
                                    .iter()
                                    .enumerate()
                                    .map(|(n, p)| (part(n), TEXTS[p.3].to_owned()))
                                    .collect(),
                                right_order: (0..parts.len()).rev().map(part).collect(),
                            },
                            Value::Object(answer),
                            V16::Matching(
                                parts
                                    .iter()
                                    .map(|p| {
                                        (TEXTS[p.3], chosen(p).map(|i| TEXTS[parts[last - i].3]))
                                    })
                                    .collect(),
                            ),
                        )
                    }
                };
                questions.push(ScoredQuestion { weight, key, answer: Some(AnswerValue(answer)) });
                old.push((weight, v16));
            }
            let score = final_score(&questions);
            prop_assert!((0.0..=100.0).contains(&score));
            prop_assert_eq!(score, v16(&old));
        }
    }
}
