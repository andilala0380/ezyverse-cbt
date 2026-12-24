//! Bank soal (PRD 6.4). F1-05.1: paket soal (QB-01, QB-02, QB-15; Q-125 opsi a), dengan kode
//! `MAPEL-TINGKAT-JENIS-NNN` (misalnya `BING-X-PSAT-001`) dan berbagi lihat atau salin. F1-05.2:
//! soal enam tipe (QB-03, QB-07; Q-126 opsi a) dengan validasi kunci dan opsi kembar sebagai fungsi
//! murni (BE §6.1). F1-05.3: wacana multimedia milik satu paket (QB-05; Q-127 opsi a) yang
//! merujuk media lewat `media:{media_id}`.

use std::collections::{BTreeSet, HashSet};

use uuid::Uuid;

use crate::media::MediaAssetId;

id_type!(
    /// ID paket soal.
    QuestionPackageId
);

id_type!(
    /// ID soal.
    QuestionId
);

id_type!(
    /// ID wacana.
    PassageId
);

id_type!(
    /// ID opsi, pernyataan, atau pasangan soal; tetap saat soal disunting (Q-126) karena jawaban
    /// siswa merujuknya.
    QuestionPartId
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestionBankError {
    #[error("nama paket wajib dan paling banyak 200 karakter")]
    InvalidPackageName,
    #[error("tingkat harus 1–12")]
    InvalidGrade,
    #[error("bobot harus lebih dari 0, paling besar 9999,99, dengan paling banyak dua desimal")]
    InvalidWeight,
    #[error("nilai tidak dikenal untuk {field}: {value}")]
    UnknownValue { field: &'static str, value: String },
}

/// Panjang nama paket terbesar setelah dipangkas (Q-125).
pub const MAX_PACKAGE_NAME_CHARS: usize = 200;

/// Nama paket: wajib, dipangkas, 1–200 karakter, tidak harus unik (Q-125).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageName(String);

impl PackageName {
    pub fn parse(input: &str) -> Result<Self, QuestionBankError> {
        let name = input.trim();
        if name.is_empty() || name.chars().count() > MAX_PACKAGE_NAME_CHARS {
            return Err(QuestionBankError::InvalidPackageName);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Tingkat paket 1–12; kecocokannya dengan jenjang tenant diperiksa use case (Q-125).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackageGrade(u8);

const ROMAN: [&str; 12] = [
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
];

impl PackageGrade {
    pub fn new(level: u8) -> Result<Self, QuestionBankError> {
        if (1..=12).contains(&level) {
            Ok(Self(level))
        } else {
            Err(QuestionBankError::InvalidGrade)
        }
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    /// Bagian TINGKAT kode paket dalam angka Romawi, misalnya `X` untuk kelas 10.
    pub fn roman(self) -> &'static str {
        ROMAN
            .get(usize::from(self.0).saturating_sub(1))
            .copied()
            .unwrap_or("I")
    }
}

/// Awalan kode paket `MAPEL-TINGKAT-JENIS`, kunci penghitung NNN per tenant (Q-125). Kode mapel
/// dan jenis ujian tiba dari database, sudah berbentuk `A–Z0–9` (Q-112), sehingga tanda hubung
/// selalu menjadi pemisah.
pub fn package_code_prefix(
    subject_code: &str,
    grade: PackageGrade,
    exam_type_code: &str,
) -> String {
    format!("{subject_code}-{}-{exam_type_code}", grade.roman())
}

/// Kode paket lengkap: NNN minimal tiga digit, lebih dari 999 menjadi empat digit atau lebih.
pub fn package_code(prefix: &str, number: u32) -> String {
    format!("{prefix}-{number:03}")
}

text_enum!(QuestionBankError;
    /// Mode berbagi paket (QB-15, Q-125): `copy` mencakup `view`. Keduanya tidak memberi hak
    /// mengubah paket.
    ShareMode, "mode", {
        View => "view",
        Copy => "copy",
    }
);

impl ShareMode {
    /// Penerima boleh menyalin paket menjadi miliknya.
    pub const fn allows_copy(self) -> bool {
        matches!(self, Self::Copy)
    }
}

text_enum!(QuestionBankError;
    /// Tipe soal (QB-03, Q-126); tidak berubah setelah soal dibuat.
    QuestionType, "type", {
        MultipleChoice => "multiple_choice",
        ComplexMultipleChoice => "complex_multiple_choice",
        TrueFalse => "true_false",
        MultipleTrueFalse => "multiple_true_false",
        Matching => "matching",
        Essay => "essay",
    }
);

impl QuestionType {
    /// Keenam tipe, urut tampil filter Jenis Soal (QB-03, QB-11).
    pub const ALL: [Self; 6] = [
        Self::MultipleChoice,
        Self::ComplexMultipleChoice,
        Self::TrueFalse,
        Self::MultipleTrueFalse,
        Self::Matching,
        Self::Essay,
    ];

    /// Tipe yang kuncinya ditandai di opsi, sehingga soal tanpa opsi benar ditolak
    /// `missing_answer_key` (QB-07).
    pub const fn keyed_by_options(self) -> bool {
        matches!(
            self,
            Self::MultipleChoice | Self::ComplexMultipleChoice | Self::TrueFalse
        )
    }
}

/// Panjang konten dan pembahasan soal terbesar setelah dipangkas (Q-126).
pub const MAX_QUESTION_TEXT_CHARS: usize = 50_000;
/// Panjang isi opsi, pernyataan, dan tiap sisi pasangan terbesar setelah dipangkas (Q-126).
pub const MAX_PART_TEXT_CHARS: usize = 5_000;
/// Jumlah opsi PG dan PG Kompleks (Q-126).
pub const OPTION_COUNT: std::ops::RangeInclusive<usize> = 2..=10;
/// Jumlah pernyataan Benar/Salah Majemuk (Q-126).
pub const STATEMENT_COUNT: std::ops::RangeInclusive<usize> = 1..=20;
/// Jumlah pasangan Menjodohkan (Q-126).
pub const PAIR_COUNT: std::ops::RangeInclusive<usize> = 2..=20;
/// Bobot terbesar dalam perseratus: `numeric(6,2)` sampai 9999,99.
const MAX_WEIGHT_HUNDREDTHS: u32 = 999_999;

/// Bobot skor soal `numeric(6,2)` > 0, bawaan 1 (Q-126), disimpan dalam perseratus agar tanpa
/// galat pembulatan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuestionWeight(u32);

impl QuestionWeight {
    pub const DEFAULT: Self = Self(100);

    pub fn from_hundredths(hundredths: u32) -> Result<Self, QuestionBankError> {
        if (1..=MAX_WEIGHT_HUNDREDTHS).contains(&hundredths) {
            Ok(Self(hundredths))
        } else {
            Err(QuestionBankError::InvalidWeight)
        }
    }

    /// Bobot dari angka desimal dengan paling banyak dua angka di belakang koma.
    pub fn from_decimal(value: f64) -> Result<Self, QuestionBankError> {
        let scaled = value * 100.0;
        let rounded = scaled.round();
        if !scaled.is_finite() || (scaled - rounded).abs() > 1e-6 || rounded < 1.0 {
            return Err(QuestionBankError::InvalidWeight);
        }
        if rounded > f64::from(MAX_WEIGHT_HUNDREDTHS) {
            return Err(QuestionBankError::InvalidWeight);
        }
        // Rentang sudah diperiksa, sehingga konversi tidak memotong.
        Self::from_hundredths(rounded as u32)
    }

    pub const fn hundredths(self) -> u32 {
        self.0
    }

    pub fn as_decimal(self) -> f64 {
        f64::from(self.0) / 100.0
    }
}

/// Opsi PG, PG Kompleks, atau Benar/Salah sebelum divalidasi. `id` = opsi lama yang dipertahankan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionDraft {
    pub id: Option<QuestionPartId>,
    pub content: String,
    pub is_correct: bool,
}

/// Pernyataan Benar/Salah Majemuk sebelum divalidasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementDraft {
    pub id: Option<QuestionPartId>,
    pub content: String,
    pub is_true: bool,
}

/// Pasangan Menjodohkan sebelum divalidasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairDraft {
    pub id: Option<QuestionPartId>,
    pub left_content: String,
    pub right_content: String,
}

/// Isi soal sebelum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestionDraft {
    pub content: String,
    pub explanation: Option<String>,
    pub options: Vec<OptionDraft>,
    pub statements: Vec<StatementDraft>,
    pub pairs: Vec<PairDraft>,
}

/// Isi soal yang lolos validasi: semua teks sudah dipangkas, pembahasan kosong menjadi `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidQuestion {
    pub content: String,
    pub explanation: Option<String>,
    pub options: Vec<OptionDraft>,
    pub statements: Vec<StatementDraft>,
    pub pairs: Vec<PairDraft>,
}

