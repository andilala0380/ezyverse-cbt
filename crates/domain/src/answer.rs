//! Jawaban siswa: bentuk isi per tipe soal dan batas-batasnya (PRD STU-05; BE §13.3; Q-145 opsi a).

use std::collections::BTreeSet;
use std::fmt;

use serde_json::Value;

use crate::question_bank::{MAX_QUESTION_TEXT_CHARS, QuestionPartId, QuestionType};

/// Panjang uraian, sama dengan batas teks soal.
pub const MAX_ESSAY_CHARS: usize = MAX_QUESTION_TEXT_CHARS;

/// Jawaban per kiriman sync (BE §13.3).
pub const MAX_SYNC_ANSWERS: usize = 200;

/// Batas body simpan jawaban dan sync, dalam byte.
pub const ANSWER_BODY_LIMIT: usize = 2 * 1024 * 1024;

/// Toleransi simpan bila tenant belum punya pengaturan (PRD 4.6).
pub const DEFAULT_ANSWER_GRACE_MINUTES: i64 = 5;

/// Isi jawaban sebagai JSON; `null` = dikosongkan. `Debug` tidak memuat isinya, agar tidak masuk
/// log.
#[derive(Clone, PartialEq, Eq)]
pub struct AnswerValue(pub Value);

impl AnswerValue {
    /// Dikosongkan: `null`, teks, daftar, atau objek kosong. Sama dengan hitungan soal terjawab di
    /// daftar peserta (ADR-0025).
    pub fn is_blank(&self) -> bool {
        match &self.0 {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            Value::Array(items) => items.is_empty(),
            Value::Object(entries) => entries.is_empty(),
            Value::Bool(_) | Value::Number(_) => false,
        }
    }
}

impl fmt::Debug for AnswerValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AnswerValue(..)")
    }
}

/// Bagian soal di paper peserta yang dapat dirujuk jawabannya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerParts {
    pub kind: QuestionType,
    pub options: Vec<QuestionPartId>,
    pub statements: Vec<QuestionPartId>,
    /// ID pasangan menjodohkan; sisi kanan dirujuk indeksnya di urutan peserta.
    pub pairs: Vec<QuestionPartId>,
}

impl AnswerParts {
    /// Bentuk `value` sesuai tipe soal dan hanya merujuk bagian soal ini:
    ///
    /// - PG dan Benar/Salah: ID opsi; PG Kompleks: larik ID opsi tanpa duplikat;
    /// - Benar/Salah Majemuk: objek ID pernyataan → boolean;
    /// - Menjodohkan: objek ID kiri → indeks kanan;
    /// - Uraian: teks paling panjang [`MAX_ESSAY_CHARS`], tanpa NUL yang ditolak `jsonb`.
    pub fn accepts(&self, value: &AnswerValue) -> bool {
        match (self.kind, &value.0) {
            (_, Value::Null) => true,
            (QuestionType::MultipleChoice | QuestionType::TrueFalse, Value::String(id)) => {
                contains(&self.options, id)
            }
            (QuestionType::ComplexMultipleChoice, Value::Array(items)) => {
                let mut seen = BTreeSet::new();
                items.iter().all(|item| {
                    item.as_str()
                        .is_some_and(|id| contains(&self.options, id) && seen.insert(id))
                })
            }
            (QuestionType::MultipleTrueFalse, Value::Object(marks)) => marks
                .iter()
                .all(|(id, mark)| mark.is_boolean() && contains(&self.statements, id)),
            (QuestionType::Matching, Value::Object(matches)) => {
                matches.iter().all(|(id, right)| {
                    contains(&self.pairs, id)
                        && right
                            .as_u64()
                            .and_then(|index| usize::try_from(index).ok())
                            .is_some_and(|index| index < self.pairs.len())
                })
            }
            (QuestionType::Essay, Value::String(text)) => {
                !text.contains('\0') && text.chars().count() <= MAX_ESSAY_CHARS
            }
            _ => false,
        }
    }
}

