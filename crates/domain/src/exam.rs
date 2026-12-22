//! Manajemen ujian (PRD 6.5). F1-08.1: ujian dengan paket soal dari bank, kartu pengaturan, dan
//! token 6 digit (EXM-01..03; Q-128 opsi a). F1-08.2: jadwal per sesi, kelas peserta, filter agama,
//! dan potong keterlambatan (EXM-05..08; Q-129 opsi a). Remedial/Susulan di F3-07.

use std::time::Duration;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::master::{ClassId, SessionSlotId};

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

/// Jendela satu sesi ujian yang dikirim pengguna, sebelum divalidasi (EXM-06). Waktu dalam
/// RFC 3339 dengan offset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowDraft {
    pub session_slot_id: Option<String>,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
}

/// Jendela sesi yang sah: `ends_at` sesudah `starts_at`. Keberadaan sesinya dicek store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionWindow {
    pub session_slot_id: SessionSlotId,
    pub starts_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
}

/// Isi ujian yang dikirim pengguna, sebelum divalidasi; angka yang tidak dikirim bernilai `None`.
/// `religion_filter` `None` = semua agama.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExamDraft {
    pub title: String,
    pub duration_minutes: Option<i64>,
    pub kkm: Option<i64>,
    pub session_windows: Vec<WindowDraft>,
    pub class_ids: Vec<String>,
    pub religion_filter: Option<String>,
}

/// Isi ujian yang sah: judul dipangkas, durasi dan KKM dalam rentang, sesi dan kelas tidak ganda,
/// agama berejaan daftar tenant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidExam {
    pub title: String,
    pub duration_minutes: i32,
    pub kkm: i16,
    pub session_windows: Vec<SessionWindow>,
    pub class_ids: Vec<ClassId>,
    pub religion_filter: Option<String>,
}

/// Memvalidasi isi ujian terhadap daftar agama tenant (`tenant_settings.religions`); galatnya
/// `(field, kode)` berurutan.
pub fn validate_exam(
    draft: ExamDraft,
    religions: &[String],
) -> Result<ValidExam, Vec<(String, &'static str)>> {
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
    let session_windows = windows(&mut fields, &draft.session_windows);
    let class_ids = classes(&mut fields, &draft.class_ids);
    let religion_filter = match draft.religion_filter.as_deref() {
        None => Some(None),
        Some(text) => {
            let found = normalize_religion(text, religions);
            if found.is_none() {
                fields.push(("religion_filter".to_owned(), "invalid"));
            }
            found.map(Some)
        }
    };
    match (fields.is_empty(), duration_minutes, kkm, religion_filter) {
        (true, Some(duration_minutes), Some(kkm), Some(religion_filter)) => Ok(ValidExam {
            title,
            duration_minutes,
            kkm,
            session_windows,
            class_ids,
            religion_filter,
        }),
        _ => Err(fields),
    }
}