impl ValidQuestion {
    /// Semua media yang dirujuk konten, pembahasan, opsi, pernyataan, dan pasangan.
    pub fn media_refs(&self) -> BTreeSet<MediaAssetId> {
        let texts = std::iter::once(self.content.as_str())
            .chain(self.explanation.as_deref())
            .chain(self.options.iter().map(|o| o.content.as_str()))
            .chain(self.statements.iter().map(|s| s.content.as_str()))
            .chain(
                self.pairs
                    .iter()
                    .flat_map(|p| [p.left_content.as_str(), p.right_content.as_str()]),
            );
        texts.flat_map(media_refs).collect()
    }

    /// ID opsi, pernyataan, dan pasangan lama yang dikirim, urut kemunculan.
    pub fn part_ids(&self) -> impl Iterator<Item = QuestionPartId> + '_ {
        self.options
            .iter()
            .map(|o| o.id)
            .chain(self.statements.iter().map(|s| s.id))
            .chain(self.pairs.iter().map(|p| p.id))
            .flatten()
    }
}

/// Alasan soal ditolak. Galat field dijawab `validation_failed` lebih dulu, lalu
/// `missing_answer_key`, lalu `duplicate_options` (Q-126).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestionIssues {
    /// `(field, kode)` berurutan, misalnya `("options[1].content", "required")`.
    pub fields: Vec<(String, &'static str)>,
    /// Soal PG, PG Kompleks, atau Benar/Salah tanpa satu pun opsi benar.
    pub missing_key: bool,
    /// Dua opsi, dua pernyataan, atau dua sisi kiri atau kanan pasangan berisi sama.
    pub duplicates: bool,
}

