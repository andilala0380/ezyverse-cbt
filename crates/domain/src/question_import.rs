//! Import soal massal (PRD QB-08, QB-09, 6.4; Q-136 opsi a).
//!
//! Soal dikirim sebagai JSON (FE §18), divalidasi ulang di server, lalu dicek duplikatnya terhadap
//! soal paket yang belum dihapus dan soal sebelumnya di berkas yang sama:
//!
//! - **Sama persis** (`exact`): tipe sama, konten sama, dan multiset opsi, pernyataan, atau
//!   pasangan beserta kuncinya sama. Teks dibandingkan dengan [`duplicate_key`].
//! - **Mirip** (`similar`): konten sama setelah tanda baca, markup Markdown, dan rujukan `media:`
//!   dibuang, tetapi bukan *Sama persis*. Tanpa ambang kemiripan; konten yang kosong setelah
//!   dibuang (misalnya hanya gambar) tidak dibandingkan sebagai *Mirip*.
//!
//! Nomor soal di berkas = posisi di `questions`, mulai 1.

use std::collections::HashMap;

use uuid::Uuid;

use crate::question_bank::{
    MEDIA_REF_PREFIX, QuestionBankError, QuestionId, QuestionType, UUID_CHARS, duplicate_key,
};
use crate::tenant::TenantId;

/// Jumlah soal terbanyak per import (Q-136).
pub const MAX_IMPORT_QUESTIONS: usize = 500;
/// Ukuran body JSON terbesar (Q-136: 10 MiB).
pub const MAX_IMPORT_BODY_BYTES: usize = 10 * 1024 * 1024;
/// `Content-Type` objek import soal.
pub const JSON_CONTENT_TYPE: &str = "application/json";

/// Kunci objek import soal: `tenants/{tenant_id}/imports/{id}.json` (BE §14).
pub fn storage_key(tenant: TenantId, id: Uuid) -> String {
    format!("tenants/{tenant}/imports/{id}.json")
}

text_enum!(QuestionBankError;
    /// Format berkas asal di browser; hanya dicatat (Q-136).
    ImportFormat, "format", {
        Docx => "docx",
        Xlsx => "xlsx",
    }
);

text_enum!(QuestionBankError;
    /// Perlakuan duplikat (QB-09): kosong = tolak dengan `duplicates`, `skip` = lewati duplikat,
    /// `all` = simpan semua.
    DuplicateMode, "duplicate_mode", {
        Reject => "",
        Skip => "skip",
        All => "all",
    }
);

/// Pembanding *Sama persis*: tipe, konten, dan turunan terurut beserta kuncinya.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ExactKey {
    kind: QuestionType,
    content: String,
    options: Vec<(String, bool)>,
    statements: Vec<(String, bool)>,
    pairs: Vec<(String, String)>,
}

/// Sidik satu soal untuk deteksi duplikat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateKeys {
    exact: ExactKey,
    /// Kosong = tidak dibandingkan sebagai *Mirip*.
    similar: String,
}

impl DuplicateKeys {
    pub fn new<'a>(
        kind: QuestionType,
        content: &str,
        options: impl Iterator<Item = (&'a str, bool)>,
        statements: impl Iterator<Item = (&'a str, bool)>,
        pairs: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        let mut options: Vec<(String, bool)> = options
            .map(|(text, correct)| (duplicate_key(text), correct))
            .collect();
        options.sort();
        let mut statements: Vec<(String, bool)> = statements
            .map(|(text, truth)| (duplicate_key(text), truth))
            .collect();
        statements.sort();
        let mut pairs: Vec<(String, String)> = pairs
            .map(|(left, right)| (duplicate_key(left), duplicate_key(right)))
            .collect();
        pairs.sort();
        Self {
            exact: ExactKey {
                kind,
                content: duplicate_key(content),
                options,
                statements,
                pairs,
            },
            similar: similar_key(content),
        }
    }
}

/// Konten tanpa rujukan `media:{uuid}`, tanda baca, dan markup: hanya huruf, angka, dan spasi,
/// lalu dinormalkan dengan [`duplicate_key`].
fn similar_key(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(MEDIA_REF_PREFIX) {
        let (before, from) = rest.split_at(at);
        plain.push_str(before);
        let tail = &from[MEDIA_REF_PREFIX.len()..];
        match tail
            .get(..UUID_CHARS)
            .filter(|id| Uuid::try_parse(id).is_ok())
        {
            Some(_) => {
                plain.push(' ');
                rest = &tail[UUID_CHARS..];
            }
            None => {
                plain.push_str(MEDIA_REF_PREFIX);
                rest = tail;
            }
        }
    }
    plain.push_str(rest);
    let letters: String = plain
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    duplicate_key(&letters)
}

/// Soal paket yang sudah ada, untuk dibandingkan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingQuestion {
    pub id: QuestionId,
    /// Nomor soal di paket.
    pub number: u32,
    pub keys: DuplicateKeys,
}