/// UUID wajib dari teks; yang kosong dicatat `required`, yang tidak sah `invalid`.
fn uuid_at(
    fields: &mut Vec<(String, &'static str)>,
    field: String,
    text: Option<&str>,
) -> Option<Uuid> {
    match text.map(str::trim) {
        None | Some("") => {
            fields.push((field, "required"));
            None
        }
        Some(text) => {
            let id = Uuid::parse_str(text).ok();
            if id.is_none() {
                fields.push((field, "invalid"));
            }
            id
        }
    }
}

/// Waktu RFC 3339 wajib; yang kosong dicatat `required`, yang tidak sah `invalid`.
fn time_at(
    fields: &mut Vec<(String, &'static str)>,
    field: String,
    text: Option<&str>,
) -> Option<OffsetDateTime> {
    match text.map(str::trim) {
        None | Some("") => {
            fields.push((field, "required"));
            None
        }
        Some(text) => {
            let at = OffsetDateTime::parse(text, &Rfc3339).ok();
            if at.is_none() {
                fields.push((field, "invalid"));
            }
            at
        }
    }
}

/// Jendela sesi: sesi wajib dan tidak ganda (`duplicate` pada kemunculan berikutnya), kedua waktu
/// wajib, `ends_at` harus sesudah `starts_at`.
fn windows(fields: &mut Vec<(String, &'static str)>, drafts: &[WindowDraft]) -> Vec<SessionWindow> {
    let mut valid: Vec<SessionWindow> = Vec::with_capacity(drafts.len());
    let mut seen = Vec::with_capacity(drafts.len());
    for (at, draft) in drafts.iter().enumerate() {
        let name = |part: &str| format!("session_windows[{at}].{part}");
        let slot = uuid_at(
            fields,
            name("session_slot_id"),
            draft.session_slot_id.as_deref(),
        );
        if let Some(slot) = slot {
            if seen.contains(&slot) {
                fields.push((name("session_slot_id"), "duplicate"));
            }
            seen.push(slot);
        }
        let starts_at = time_at(fields, name("starts_at"), draft.starts_at.as_deref());
        let ends_at = time_at(fields, name("ends_at"), draft.ends_at.as_deref());
        if let (Some(starts_at), Some(ends_at)) = (starts_at, ends_at) {
            if ends_at <= starts_at {
                fields.push((name("ends_at"), "invalid"));
            } else if let Some(slot) = slot {
                valid.push(SessionWindow {
                    session_slot_id: SessionSlotId::from_uuid(slot),
                    starts_at,
                    ends_at,
                });
            }
        }
    }
    valid
}

/// Kelas peserta: UUID wajib dan tidak ganda (`duplicate` pada kemunculan berikutnya).
fn classes(fields: &mut Vec<(String, &'static str)>, texts: &[String]) -> Vec<ClassId> {
    let mut valid: Vec<ClassId> = Vec::with_capacity(texts.len());
    for (at, text) in texts.iter().enumerate() {
        let name = format!("class_ids[{at}]");
        if let Some(id) = uuid_at(fields, name.clone(), Some(text)).map(ClassId::from_uuid) {
            if valid.contains(&id) {
                fields.push((name, "duplicate"));
            } else {
                valid.push(id);
            }
        }
    }
    valid
}

/// Ejaan lain yang dikenali (EXM-08; Q-129): ejaan kecil → ejaan baku. Hasilnya dipakai hanya bila
/// ejaan baku itu ada di daftar agama tenant.
const RELIGION_ALIASES: &[(&str, &str)] = &[
    ("budha", "Buddha"),
    ("buda", "Buddha"),
    ("kong hu cu", "Konghucu"),
    ("khonghucu", "Konghucu"),
    ("konghuchu", "Konghucu"),
    ("protestan", "Kristen"),
    ("kristen protestan", "Kristen"),
    ("katholik", "Katolik"),
];

/// Agama dari daftar tenant yang cocok dengan `text` tanpa membedakan huruf besar/kecil dan spasi
/// tepi, langsung atau lewat [`RELIGION_ALIASES`]; hasilnya berejaan daftar tenant.
pub fn normalize_religion(text: &str, religions: &[String]) -> Option<String> {
    let wanted = text.trim().to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    let find = |name: &str| {
        religions
            .iter()
            .find(|known| known.trim().to_lowercase() == name.to_lowercase())
            .cloned()
    };
    find(&wanted).or_else(|| {
        RELIGION_ALIASES
            .iter()
            .find(|(alias, _)| *alias == wanted)
            .and_then(|(_, canonical)| find(canonical))
    })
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

/// Token salah per peserta sebelum percobaan token diblokir (PRD EXM-04; BE §8.5).
pub const TOKEN_MAX_FAILURES: u32 = 5;
/// Jendela hitung token salah sejak gagal pertama, sekaligus lama blokir sejak gagal ke-
/// [`TOKEN_MAX_FAILURES`] (PRD EXM-04; Q-131).
pub const TOKEN_LOCK: Duration = Duration::from_secs(15 * 60);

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

    /// Token isian siswa cocok, setelah spasi tepinya dipangkas (Q-131). Waktu perbandingan tidak
    /// bergantung pada posisi digit yang berbeda.
    pub fn matches(&self, input: &str) -> bool {
        let input = input.trim().as_bytes();
        let stored = self.0.as_bytes();
        let mut diff = u8::from(input.len() != stored.len());
        for (i, byte) in stored.iter().enumerate() {
            diff |= byte ^ input.get(i).copied().unwrap_or(0);
        }
        diff == 0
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
            ..ExamDraft::default()
        }
    }

    fn validate(draft: ExamDraft) -> Result<ValidExam, Vec<(String, &'static str)>> {
        validate_exam(draft, &religions())
    }

    fn religions() -> Vec<String> {
        ["Islam", "Kristen", "Katolik", "Hindu", "Buddha", "Konghucu"]
            .map(str::to_owned)
            .to_vec()
    }

    fn window(slot: &str, starts_at: &str, ends_at: &str) -> WindowDraft {
        WindowDraft {
            session_slot_id: Some(slot.to_owned()),
            starts_at: Some(starts_at.to_owned()),
            ends_at: Some(ends_at.to_owned()),
        }
    }

    const SLOT_1: &str = "0193a000-0000-7000-8000-000000000001";
    const SLOT_2: &str = "0193a000-0000-7000-8000-000000000002";

    #[test]
    fn jadwal_kelas_dan_agama_yang_sah() {
        let valid = validate(ExamDraft {
            session_windows: vec![
                window(
                    SLOT_2,
                    "2027-01-11T10:00:00+07:00",
                    "2027-01-11T11:30:00+07:00",
                ),
                window(
                    SLOT_1,
                    "2027-01-11T07:30:00+07:00",
                    "2027-01-11T09:00:00+07:00",
                ),
            ],
            class_ids: vec![format!(" {SLOT_1} "), SLOT_2.to_owned()],
            religion_filter: Some(" kong hu cu ".to_owned()),
            ..draft("PSAT", 90, 75)
        });
        let Ok(valid) = valid else {
            panic!("isian sah ditolak: {valid:?}");
        };
        assert_eq!(valid.session_windows.len(), 2);
        assert_eq!(
            valid.session_windows[1]
                .session_slot_id
                .as_uuid()
                .to_string(),
            SLOT_1
        );
        assert_eq!(
            valid.session_windows[0].ends_at - valid.session_windows[0].starts_at,
            time::Duration::minutes(90)
        );
        assert_eq!(valid.class_ids.len(), 2);
        assert_eq!(valid.religion_filter.as_deref(), Some("Konghucu"));
        assert_eq!(
            validate(draft("PSAT", 90, 75)).map(|v| v.religion_filter),
            Ok(None)
        );
    }

    #[test]
    fn jadwal_dan_kelas_yang_salah_ditolak_per_item() {
        assert_eq!(
            validate(ExamDraft {
                session_windows: vec![
                    window(
                        SLOT_1,
                        "2027-01-11T07:30:00+07:00",
                        "2027-01-11T09:00:00+07:00"
                    ),
                    window(SLOT_1, "2027-01-11 07:30", "2027-01-11T07:30:00+07:00"),
                    WindowDraft {
                        session_slot_id: Some("bukan-uuid".to_owned()),
                        starts_at: Some("2027-01-11T09:00:00+07:00".to_owned()),
                        ends_at: Some("2027-01-11T08:00:00+07:00".to_owned()),
                    },
                    WindowDraft::default(),
                ],
                class_ids: vec![
                    SLOT_1.to_owned(),
                    " ".to_owned(),
                    SLOT_1.to_owned(),
                    "x".to_owned()
                ],
                religion_filter: Some("Sunda Wiwitan".to_owned()),
                ..draft("PSAT", 90, 75)
            }),
            Err(vec![
                ("session_windows[1].session_slot_id".to_owned(), "duplicate"),
                ("session_windows[1].starts_at".to_owned(), "invalid"),
                ("session_windows[2].session_slot_id".to_owned(), "invalid"),
                ("session_windows[2].ends_at".to_owned(), "invalid"),
                ("session_windows[3].session_slot_id".to_owned(), "required"),
                ("session_windows[3].starts_at".to_owned(), "required"),
                ("session_windows[3].ends_at".to_owned(), "required"),
                ("class_ids[1]".to_owned(), "required"),
                ("class_ids[2]".to_owned(), "duplicate"),
                ("class_ids[3]".to_owned(), "invalid"),
                ("religion_filter".to_owned(), "invalid"),
            ])
        );
    }

    #[test]
    fn agama_dikenali_dari_ejaan_lain_hanya_bila_ada_di_daftar_tenant() {
        let list = religions();
        for (text, expected) in [
            ("islam", Some("Islam")),
            ("  BUDHA ", Some("Buddha")),
            ("Buda", Some("Buddha")),
            ("Khonghucu", Some("Konghucu")),
            ("Konghuchu", Some("Konghucu")),
            ("Protestan", Some("Kristen")),
            ("kristen protestan", Some("Kristen")),
            ("Katholik", Some("Katolik")),
            ("", None),
            ("Kepercayaan", None),
        ] {
            assert_eq!(
                normalize_religion(text, &list).as_deref(),
                expected,
                "{text}"
            );
        }
        let short = vec!["Islam".to_owned(), "Kristen Protestan".to_owned()];
        assert_eq!(normalize_religion("Budha", &short), None);
        assert_eq!(normalize_religion("Protestan", &short), None);
        assert_eq!(
            normalize_religion("kristen protestan", &short).as_deref(),
            Some("Kristen Protestan")
        );
    }

    #[test]
    fn ujian_dipangkas_dan_dibatasi() {
        assert_eq!(
            validate(draft("  PSAT Bahasa Inggris ", 90, 75)),
            Ok(ValidExam {
                title: "PSAT Bahasa Inggris".to_owned(),
                duration_minutes: 90,
                kkm: 75,
                session_windows: Vec::new(),
                class_ids: Vec::new(),
                religion_filter: None,
            })
        );
        assert_eq!(
            validate(draft(&"é".repeat(MAX_EXAM_TITLE_CHARS), 1440, 0)).map(|v| v.kkm),
            Ok(0)
        );
        assert_eq!(
            validate(draft("PSAT", 1, 100)).map(|v| v.duration_minutes),
            Ok(1)
        );
    }

    #[test]
    fn ujian_di_luar_batas_ditolak_per_field() {
        assert_eq!(
            validate(draft(" ", 0, 101)),
            Err(vec![
                ("title".to_owned(), "required"),
                ("duration_minutes".to_owned(), "invalid"),
                ("kkm".to_owned(), "invalid"),
            ])
        );
        assert_eq!(
            validate(draft(&"a".repeat(MAX_EXAM_TITLE_CHARS + 1), 1441, -1)),
            Err(vec![
                ("title".to_owned(), "invalid"),
                ("duration_minutes".to_owned(), "invalid"),
                ("kkm".to_owned(), "invalid"),
            ])
        );
        assert_eq!(
            validate(ExamDraft {
                title: "PSAT".to_owned(),
                ..ExamDraft::default()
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

    #[test]
    fn token_dicocokkan_setelah_spasi_tepi_dipangkas() {
        let token = ExamToken::from_number(12_345);
        assert!(token.matches("012345"));
        assert!(token.matches("  012345\n"));
        for wrong in ["", "12345", "012346", "0123456", "112345", "0123 45"] {
            assert!(!token.matches(wrong), "{wrong:?}");
        }
    }
}