/// `text` persis salah satu ID, dalam bentuk yang dikirim paper.
pub(crate) fn contains(ids: &[QuestionPartId], text: &str) -> bool {
    ids.iter().any(|id| id.to_string() == text)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    fn part(n: u128) -> QuestionPartId {
        QuestionPartId::from_uuid(Uuid::from_u128(n))
    }

    fn id(n: u128) -> String {
        part(n).to_string()
    }

    fn accepts(kind: QuestionType, value: Value) -> bool {
        AnswerParts {
            kind,
            options: vec![part(0xa1), part(0xa2), part(0xa3)],
            statements: vec![part(0xb1), part(0xb2)],
            pairs: vec![part(0xc1), part(0xc2)],
        }
        .accepts(&AnswerValue(value))
    }

    #[test]
    fn semua_tipe_boleh_dikosongkan() {
        for kind in [
            QuestionType::MultipleChoice,
            QuestionType::ComplexMultipleChoice,
            QuestionType::TrueFalse,
            QuestionType::MultipleTrueFalse,
            QuestionType::Matching,
            QuestionType::Essay,
        ] {
            assert!(accepts(kind, Value::Null), "{kind:?}");
            assert!(!accepts(kind, json!(7)), "{kind:?}");
            assert!(!accepts(kind, json!(true)), "{kind:?}");
        }
    }

    #[test]
    fn pilihan_tunggal_hanya_id_opsi_soal_itu() {
        for kind in [QuestionType::MultipleChoice, QuestionType::TrueFalse] {
            assert!(accepts(kind, json!(id(0xa2))));
            assert!(!accepts(kind, json!(id(0xb1))), "bukan opsi");
            assert!(!accepts(kind, json!("A")));
            assert!(!accepts(kind, json!([id(0xa2)])));
            assert!(
                !accepts(kind, json!(id(0xa2).to_uppercase())),
                "bentuk ID harus sama dengan paper"
            );
        }
    }

    #[test]
    fn pg_kompleks_larik_tanpa_duplikat() {
        let kind = QuestionType::ComplexMultipleChoice;
        assert!(accepts(kind, json!([])));
        assert!(accepts(kind, json!([id(0xa3), id(0xa1)])));
        assert!(!accepts(kind, json!([id(0xa1), id(0xa1)])));
        assert!(!accepts(kind, json!([id(0xa1), id(0xff)])));
        assert!(!accepts(kind, json!([1])));
        assert!(!accepts(kind, json!(id(0xa1))));
    }

    #[test]
    fn benar_salah_majemuk_boleh_sebagian() {
        let kind = QuestionType::MultipleTrueFalse;
        assert!(accepts(kind, json!({})));
        assert!(accepts(kind, json!({ id(0xb1): false })));
        assert!(accepts(kind, json!({ id(0xb1): true, id(0xb2): false })));
        assert!(!accepts(kind, json!({ id(0xb1): "true" })));
        assert!(!accepts(kind, json!({ id(0xa1): true })));
    }

    #[test]
    fn menjodohkan_merujuk_indeks_kanan_yang_ada() {
        let kind = QuestionType::Matching;
        assert!(accepts(kind, json!({ id(0xc1): 1 })));
        assert!(accepts(kind, json!({ id(0xc1): 0, id(0xc2): 0 })));
        assert!(!accepts(kind, json!({ id(0xc1): 2 })), "di luar larik");
        assert!(!accepts(kind, json!({ id(0xc1): -1 })));
        assert!(!accepts(kind, json!({ id(0xc1): id(0xc2) })));
        assert!(!accepts(kind, json!({ id(0xb1): 0 })));
    }

    #[test]
    fn uraian_dibatasi_karakter_dan_tanpa_nul() {
        let kind = QuestionType::Essay;
        assert!(accepts(kind, json!("")));
        assert!(accepts(kind, json!("é".repeat(MAX_ESSAY_CHARS))));
        assert!(!accepts(kind, json!("a".repeat(MAX_ESSAY_CHARS + 1))));
        assert!(!accepts(kind, json!("a\0b")));
    }

    #[test]
    fn debug_tidak_memuat_isi() {
        let value = AnswerValue(json!("rahasia siswa"));
        assert_eq!(format!("{value:?}"), "AnswerValue(..)");
    }
}
