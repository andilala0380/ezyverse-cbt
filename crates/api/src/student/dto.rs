//! DTO rute siswa `/student/*` (BE §6.4). Modul ini tidak mengimpor tipe soal admin, agar kunci
//! jawaban tidak mungkin terbawa. Token ujian hanya ada di daftar ujian, dan hanya bila
//! `hide_token` mati (PRD EXM-03); halaman konfirmasi tidak pernah menerimanya. Paper (Q-132 opsi
//! a, SEC-001) tidak punya field kunci: tanpa `is_correct`, `is_true`, pasangan kiri–kanan,
//! pembahasan, dan bobot; sisi kanan menjodohkan dirujuk indeksnya, bukan ID pasangan.

use std::collections::BTreeMap;

use application::media_url::MediaUrls;
use application::ports::participants::Report;
use application::ports::student_exams::{PaperPart, PaperPassage, PaperQuestion};
use application::student_exams::{
    ExamState, IndicatorReceipt, ListedExam, ParticipantPaper, Started, ViolationReceipt,
};
use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::participant::PAPER_MEDIA_GRACE;
use domain::question_bank::{QuestionType, media_refs};
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use shared::error::{AppError, FieldError};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::timestamp;

/// Satu ujian tempat siswa menjadi peserta (STU-01).
#[derive(Debug, Serialize, ToSchema)]
pub struct StudentExamResponse {
    pub id: String,
    pub title: String,
    pub subject_name: String,
    pub exam_type_name: String,
    /// Menit.
    pub duration_minutes: i32,
    /// Jumlah soal ujian.
    pub question_count: u32,
    /// Agama peserta; `null` = semua agama.
    pub religion_filter: Option<String>,
    /// Sesi siswa.
    pub session_slot_name: String,
    /// Awal jendela sesi siswa.
    #[schema(format = DateTime)]
    pub starts_at: String,
    /// Akhir jendela sesi siswa.
    #[schema(format = DateTime)]
    pub ends_at: String,
    /// Status peserta: `terjadwal`, `berlangsung`, `diblokir`, atau `selesai`.
    pub status: String,
    /// 6 digit angka bila *Tampil Token* menyala (`hide_token` mati); selain itu `null`.
    pub token: Option<String>,
}