/// Jenis kecocokan duplikat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateMatch {
    Exact,
    Similar,
}

impl DuplicateMatch {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Similar => "similar",
        }
    }
}

/// Pasangan duplikat soal berkas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateOf {
    /// Soal paket yang sudah ada.
    Existing { id: QuestionId, number: u32 },
    /// Soal sebelumnya di berkas yang sama.
    File { number: u32 },
}

/// Satu soal berkas yang duplikat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duplicate {
    /// Nomor soal di berkas.
    pub number: u32,
    pub matched: DuplicateMatch,
    pub of: DuplicateOf,
}

/// Duplikat soal berkas `incoming` (urut berkas), urut nomor. Tiap soal dilaporkan sekali dengan
/// pasangan terkuat: *Sama persis* sebelum *Mirip*, soal paket sebelum soal berkas.
pub fn find_duplicates(
    existing: &[ExistingQuestion],
    incoming: &[DuplicateKeys],
) -> Vec<Duplicate> {
    let mut exact: HashMap<&ExactKey, DuplicateOf> = HashMap::new();
    let mut similar: HashMap<&str, DuplicateOf> = HashMap::new();
    for question in existing {
        let of = DuplicateOf::Existing {
            id: question.id,
            number: question.number,
        };
        exact.entry(&question.keys.exact).or_insert(of);
        if !question.keys.similar.is_empty() {
            similar.entry(&question.keys.similar).or_insert(of);
        }
    }
    let mut found = Vec::new();
    for (at, keys) in incoming.iter().enumerate() {
        let number = u32::try_from(at + 1).unwrap_or(u32::MAX);
        let hit = match exact.get(&keys.exact) {
            Some(of) => Some((DuplicateMatch::Exact, *of)),
            None if keys.similar.is_empty() => None,
            None => similar
                .get(keys.similar.as_str())
                .map(|of| (DuplicateMatch::Similar, *of)),
        };
        if let Some((matched, of)) = hit {
            found.push(Duplicate {
                number,
                matched,
                of,
            });
        }
        let of = DuplicateOf::File { number };
        exact.entry(&keys.exact).or_insert(of);
        if !keys.similar.is_empty() {
            similar.entry(&keys.similar).or_insert(of);
        }
    }
    found
}

/// Rencana penyimpanan import menurut `mode`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportPlan {
    /// Simpan soal berindeks `save` (urut berkas, mulai 0); `skipped` = duplikat yang dilewati.
    Save {
        save: Vec<usize>,
        skipped: Vec<Duplicate>,
    },
    /// Mode kosong dan ada duplikat: tidak ada yang disimpan.
    Rejected(Vec<Duplicate>),
}

