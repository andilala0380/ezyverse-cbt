//! Manajemen ujian (PRD 6.5). F1-08.1: ujian dengan paket soal dari bank, kartu pengaturan, dan
//! token 6 digit (EXM-01..03; Q-128 opsi a). Sesi, kelas peserta, agama, dan potong keterlambatan
//! menyusul di F1-08.2; Remedial/Susulan di F3-07.

id_type!(
    /// ID ujian.
    ExamId
);

/// Batas judul ujian setelah dipangkas (Q-128).
pub const MAX_EXAM_TITLE_CHARS: usize = 200;
/// Rentang durasi ujian dalam menit (Q-128).
pub const DURATION_MINUTES: std::ops::RangeInclusive<i64> = 1..=1440;
/// Rentang KKM (Q-128).
pub const KKM: std::ops::RangeInclusive<i64> = 0..=100;
/// Atribut Cedar `status` ujian sampai F1-08.2/F1-10.1 menurunkannya dari jendela sesi dan
/// peserta (Q-128); belum ada kebijakan yang memakainya.
pub const DRAFT_STATUS: &str = "draft";

/// Isi ujian yang dikirim pengguna, sebelum divalidasi; angka yang tidak dikirim bernilai `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamDraft {
    pub title: String,
    pub duration_minutes: Option<i64>,
    pub kkm: Option<i64>,
}

/// Isi ujian yang sah: judul dipangkas, durasi dan KKM dalam rentang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidExam {
    pub title: String,
    pub duration_minutes: i32,
    pub kkm: i16,
}

/// Memvalidasi isi ujian; galatnya `(field, kode)` berurutan.
pub fn validate_exam(draft: ExamDraft) -> Result<ValidExam, Vec<(String, &'static str)>> {
    let mut fields = Vec::new();
    let title = draft.title.trim().to_owned();
    if title.is_empty() {
        fields.push(("title".to_owned(), "required"));
    } else if title.chars().count() > MAX_EXAM_TITLE_CHARS {
        fields.push(("title".to_owned(), "invalid"));
    }
    let duration_minutes = in_range(
        &mut fields,
        "duration_minutes",
        draft.duration_minutes,
        DURATION_MINUTES,
    );
    let kkm = in_range(&mut fields, "kkm", draft.kkm, KKM);
    match (fields.is_empty(), duration_minutes, kkm) {
        (true, Some(duration_minutes), Some(kkm)) => Ok(ValidExam {
            title,
            duration_minutes,
            kkm,
        }),
        _ => Err(fields),
    }
}

fn in_range<T: TryFrom<i64>>(
    fields: &mut Vec<(String, &'static str)>,
    field: &str,
    value: Option<i64>,
    range: std::ops::RangeInclusive<i64>,
) -> Option<T> {
    let Some(value) = value else {
        fields.push((field.to_owned(), "required"));
        return None;
    };
    let converted = range
        .contains(&value)
        .then(|| T::try_from(value).ok())
        .flatten();
    if converted.is_none() {
        fields.push((field.to_owned(), "invalid"));
    }
    converted
}

/// Token ujian: tepat 6 digit angka (EXM-03).
#[derive(Clone, PartialEq, Eq)]
pub struct ExamToken(String);

impl ExamToken {
    /// Jumlah token yang mungkin.
    pub const SPACE: u32 = 1_000_000;

    /// Token dari bilangan acak; `n` diambil modulo [`Self::SPACE`] dan diberi nol di depan.
    pub fn from_number(n: u32) -> Self {
        Self(format!("{:06}", n % Self::SPACE))
    }

    /// Token tersimpan; `None` bila bukan 6 digit angka.
    pub fn parse(value: &str) -> Option<Self> {
        (value.len() == 6 && value.bytes().all(|b| b.is_ascii_digit()))
            .then(|| Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Nilai token tidak ditulis ke log (EXM-03).
impl std::fmt::Debug for ExamToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExamToken(******)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(title: &str, duration_minutes: i64, kkm: i64) -> ExamDraft {
        ExamDraft {
            title: title.to_owned(),
            duration_minutes: Some(duration_minutes),
            kkm: Some(kkm),
        }
    }

    #[test]
    fn ujian_dipangkas_dan_dibatasi() {
        assert_eq!(
            validate_exam(draft("  PSAT Bahasa Inggris ", 90, 75)),
            Ok(ValidExam {
                title: "PSAT Bahasa Inggris".to_owned(),
                duration_minutes: 90,
                kkm: 75,
            })
        );
        assert_eq!(
            validate_exam(draft(&"é".repeat(MAX_EXAM_TITLE_CHARS), 1440, 0)).map(|v| v.kkm),
            Ok(0)
        );
        assert_eq!(
            validate_exam(draft("PSAT", 1, 100)).map(|v| v.duration_minutes),
            Ok(1)
        );
    }

    #[test]
    fn ujian_di_luar_batas_ditolak_per_field() {
        assert_eq!(
            validate_exam(draft(" ", 0, 101)),
            Err(vec![
                ("title".to_owned(), "required"),
                ("duration_minutes".to_owned(), "invalid"),
                ("kkm".to_owned(), "invalid"),
            ])
        );
        assert_eq!(
            validate_exam(draft(&"a".repeat(MAX_EXAM_TITLE_CHARS + 1), 1441, -1)),
            Err(vec![
                ("title".to_owned(), "invalid"),
                ("duration_minutes".to_owned(), "invalid"),
                ("kkm".to_owned(), "invalid"),
            ])
        );
        assert_eq!(
            validate_exam(ExamDraft {
                title: "PSAT".to_owned(),
                duration_minutes: None,
                kkm: None,
            }),
            Err(vec![
                ("duration_minutes".to_owned(), "required"),
                ("kkm".to_owned(), "required"),
            ])
        );
    }

    #[test]
    fn token_enam_digit_dengan_nol_di_depan() {
        assert_eq!(ExamToken::from_number(42).as_str(), "000042");
        assert_eq!(ExamToken::from_number(1_234_567).as_str(), "234567");
        assert_eq!(
            ExamToken::parse("012345").map(|t| t.as_str().to_owned()),
            Some("012345".to_owned())
        );
        assert_eq!(ExamToken::parse("12345"), None);
        assert_eq!(ExamToken::parse("12345a"), None);
        assert_eq!(
            format!("{:?}", ExamToken::from_number(7)),
            "ExamToken(******)"
        );
    }
}