impl QuestionIssues {
    fn push(&mut self, field: String, code: &'static str) {
        self.fields.push((field, code));
    }

    fn is_empty(&self) -> bool {
        self.fields.is_empty() && !self.missing_key && !self.duplicates
    }
}

/// Teks wajib yang dipangkas dan dibatasi `max` karakter.
fn required_text(issues: &mut QuestionIssues, field: String, text: &str, max: usize) -> String {
    let text = text.trim();
    if text.is_empty() {
        issues.push(field, "required");
    } else if text.chars().count() > max {
        issues.push(field, "invalid");
    }
    text.to_owned()
}

/// Bentuk pembanding kembar: dipangkas, spasi diringkas, tanpa membedakan huruf besar-kecil.
pub fn duplicate_key(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Ada dua teks yang sama menurut [`duplicate_key`]; teks kosong diabaikan.
fn has_duplicates<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = HashSet::new();
    texts
        .map(duplicate_key)
        .filter(|key| !key.is_empty())
        .any(|key| !seen.insert(key))
}

/// Validasi isi soal `kind` (QB-03, QB-07; Q-126): panjang teks, jumlah dan jenis turunan per
/// tipe, jumlah opsi benar, kunci, dan isi kembar.
pub fn validate_question(
    kind: QuestionType,
    draft: QuestionDraft,
) -> Result<ValidQuestion, QuestionIssues> {
    let mut issues = QuestionIssues::default();
    let content = required_text(
        &mut issues,
        "content".to_owned(),
        &draft.content,
        MAX_QUESTION_TEXT_CHARS,
    );
    let explanation = draft
        .explanation
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    if explanation
        .as_deref()
        .is_some_and(|text| text.chars().count() > MAX_QUESTION_TEXT_CHARS)
    {
        issues.push("explanation".to_owned(), "invalid");
    }

    let options: Vec<OptionDraft> = draft
        .options
        .into_iter()
        .enumerate()
        .map(|(at, option)| OptionDraft {
            content: required_text(
                &mut issues,
                format!("options[{at}].content"),
                &option.content,
                MAX_PART_TEXT_CHARS,
            ),
            ..option
        })
        .collect();
    let statements: Vec<StatementDraft> = draft
        .statements
        .into_iter()
        .enumerate()
        .map(|(at, statement)| StatementDraft {
            content: required_text(
                &mut issues,
                format!("statements[{at}].content"),
                &statement.content,
                MAX_PART_TEXT_CHARS,
            ),
            ..statement
        })
        .collect();
    let pairs: Vec<PairDraft> = draft
        .pairs
        .into_iter()
        .enumerate()
        .map(|(at, pair)| PairDraft {
            left_content: required_text(
                &mut issues,
                format!("pairs[{at}].left_content"),
                &pair.left_content,
                MAX_PART_TEXT_CHARS,
            ),
            right_content: required_text(
                &mut issues,
                format!("pairs[{at}].right_content"),
                &pair.right_content,
                MAX_PART_TEXT_CHARS,
            ),
            ..pair
        })
        .collect();

    // Jenis turunan per tipe: yang tidak dipakai tipe ini harus kosong.
    let (uses_options, uses_statements, uses_pairs) = match kind {
        QuestionType::MultipleChoice
        | QuestionType::ComplexMultipleChoice
        | QuestionType::TrueFalse => (true, false, false),
        QuestionType::MultipleTrueFalse => (false, true, false),
        QuestionType::Matching => (false, false, true),
        QuestionType::Essay => (false, false, false),
    };
    for (used, empty, field) in [
        (uses_options, options.is_empty(), "options"),
        (uses_statements, statements.is_empty(), "statements"),
        (uses_pairs, pairs.is_empty(), "pairs"),
    ] {
        if !used && !empty {
            issues.push(field.to_owned(), "invalid");
        }
    }

    let correct = options.iter().filter(|option| option.is_correct).count();
    match kind {
        QuestionType::MultipleChoice | QuestionType::ComplexMultipleChoice => {
            if !OPTION_COUNT.contains(&options.len()) {
                issues.push("options".to_owned(), "invalid");
            }
        }
        QuestionType::TrueFalse => {
            if options.len() != 2 {
                issues.push("options".to_owned(), "invalid");
            }
        }
        QuestionType::MultipleTrueFalse => {
            if !STATEMENT_COUNT.contains(&statements.len()) {
                issues.push("statements".to_owned(), "invalid");
            }
        }
        QuestionType::Matching => {
            if !PAIR_COUNT.contains(&pairs.len()) {
                issues.push("pairs".to_owned(), "invalid");
            }
        }
        QuestionType::Essay => {}
    }
    if kind.keyed_by_options() {
        let single = !matches!(kind, QuestionType::ComplexMultipleChoice);
        if correct == 0 {
            issues.missing_key = true;
        } else if single && correct > 1 {
            issues.push("options".to_owned(), "invalid");
        }
    }

    issues.duplicates = has_duplicates(options.iter().map(|o| o.content.as_str()))
        || has_duplicates(statements.iter().map(|s| s.content.as_str()))
        || has_duplicates(pairs.iter().map(|p| p.left_content.as_str()))
        || has_duplicates(pairs.iter().map(|p| p.right_content.as_str()));

    if issues.is_empty() {
        Ok(ValidQuestion {
            content,
            explanation,
            options,
            statements,
            pairs,
        })
    } else {
        Err(issues)
    }
}