impl From<ListedExam> for StudentExamResponse {
    fn from(listed: ListedExam) -> Self {
        let exam = listed.exam;
        Self {
            id: exam.id.to_string(),
            title: exam.title,
            subject_name: exam.subject_name,
            exam_type_name: exam.exam_type_name,
            duration_minutes: exam.duration_minutes,
            question_count: exam.question_count,
            religion_filter: exam.religion_filter,
            session_slot_name: exam.session_slot_name,
            starts_at: timestamp(exam.starts_at),
            ends_at: timestamp(exam.ends_at),
            status: exam.status.as_str().to_owned(),
            token: listed.token.map(|token| token.as_str().to_owned()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StudentExamsResponse {
    /// Semua ujian siswa, urut awal jendela lalu judul. Tab dashboard dibagi klien dari `status`,
    /// `starts_at`, `ends_at`, dan `server_now`.
    pub items: Vec<StudentExamResponse>,
    /// Waktu server saat respons dibuat.
    #[schema(format = DateTime)]
    pub server_now: String,
}

impl StudentExamsResponse {
    pub fn new(items: Vec<ListedExam>, now: OffsetDateTime) -> Self {
        Self {
            items: items.into_iter().map(StudentExamResponse::from).collect(),
            server_now: timestamp(now),
        }
    }
}

/// Body `POST /student/exams/{id}/start`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct StartExamRequest {
    /// Token 6 digit; spasi tepi diabaikan.
    #[serde(default)]
    pub token: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StartExamResponse {
    pub participant_id: String,
    /// Selalu `berlangsung`.
    pub status: String,
    /// Saat peserta pertama kali mulai.
    #[schema(format = DateTime)]
    pub started_at: String,
    /// Waktu server saat respons dibuat.
    #[schema(format = DateTime)]
    pub server_now: String,
}

impl StartExamResponse {
    pub fn new(started: Started, now: OffsetDateTime) -> Self {
        Self {
            participant_id: started.participant.to_string(),
            status: started.status.as_str().to_owned(),
            started_at: timestamp(started.started_at),
            server_now: timestamp(now),
        }
    }
}

/// `GET /student/exams/{id}/state`.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExamStateResponse {
    /// `null` bila belum pernah mulai.
    pub participant_id: Option<String>,
    /// `terjadwal`, `berlangsung`, `diblokir`, atau `selesai`.
    pub status: String,
    /// Saat pertama kali mulai; `null` bila belum pernah mulai.
    #[schema(format = DateTime)]
    pub started_at: Option<String>,
    /// Tenggat peserta dari server (BE §13.2); `null` bila belum pernah mulai.
    #[schema(format = DateTime)]
    pub deadline: Option<String>,
    /// Waktu server saat respons dibuat; klien menghitung selisih jamnya darinya (FE §11.2).
    #[schema(format = DateTime)]
    pub server_now: String,
}

impl ExamStateResponse {
    pub fn new(state: ExamState, now: OffsetDateTime) -> Self {
        Self {
            participant_id: state.participant.map(|id| id.to_string()),
            status: state.status.as_str().to_owned(),
            started_at: state.started_at.map(timestamp),
            deadline: state.deadline.map(timestamp),
            server_now: timestamp(now),
        }
    }
}

/// Opsi, pernyataan, atau sisi kiri menjodohkan: ID dan isi saja.
#[derive(Debug, Serialize, ToSchema)]
pub struct PaperPartResponse {
    pub id: String,
    /// Markdown; media dirujuk sebagai `media:{media_id}`.
    pub content: String,
}

impl From<PaperPart> for PaperPartResponse {
    fn from(part: PaperPart) -> Self {
        Self {
            id: part.id.to_string(),
            content: part.content,
        }
    }
}

/// Isi sisi kanan menjodohkan dalam urutan acak peserta.
#[derive(Debug, Serialize, ToSchema)]
pub struct PaperRightResponse {
    /// Posisi di `right`, mulai 0; jawaban merujuk indeks ini.
    #[schema(example = 0)]
    pub index: u32,
    pub content: String,
}

/// Soal menjodohkan: kiri dengan ID pasangan, kanan hanya isi dan indeks.
#[derive(Debug, Serialize, ToSchema)]
pub struct PaperMatchingResponse {
    pub left: Vec<PaperPartResponse>,
    pub right: Vec<PaperRightResponse>,
}

/// Satu soal paper.
#[derive(Debug, Serialize, ToSchema)]
pub struct PaperQuestionResponse {
    pub id: String,
    /// Nomor soal bagi peserta, mulai 1.
    #[schema(example = 1)]
    pub number: u32,
    /// `multiple_choice`, `complex_multiple_choice`, `true_false`, `multiple_true_false`,
    /// `matching`, atau `essay`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Markdown; media dirujuk sebagai `media:{media_id}`.
    pub content: String,
    /// Wacana di `passages`; `null` bila tanpa wacana.
    pub passage_id: Option<String>,
    /// Urutan peserta; kosong kecuali PG, PG Kompleks, dan Benar/Salah.
    pub options: Vec<PaperPartResponse>,
    /// Kosong kecuali Benar/Salah Majemuk.
    pub statements: Vec<PaperPartResponse>,
    /// `null` kecuali Menjodohkan.
    pub matching: Option<PaperMatchingResponse>,
}

impl From<PaperQuestion> for PaperQuestionResponse {
    fn from(question: PaperQuestion) -> Self {
        let matching = (question.kind == QuestionType::Matching).then(|| PaperMatchingResponse {
            left: question
                .left
                .into_iter()
                .map(PaperPartResponse::from)
                .collect(),
            right: (0_u32..)
                .zip(question.right)
                .map(|(index, content)| PaperRightResponse { index, content })
                .collect(),
        });
        Self {
            id: question.id.to_string(),
            number: question.position,
            kind: question.kind.as_str().to_owned(),
            content: question.content,
            passage_id: question.passage_id.map(|id| id.to_string()),
            options: question
                .options
                .into_iter()
                .map(PaperPartResponse::from)
                .collect(),
            statements: question
                .statements
                .into_iter()
                .map(PaperPartResponse::from)
                .collect(),
            matching,
        }
    }
}

/// Wacana yang dirujuk soal paper.
#[derive(Debug, Serialize, ToSchema)]
pub struct PaperPassageResponse {
    pub id: String,
    pub title: String,
    /// Markdown; media dirujuk sebagai `media:{media_id}`.
    pub content: String,
}

impl From<PaperPassage> for PaperPassageResponse {
    fn from(passage: PaperPassage) -> Self {
        Self {
            id: passage.id.to_string(),
            title: passage.title,
            content: passage.content,
        }
    }
}

/// `GET /student/exams/{id}/paper`.
#[derive(Debug, Serialize, ToSchema)]
pub struct PaperResponse {
    pub participant_id: String,
    pub exam_id: String,
    pub title: String,
    #[schema(format = DateTime)]
    pub started_at: String,
    /// Tenggat peserta dari server (BE §13.2).
    #[schema(format = DateTime)]
    pub deadline: String,
    /// Waktu server saat respons dibuat (FE §11.2).
    #[schema(format = DateTime)]
    pub server_now: String,
    /// Urutan peserta, sama di perangkat mana pun (STU-04).
    pub questions: Vec<PaperQuestionResponse>,
    pub passages: Vec<PaperPassageResponse>,
    /// URL bertanda tangan per `media_id` yang dirujuk soal, opsi, pernyataan, menjodohkan, atau
    /// wacana; berlaku sampai `deadline` + 60 menit (BE §14).
    pub media: BTreeMap<String, String>,
}

impl PaperResponse {
    pub fn new(
        paper: ParticipantPaper,
        urls: &MediaUrls,
        tenant: TenantId,
        now: OffsetDateTime,
    ) -> Self {
        let expires_at = paper.deadline + PAPER_MEDIA_GRACE;
        let body = &paper.paper;
        let texts = body
            .questions
            .iter()
            .flat_map(|q| {
                std::iter::once(q.content.as_str())
                    .chain(q.options.iter().map(|o| o.content.as_str()))
                    .chain(q.statements.iter().map(|s| s.content.as_str()))
                    .chain(q.left.iter().map(|l| l.content.as_str()))
                    .chain(q.right.iter().map(String::as_str))
            })
            .chain(body.passages.iter().map(|p| p.content.as_str()));
        let media = texts
            .flat_map(media_refs)
            .map(|id| (id.to_string(), urls.sign(tenant, id, expires_at).url))
            .collect();
        Self {
            participant_id: paper.participant.to_string(),
            exam_id: paper.exam.to_string(),
            title: paper.title,
            started_at: timestamp(paper.started_at),
            deadline: timestamp(paper.deadline),
            server_now: timestamp(now),
            questions: paper
                .paper
                .questions
                .into_iter()
                .map(PaperQuestionResponse::from)
                .collect(),
            passages: paper
                .paper
                .passages
                .into_iter()
                .map(PaperPassageResponse::from)
                .collect(),
            media,
        }
    }
}

/// Laporan pelanggaran (Q-134).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct ViolationRequest {
    /// UUID buatan klien; laporan dengan ID yang sudah tercatat tidak dicatat ulang.
    pub client_event_id: String,
    /// `fullscreen_exit`, `tab_hidden` (termasuk minimize), atau `window_blur`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Waktu perangkat saat kejadian (RFC 3339), hanya informasi.
    #[schema(format = DateTime)]
    pub occurred_at: String,
}

impl ViolationRequest {
    pub fn report(&self) -> Result<Report<ViolationKind>, AppError> {
        report(
            &self.client_event_id,
            &self.kind,
            &self.occurred_at,
            |kind| ViolationKind::parse(kind).ok(),
        )
    }
}

/// Laporan indikasi fokus (Q-134).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct IndicatorRequest {
    /// UUID buatan klien; laporan dengan ID yang sudah tercatat tidak dicatat ulang.
    pub client_event_id: String,
    /// `focus_api_spoofed`, `focus_lost_without_blur`, atau `render_stalled`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Waktu perangkat saat kejadian (RFC 3339), hanya informasi.
    #[schema(format = DateTime)]
    pub occurred_at: String,
}

impl IndicatorRequest {
    pub fn report(&self) -> Result<Report<IndicatorKind>, AppError> {
        report(
            &self.client_event_id,
            &self.kind,
            &self.occurred_at,
            |kind| IndicatorKind::parse(kind).ok(),
        )
    }
}

/// Laporan tervalidasi; field kosong `required`, yang tidak terbaca `invalid`.
fn report<K>(
    client_event_id: &str,
    kind: &str,
    occurred_at: &str,
    parse: impl Fn(&str) -> Option<K>,
) -> Result<Report<K>, AppError> {
    let mut fields = Vec::new();
    let id = checked(
        &mut fields,
        "client_event_id",
        client_event_id,
        Uuid::parse_str(client_event_id.trim()).ok(),
    );
    let kind = checked(&mut fields, "type", kind, parse(kind.trim()));
    let at = checked(
        &mut fields,
        "occurred_at",
        occurred_at,
        OffsetDateTime::parse(occurred_at.trim(), &Rfc3339).ok(),
    );
    match (id, kind, at) {
        (Some(client_event_id), Some(kind), Some(occurred_at)) => Ok(Report {
            client_event_id,
            kind,
            occurred_at,
        }),
        _ => Err(AppError::validation(fields)),
    }
}

/// `value` hasil membaca `text`; bila `None`, galat field dicatat.
fn checked<T>(
    fields: &mut Vec<FieldError>,
    field: &str,
    text: &str,
    value: Option<T>,
) -> Option<T> {
    if value.is_none() {
        let code = if text.trim().is_empty() {
            "required"
        } else {
            "invalid"
        };
        fields.push(FieldError {
            field: field.to_owned(),
            code: code.to_owned(),
        });
    }
    value
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ViolationResponse {
    /// `false` bila `client_event_id` sudah tercatat; tidak ada yang berubah.
    pub recorded: bool,
    /// Pelanggaran sejak blokir terakhir dibuka.
    pub strikes: i64,
    /// Batas strike sekolah.
    pub strike_limit: i64,
    /// Status peserta sesudahnya; `diblokir` bila strike mencapai batas.
    pub status: String,
}

impl From<ViolationReceipt> for ViolationResponse {
    fn from(receipt: ViolationReceipt) -> Self {
        Self {
            recorded: receipt.recorded,
            strikes: receipt.strikes,
            strike_limit: receipt.strike_limit,
            status: receipt.status.as_str().to_owned(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IndicatorResponse {
    /// `false` bila `client_event_id` sudah tercatat atau sudah 100 indikasi; tidak ada yang
    /// berubah.
    pub recorded: bool,
    /// Indikasi tersimpan peserta.
    pub count: i64,
}

impl From<IndicatorReceipt> for IndicatorResponse {
    fn from(receipt: IndicatorReceipt) -> Self {
        Self {
            recorded: receipt.recorded,
            count: receipt.count,
        }
    }
}