/// Rencana import `incoming` ke paket berisi `existing` (QB-09).
pub fn plan_import(
    existing: &[ExistingQuestion],
    incoming: &[DuplicateKeys],
    mode: DuplicateMode,
) -> ImportPlan {
    let duplicates = find_duplicates(existing, incoming);
    match mode {
        DuplicateMode::Reject if !duplicates.is_empty() => ImportPlan::Rejected(duplicates),
        DuplicateMode::Skip => {
            let skipped: std::collections::HashSet<u32> =
                duplicates.iter().map(|d| d.number).collect();
            ImportPlan::Save {
                save: (0..incoming.len())
                    .filter(|at| !skipped.contains(&u32::try_from(at + 1).unwrap_or(u32::MAX)))
                    .collect(),
                skipped: duplicates,
            }
        }
        DuplicateMode::Reject | DuplicateMode::All => ImportPlan::Save {
            save: (0..incoming.len()).collect(),
            skipped: Vec::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(content: &str, options: &[(&str, bool)]) -> DuplicateKeys {
        DuplicateKeys::new(
            QuestionType::MultipleChoice,
            content,
            options.iter().copied(),
            std::iter::empty(),
            std::iter::empty(),
        )
    }

    fn existing(id: u128, number: u32, keys: DuplicateKeys) -> ExistingQuestion {
        ExistingQuestion {
            id: QuestionId::from_uuid(Uuid::from_u128(id)),
            number,
            keys,
        }
    }

    #[test]
    fn sama_persis_mengabaikan_spasi_huruf_dan_urutan_opsi() {
        let a = choice(
            "Ibu kota  Indonesia?",
            &[("Jakarta", true), ("Bandung", false)],
        );
        let b = choice(
            " ibu KOTA indonesia? ",
            &[("bandung", false), ("JAKARTA", true)],
        );
        let found = find_duplicates(&[existing(1, 7, a)], &[b]);
        assert_eq!(
            found,
            [Duplicate {
                number: 1,
                matched: DuplicateMatch::Exact,
                of: DuplicateOf::Existing {
                    id: QuestionId::from_uuid(Uuid::from_u128(1)),
                    number: 7,
                },
            }]
        );
    }

    #[test]
    fn mirip_bila_konten_sama_tanpa_tanda_baca_markup_dan_media() {
        let id = "0193a000-0000-7000-8000-000000000001";
        let a = choice(
            "**Ibu kota** Indonesia?",
            &[("Jakarta", true), ("Bandung", false)],
        );
        let b = choice(
            &format!("Ibu kota Indonesia ![](media:{id})"),
            &[("Jakarta", false), ("Bandung", true)],
        );
        // Kunci berbeda → bukan *Sama persis*.
        let found = find_duplicates(&[existing(1, 1, a)], &[b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].matched, DuplicateMatch::Similar);

        // Tipe lain dengan konten sama juga *Mirip*.
        let essay = DuplicateKeys::new(
            QuestionType::Essay,
            "Ibu kota Indonesia",
            std::iter::empty(),
            std::iter::empty(),
            std::iter::empty(),
        );
        let found = find_duplicates(
            &[existing(1, 1, choice("Ibu kota Indonesia", &[("a", true)]))],
            &[essay],
        );
        assert_eq!(found[0].matched, DuplicateMatch::Similar);

        // Konten berbeda bukan duplikat.
        let other = choice(
            "Ibu kota Malaysia?",
            &[("Jakarta", true), ("Bandung", false)],
        );
        assert!(
            find_duplicates(
                &[existing(1, 1, choice("Ibu kota Indonesia?", &[]))],
                &[other]
            )
            .is_empty()
        );
    }

    #[test]
    fn konten_hanya_media_tidak_dianggap_mirip() {
        let a = choice(
            "![](media:0193a000-0000-7000-8000-000000000001)",
            &[("A", true), ("B", false)],
        );
        let b = choice(
            "![](media:0193a000-0000-7000-8000-000000000002)",
            &[("A", true), ("B", false)],
        );
        assert!(find_duplicates(&[existing(1, 1, a.clone())], &[b]).is_empty());
        // Tetap *Sama persis* dengan dirinya.
        assert_eq!(
            find_duplicates(&[existing(1, 1, a.clone())], &[a])[0].matched,
            DuplicateMatch::Exact
        );
    }

    #[test]
    fn duplikat_sesama_berkas_dan_prioritas_pasangan() {
        let a = choice("Soal A", &[("x", true), ("y", false)]);
        let a_similar = choice("Soal A!", &[("x", false), ("y", true)]);
        let b = choice("Soal B", &[("x", true), ("y", false)]);
        let found = find_duplicates(
            &[existing(9, 3, a_similar.clone())],
            &[b.clone(), a.clone(), b, a],
        );
        assert_eq!(
            found,
            [
                // Soal 2 mirip soal paket nomor 3.
                Duplicate {
                    number: 2,
                    matched: DuplicateMatch::Similar,
                    of: DuplicateOf::Existing {
                        id: QuestionId::from_uuid(Uuid::from_u128(9)),
                        number: 3,
                    },
                },
                Duplicate {
                    number: 3,
                    matched: DuplicateMatch::Exact,
                    of: DuplicateOf::File { number: 1 },
                },
                // Sama persis dengan soal berkas 2 lebih kuat daripada mirip soal paket.
                Duplicate {
                    number: 4,
                    matched: DuplicateMatch::Exact,
                    of: DuplicateOf::File { number: 2 },
                },
            ]
        );
    }

    #[test]
    fn rencana_menurut_mode() {
        let a = choice("Soal A", &[("x", true), ("y", false)]);
        let b = choice("Soal B", &[("x", true), ("y", false)]);
        let present = [existing(1, 1, a.clone())];
        let incoming = [a, b];
        match plan_import(&present, &incoming, DuplicateMode::Reject) {
            ImportPlan::Rejected(found) => assert_eq!(found.len(), 1),
            other => panic!("bukan tolak: {other:?}"),
        }
        assert_eq!(
            plan_import(&present, &incoming, DuplicateMode::Skip),
            ImportPlan::Save {
                save: vec![1],
                skipped: find_duplicates(&present, &incoming),
            }
        );
        assert_eq!(
            plan_import(&present, &incoming, DuplicateMode::All),
            ImportPlan::Save {
                save: vec![0, 1],
                skipped: Vec::new(),
            }
        );
        assert_eq!(
            plan_import(&[], &incoming, DuplicateMode::Reject),
            ImportPlan::Save {
                save: vec![0, 1],
                skipped: Vec::new(),
            }
        );
        assert_eq!(DuplicateMode::parse(""), Ok(DuplicateMode::Reject));
        assert_eq!(ImportFormat::parse("docx"), Ok(ImportFormat::Docx));
        assert!(ImportFormat::parse("pdf").is_err());
    }
}