/// Panjang judul wacana terbesar setelah dipangkas (Q-127).
pub const MAX_PASSAGE_TITLE_CHARS: usize = 200;

/// Wacana sebelum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PassageDraft {
    pub title: String,
    pub content: String,
}

/// Wacana yang lolos validasi: judul dan konten sudah dipangkas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidPassage {
    pub title: String,
    pub content: String,
}

/// Validasi wacana (Q-127): judul 1–200 karakter, konten Markdown 1–50.000 karakter. Galat
/// dikembalikan sebagai `(field, kode)` berurutan.
pub fn validate_passage(draft: PassageDraft) -> Result<ValidPassage, Vec<(String, &'static str)>> {
    let mut issues = QuestionIssues::default();
    let title = required_text(
        &mut issues,
        "title".to_owned(),
        &draft.title,
        MAX_PASSAGE_TITLE_CHARS,
    );
    let content = required_text(
        &mut issues,
        "content".to_owned(),
        &draft.content,
        MAX_QUESTION_TEXT_CHARS,
    );
    if issues.fields.is_empty() {
        Ok(ValidPassage { title, content })
    } else {
        Err(issues.fields)
    }
}

/// Awalan rujukan media di konten Markdown (Q-126), misalnya `![](media:0193…)`.
pub(crate) const MEDIA_REF_PREFIX: &str = "media:";
/// Panjang UUID berbentuk teks bertanda hubung.
pub(crate) const UUID_CHARS: usize = 36;

/// Media yang dirujuk `text` sebagai `media:{media_id}`; awalan tanpa UUID sah diabaikan.
pub fn media_refs(text: &str) -> BTreeSet<MediaAssetId> {
    text.match_indices(MEDIA_REF_PREFIX)
        .filter_map(|(at, _)| {
            let start = at + MEDIA_REF_PREFIX.len();
            let candidate = text.get(start..start + UUID_CHARS)?;
            Uuid::try_parse(candidate).ok()
        })
        .map(MediaAssetId::from_uuid)
        .collect()
}

#[cfg(test)]
mod passage_tests {
    use super::*;

    #[test]
    fn wacana_dipangkas_dan_dibatasi() {
        let valid = validate_passage(PassageDraft {
            title: "  Teks bacaan 1 ".to_owned(),
            content: " Bacalah teks berikut. ".to_owned(),
        });
        assert_eq!(
            valid,
            Ok(ValidPassage {
                title: "Teks bacaan 1".to_owned(),
                content: "Bacalah teks berikut.".to_owned(),
            })
        );
        assert_eq!(
            validate_passage(PassageDraft {
                title: " ".to_owned(),
                content: "x".repeat(MAX_QUESTION_TEXT_CHARS + 1),
            }),
            Err(vec![
                ("title".to_owned(), "required"),
                ("content".to_owned(), "invalid"),
            ])
        );
        assert_eq!(
            validate_passage(PassageDraft {
                title: "é".repeat(MAX_PASSAGE_TITLE_CHARS),
                content: "ok".to_owned(),
            })
            .map(|p| p.title.chars().count()),
            Ok(MAX_PASSAGE_TITLE_CHARS)
        );
        assert_eq!(
            validate_passage(PassageDraft {
                title: "é".repeat(MAX_PASSAGE_TITLE_CHARS + 1),
                content: String::new(),
            }),
            Err(vec![
                ("title".to_owned(), "invalid"),
                ("content".to_owned(), "required"),
            ])
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semua_tipe_soal_sekali_dan_tiga_berkunci_opsi() {
        let names: BTreeSet<&str> = QuestionType::ALL.iter().map(|kind| kind.as_str()).collect();
        assert_eq!(names.len(), QuestionType::ALL.len());
        for kind in QuestionType::ALL {
            assert_eq!(QuestionType::parse(kind.as_str()), Ok(kind));
        }
        let keyed: Vec<QuestionType> = QuestionType::ALL
            .into_iter()
            .filter(|kind| kind.keyed_by_options())
            .collect();
        assert_eq!(
            keyed,
            [
                QuestionType::MultipleChoice,
                QuestionType::ComplexMultipleChoice,
                QuestionType::TrueFalse
            ]
        );
    }

    #[test]
    fn nama_dipangkas_dan_dibatasi() {
        assert_eq!(
            PackageName::parse("  PSAT Bahasa Inggris ").map(|n| n.as_str().to_owned()),
            Ok("PSAT Bahasa Inggris".to_owned())
        );
        assert!(PackageName::parse("   ").is_err());
        assert!(PackageName::parse(&"a".repeat(200)).is_ok());
        assert!(PackageName::parse(&"é".repeat(201)).is_err());
    }

    #[test]
    fn tingkat_romawi_satu_sampai_dua_belas() {
        let romans: Vec<_> = (1..=12)
            .map(|level| PackageGrade::new(level).map(PackageGrade::roman))
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            romans,
            [
                "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"
            ]
        );
        assert!(PackageGrade::new(0).is_err());
        assert!(PackageGrade::new(13).is_err());
    }

    #[test]
    fn kode_paket_mengikuti_pola_qb_01() {
        let prefix = package_code_prefix("BING", PackageGrade::new(10).unwrap(), "PSAT");
        assert_eq!(prefix, "BING-X-PSAT");
        assert_eq!(package_code(&prefix, 1), "BING-X-PSAT-001");
        assert_eq!(package_code(&prefix, 42), "BING-X-PSAT-042");
        assert_eq!(package_code(&prefix, 999), "BING-X-PSAT-999");
        assert_eq!(package_code(&prefix, 1000), "BING-X-PSAT-1000");
    }

    fn option(content: &str, is_correct: bool) -> OptionDraft {
        OptionDraft {
            id: None,
            content: content.to_owned(),
            is_correct,
        }
    }

    fn choice(options: Vec<OptionDraft>) -> QuestionDraft {
        QuestionDraft {
            content: " Ibu kota Indonesia? ".to_owned(),
            options,
            ..QuestionDraft::default()
        }
    }

    fn fields(issues: &QuestionIssues) -> Vec<(&str, &str)> {
        issues
            .fields
            .iter()
            .map(|(field, code)| (field.as_str(), *code))
            .collect()
    }

    #[test]
    fn pg_sah_dipangkas() {
        let valid = validate_question(
            QuestionType::MultipleChoice,
            choice(vec![option(" Jakarta ", true), option("Bandung", false)]),
        )
        .unwrap();
        assert_eq!(valid.content, "Ibu kota Indonesia?");
        assert_eq!(valid.options[0].content, "Jakarta");
        assert_eq!(valid.explanation, None);
    }

    #[test]
    fn tanpa_kunci_untuk_tipe_berkunci_opsi() {
        for kind in [
            QuestionType::MultipleChoice,
            QuestionType::ComplexMultipleChoice,
            QuestionType::TrueFalse,
        ] {
            let issues = validate_question(
                kind,
                choice(vec![option("Benar", false), option("Salah", false)]),
            )
            .unwrap_err();
            assert!(issues.missing_key, "{kind:?}");
            assert!(issues.fields.is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn jumlah_kunci_dan_opsi_per_tipe() {
        let two_keys = choice(vec![option("A", true), option("B", true)]);
        let issues = validate_question(QuestionType::MultipleChoice, two_keys.clone()).unwrap_err();
        assert_eq!(fields(&issues), [("options", "invalid")]);
        assert!(validate_question(QuestionType::ComplexMultipleChoice, two_keys).is_ok());

        let three = choice(vec![
            option("A", true),
            option("B", false),
            option("C", false),
        ]);
        let issues = validate_question(QuestionType::TrueFalse, three).unwrap_err();
        assert_eq!(fields(&issues), [("options", "invalid")]);

        let one = choice(vec![option("A", true)]);
        let issues = validate_question(QuestionType::MultipleChoice, one).unwrap_err();
        assert_eq!(fields(&issues), [("options", "invalid")]);

        let eleven = choice(
            (0..11)
                .map(|i| option(&format!("Opsi {i}"), i == 0))
                .collect(),
        );
        let issues = validate_question(QuestionType::MultipleChoice, eleven).unwrap_err();
        assert_eq!(fields(&issues), [("options", "invalid")]);
    }

    #[test]
    fn turunan_harus_cocok_dengan_tipe() {
        let mut draft = choice(vec![option("A", true), option("B", false)]);
        draft.pairs = vec![PairDraft {
            id: None,
            left_content: "x".to_owned(),
            right_content: "y".to_owned(),
        }];
        let issues = validate_question(QuestionType::MultipleChoice, draft.clone()).unwrap_err();
        assert_eq!(fields(&issues), [("pairs", "invalid")]);

        let issues = validate_question(QuestionType::Essay, draft).unwrap_err();
        assert_eq!(
            fields(&issues),
            [("options", "invalid"), ("pairs", "invalid")]
        );

        let essay = QuestionDraft {
            content: "Jelaskan.".to_owned(),
            explanation: Some("  ".to_owned()),
            ..QuestionDraft::default()
        };
        assert_eq!(
            validate_question(QuestionType::Essay, essay)
                .unwrap()
                .explanation,
            None
        );
    }

    #[test]
    fn bs_majemuk_dan_menjodohkan() {
        let statements = QuestionDraft {
            content: "Tentukan benar atau salah.".to_owned(),
            statements: vec![StatementDraft {
                id: None,
                content: "Air mendidih pada 100 °C".to_owned(),
                is_true: true,
            }],
            ..QuestionDraft::default()
        };
        assert!(validate_question(QuestionType::MultipleTrueFalse, statements.clone()).is_ok());
        let issues = validate_question(
            QuestionType::MultipleTrueFalse,
            QuestionDraft {
                statements: Vec::new(),
                ..statements
            },
        )
        .unwrap_err();
        assert_eq!(fields(&issues), [("statements", "invalid")]);

        let pair = |left: &str, right: &str| PairDraft {
            id: None,
            left_content: left.to_owned(),
            right_content: right.to_owned(),
        };
        let matching = QuestionDraft {
            content: "Jodohkan.".to_owned(),
            pairs: vec![pair("Jakarta", "DKI"), pair(" ", "Jabar")],
            ..QuestionDraft::default()
        };
        let issues = validate_question(QuestionType::Matching, matching).unwrap_err();
        assert_eq!(fields(&issues), [("pairs[1].left_content", "required")]);
    }

    #[test]
    fn kembar_dibandingkan_tanpa_spasi_dan_huruf_besar() {
        let issues = validate_question(
            QuestionType::MultipleChoice,
            choice(vec![option("Ibu  Kota", true), option(" ibu kota ", false)]),
        )
        .unwrap_err();
        assert!(issues.duplicates);
        assert!(issues.fields.is_empty());

        let pair = |left: &str, right: &str| PairDraft {
            id: None,
            left_content: left.to_owned(),
            right_content: right.to_owned(),
        };
        let matching = QuestionDraft {
            content: "Jodohkan.".to_owned(),
            pairs: vec![pair("A", "Sama"), pair("B", "SAMA")],
            ..QuestionDraft::default()
        };
        assert!(
            validate_question(QuestionType::Matching, matching)
                .unwrap_err()
                .duplicates
        );
    }

    #[test]
    fn batas_panjang_teks() {
        let mut draft = choice(vec![
            option(&"o".repeat(MAX_PART_TEXT_CHARS + 1), true),
            option("B", false),
        ]);
        draft.content = "é".repeat(MAX_QUESTION_TEXT_CHARS + 1);
        draft.explanation = Some("p".repeat(MAX_QUESTION_TEXT_CHARS + 1));
        let issues = validate_question(QuestionType::MultipleChoice, draft).unwrap_err();
        assert_eq!(
            fields(&issues),
            [
                ("content", "invalid"),
                ("explanation", "invalid"),
                ("options[0].content", "invalid"),
            ]
        );
    }

    #[test]
    fn bobot_dua_desimal() {
        assert_eq!(
            QuestionWeight::from_decimal(1.0),
            Ok(QuestionWeight::DEFAULT)
        );
        assert_eq!(
            QuestionWeight::from_decimal(2.5).map(QuestionWeight::hundredths),
            Ok(250)
        );
        assert_eq!(
            QuestionWeight::from_decimal(9999.99).map(QuestionWeight::hundredths),
            Ok(999_999)
        );
        for bad in [0.0, -1.0, 0.001, 1.005, 10_000.0, f64::NAN, f64::INFINITY] {
            assert!(QuestionWeight::from_decimal(bad).is_err(), "{bad}");
        }
        assert_eq!(
            QuestionWeight::from_hundredths(250).unwrap().as_decimal(),
            2.5
        );
    }

    #[test]
    fn rujukan_media_di_semua_teks() {
        let a = "0193a000-0000-7000-8000-0000000000a1";
        let b = "0193a000-0000-7000-8000-0000000000b1";
        let mut draft = choice(vec![
            option(&format!("![](media:{b})"), true),
            option("media:bukan-uuid", false),
        ]);
        draft.content = format!("Lihat ![gambar](media:{a}) dan lagi media:{a}");
        let valid = validate_question(QuestionType::MultipleChoice, draft).unwrap();
        let refs: Vec<String> = valid.media_refs().iter().map(ToString::to_string).collect();
        assert_eq!(refs, [a, b]);
        assert!(media_refs("media:").is_empty());
        assert!(media_refs("media:0193a000").is_empty());
    }

    proptest::proptest! {
        #[test]
        fn validasi_tidak_pernah_panik(
            kind in 0usize..6,
            content in ".{0,40}",
            options in proptest::collection::vec((".{0,8}", proptest::bool::ANY), 0..12),
        ) {
            let kinds = [
                QuestionType::MultipleChoice,
                QuestionType::ComplexMultipleChoice,
                QuestionType::TrueFalse,
                QuestionType::MultipleTrueFalse,
                QuestionType::Matching,
                QuestionType::Essay,
            ];
            let draft = QuestionDraft {
                content,
                options: options
                    .into_iter()
                    .map(|(content, is_correct)| OptionDraft { id: None, content, is_correct })
                    .collect(),
                ..QuestionDraft::default()
            };
            let _ = validate_question(kinds[kind], draft);
        }

        #[test]
        fn kunci_kembar_stabil(text in ".{0,30}") {
            let key = duplicate_key(&text);
            proptest::prop_assert_eq!(duplicate_key(&key), key.clone());
            proptest::prop_assert_eq!(duplicate_key(&format!("  {}  ", text.to_uppercase())), duplicate_key(&text.to_uppercase()));
        }

        #[test]
        fn rujukan_media_tidak_pernah_panik(text in "\\PC{0,60}") {
            let _ = media_refs(&text);
        }
    }

    #[test]
    fn mode_berbagi() {
        assert_eq!(ShareMode::parse("view"), Ok(ShareMode::View));
        assert_eq!(ShareMode::parse("copy"), Ok(ShareMode::Copy));
        assert!(ShareMode::parse("edit").is_err());
        assert!(ShareMode::Copy.allows_copy());
        assert!(!ShareMode::View.allows_copy());
    }
}
