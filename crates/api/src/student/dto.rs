//! DTO rute siswa `/student/*` (BE §6.4). Modul ini tidak mengimpor tipe soal admin, agar kunci
//! jawaban tidak mungkin terbawa. Token ujian hanya ada di daftar ujian, dan hanya bila
//! `hide_token` mati (PRD EXM-03); halaman konfirmasi tidak pernah menerimanya. Paper (Q-132 opsi
//! a, SEC-001) tidak punya field kunci: tanpa `is_correct`, `is_true`, pasangan kiri–kanan,
//! pembahasan, dan bobot; sisi kanan menjodohkan dirujuk indeksnya, bukan ID pasangan.

use std::collections::BTreeMap;

use application::media_url::MediaUrls;
use application::ports::participants::Report;
use application::ports::student_exams::{
    AnswerDraft, AnswerResult, PaperPart, PaperPassage, PaperQuestion, PendingWarning, SavedAnswer,
};
use application::student_exams::{
    ExamState, IndicatorReceipt, ListedExam, ParticipantPaper, SavedVersion, Started, Submitted,
    ViolationReceipt, exam_time,
};
use domain::answer::{AnswerValue, MAX_SYNC_ANSWERS};
use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::media::MediaAssetId;
use domain::participant::{PAPER_MEDIA_GRACE, ParticipantStatus};
use domain::question_bank::{QuestionId, QuestionType, media_refs};
use domain::tenant::TenantId;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use shared::error::{AppError, ErrorCode, FieldError};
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
    /// Akhir jendela sesi siswa, termasuk tambahan waktunya.
    #[schema(format = DateTime)]
    pub ends_at: String,
    /// Status peserta: `terjadwal`, `berlangsung`, `diblokir`, atau `selesai`.
    pub status: String,
    /// 6 digit angka bila *Tampil Token* menyala (`hide_token` mati); selain itu `null`.
    pub token: Option<String>,
    /// Nilai akhir 0–100 tanpa pembulatan bila `selesai` dan *Tampil Nilai* aktif; selain itu
    /// `null`. Uraian bernilai 0 sampai dikoreksi.
    pub final_score: Option<f64>,
}

impl From<ListedExam> for StudentExamResponse {
    fn from(listed: ListedExam) -> Self {
        let exam = listed.exam;
        let ends_at = exam_time(&exam).window_ends_at();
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
            ends_at: timestamp(ends_at),
            status: exam.status.as_str().to_owned(),
            token: listed.token.map(|token| token.as_str().to_owned()),
            final_score: listed.final_score,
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
#[derive(Serialize, ToSchema)]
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
    /// Jawaban tersimpan urut nomor soal, selama `berlangsung` atau `diblokir`; selain itu kosong.
    pub answers: Vec<SavedAnswerResponse>,
    /// Teguran pengawas yang belum dikonfirmasi, terlama lebih dulu, selama `berlangsung` atau
    /// `diblokir`; selain itu kosong.
    pub warnings: Vec<PendingWarningResponse>,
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
            answers: state
                .answers
                .into_iter()
                .map(SavedAnswerResponse::from)
                .collect(),
            warnings: state
                .warnings
                .into_iter()
                .map(PendingWarningResponse::from)
                .collect(),
            server_now: timestamp(now),
        }
    }
}

/// Teguran yang belum dikonfirmasi (STU-11; ADR-0028). `id` sama dengan di event
/// `proctor_warning`.
#[derive(Debug, Serialize, ToSchema)]
pub struct PendingWarningResponse {
    pub id: String,
    pub message: String,
    #[schema(format = DateTime)]
    pub sent_at: String,
}

impl From<PendingWarning> for PendingWarningResponse {
    fn from(warning: PendingWarning) -> Self {
        Self {
            id: warning.id.to_string(),
            message: warning.message,
            sent_at: timestamp(warning.sent_at),
        }
    }
}

/// `POST /student/exams/{id}/warnings/{wid}/ack`.
#[derive(Debug, Serialize, ToSchema)]
pub struct AcknowledgeWarningResponse {
    /// Waktu server saat *Saya Mengerti* pertama kali diterima.
    #[schema(format = DateTime)]
    pub acknowledged_at: String,
}

impl AcknowledgeWarningResponse {
    pub fn new(at: OffsetDateTime) -> Self {
        Self {
            acknowledged_at: timestamp(at),
        }
    }
}

/// Jawaban tersimpan. Tanpa `Debug`: isi jawaban tidak boleh masuk log.
#[derive(Serialize, ToSchema)]
pub struct SavedAnswerResponse {
    pub question_id: String,
    pub version: i64,
    /// Persis seperti dikirim; `null` bila dikosongkan.
    pub value: Value,
    /// Tanda ragu-ragu.
    pub doubtful: bool,
}

impl From<SavedAnswer> for SavedAnswerResponse {
    fn from(answer: SavedAnswer) -> Self {
        Self {
            question_id: answer.question.to_string(),
            version: answer.version,
            value: answer.value.0,
            doubtful: answer.doubtful,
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
    /// Versi jawaban tersimpan, 0 bila belum ada; klien melanjutkan penghitungnya dari sini.
    pub version: i64,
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
            version: question.version,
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

/// Siswa pemilik paper (STU-03; Q-149).
#[derive(Debug, Serialize, ToSchema)]
pub struct PaperStudentResponse {
    pub name: String,
    /// URL foto bertanda tangan, berlaku sampai `deadline` + 60 menit; `null` bila siswa belum
    /// punya foto.
    pub photo_url: Option<String>,
}

/// URL per `media_id` yang dirujuk soal dan wacana paper.
pub(crate) fn paper_media<'a>(
    questions: impl IntoIterator<Item = &'a PaperQuestion>,
    passages: &[PaperPassage],
    url: impl Fn(MediaAssetId) -> String,
) -> BTreeMap<String, String> {
    questions
        .into_iter()
        .flat_map(|q| {
            std::iter::once(q.content.as_str())
                .chain(q.options.iter().map(|o| o.content.as_str()))
                .chain(q.statements.iter().map(|s| s.content.as_str()))
                .chain(q.left.iter().map(|l| l.content.as_str()))
                .chain(q.right.iter().map(String::as_str))
        })
        .chain(passages.iter().map(|p| p.content.as_str()))
        .flat_map(media_refs)
        .map(|id| (id.to_string(), url(id)))
        .collect()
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
    pub student: PaperStudentResponse,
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
        let media = paper_media(&paper.paper.questions, &paper.paper.passages, |id| {
            urls.sign(tenant, id, expires_at).url
        });
        Self {
            participant_id: paper.participant.to_string(),
            exam_id: paper.exam.to_string(),
            title: paper.title,
            started_at: timestamp(paper.started_at),
            deadline: timestamp(paper.deadline),
            server_now: timestamp(now),
            student: PaperStudentResponse {
                name: paper.student_name,
                photo_url: paper
                    .student_photo
                    .map(|photo| urls.sign(tenant, photo, expires_at).url),
            },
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

/// Body `PUT /student/exams/{id}/answers/{qid}` (Q-145). Tanpa `Debug`: isi jawaban tidak boleh
/// masuk log.
#[derive(Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct SaveAnswerRequest {
    /// Penghitung klien per soal, mulai 1.
    #[schema(required, nullable = false, minimum = 1)]
    pub version: Option<i64>,
    /// Isi menurut tipe soal, dengan ID dan indeks dari paper; `null` mengosongkan jawaban.
    /// `multiple_choice`, `true_false`: ID opsi. `complex_multiple_choice`: larik ID opsi tanpa
    /// duplikat. `multiple_true_false`: objek ID pernyataan → boolean. `matching`: objek ID kiri →
    /// indeks kanan. `essay`: teks, maksimal 50.000 karakter.
    #[schema(required, value_type = Value)]
    #[serde(deserialize_with = "present")]
    pub value: Option<Value>,
    /// Tanda ragu-ragu.
    pub doubtful: bool,
}

/// Satu jawaban `POST /student/exams/{id}/answers/sync`; `version`, `value`, dan `doubtful` seperti
/// [`SaveAnswerRequest`].
#[derive(Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct SyncAnswerRequest {
    #[schema(required)]
    pub question_id: String,
    #[schema(required, nullable = false, minimum = 1)]
    pub version: Option<i64>,
    #[schema(required, value_type = Value)]
    #[serde(deserialize_with = "present")]
    pub value: Option<Value>,
    pub doubtful: bool,
}

/// Membedakan `value: null` (dikosongkan) dari `value` yang tidak dikirim (`None`).
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

/// ID soal dari klien; yang bukan UUID tidak pernah ada di paper.
fn question_id(text: &str) -> QuestionId {
    QuestionId::from_uuid(Uuid::parse_str(text).unwrap_or_default())
}

impl SaveAnswerRequest {
    /// Field yang tidak ada `required`; versi di bawah 1 `invalid`.
    pub fn draft(self, question: &str) -> Result<AnswerDraft, AppError> {
        let version = match self.version {
            Some(version) if version >= 1 => Ok(version),
            Some(_) => Err("invalid"),
            None => Err("required"),
        };
        match (version, self.value) {
            (Ok(version), Some(value)) => Ok(AnswerDraft {
                question: question_id(question),
                version,
                value: AnswerValue(value),
                doubtful: self.doubtful,
            }),
            (version, value) => {
                let mut fields = Vec::new();
                let mut push = |field: &str, code: &str| {
                    fields.push(FieldError {
                        field: field.to_owned(),
                        code: code.to_owned(),
                    });
                };
                if let Err(code) = version {
                    push("version", code);
                }
                if value.is_none() {
                    push("value", "required");
                }
                Err(AppError::validation(fields))
            }
        }
    }
}

/// Body `POST /student/exams/{id}/answers/sync`. Setiap item dibaca sendiri, sehingga satu item yang
/// rusak tidak menolak seluruh kiriman (Q-145).
#[derive(Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct SyncAnswersRequest {
    /// 1 sampai 200 jawaban.
    #[schema(required, value_type = Vec<SyncAnswerRequest>, min_items = 1, max_items = 200)]
    pub answers: Vec<Value>,
}

impl SyncAnswersRequest {
    /// ID soal seperti dikirim dan jawabannya; `None` bila item tidak terbaca.
    pub fn items(self) -> Result<Vec<(String, Option<AnswerDraft>)>, AppError> {
        let code = match self.answers.len() {
            0 => "required",
            1..=MAX_SYNC_ANSWERS => {
                return Ok(self.answers.into_iter().map(sync_item).collect());
            }
            _ => "invalid",
        };
        Err(AppError::validation(vec![FieldError {
            field: "answers".to_owned(),
            code: code.to_owned(),
        }]))
    }
}

fn sync_item(item: Value) -> (String, Option<AnswerDraft>) {
    let question = item["question_id"].as_str().unwrap_or_default().to_owned();
    let draft = serde_json::from_value::<SyncAnswerRequest>(item)
        .ok()
        .and_then(|item| {
            let answer = SaveAnswerRequest {
                version: item.version,
                value: item.value,
                doubtful: item.doubtful,
            };
            answer.draft(&item.question_id).ok()
        });
    (question, draft)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaveAnswerResponse {
    /// `false` bila versi tersimpan sama atau lebih baru (`stale_write`); tidak ada yang berubah.
    pub applied: bool,
    /// Versi yang kini tersimpan di server.
    pub version: i64,
}

impl From<SavedVersion> for SaveAnswerResponse {
    fn from(saved: SavedVersion) -> Self {
        Self {
            applied: saved.applied,
            version: saved.version,
        }
    }
}

/// Hasil satu jawaban sync.
#[derive(Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct SyncResultResponse {
    /// Seperti dikirim; kosong bila tidak ada atau bukan teks.
    pub question_id: String,
    /// `false` bila versi tersimpan sama atau lebih baru, atau bila `error` terisi.
    pub applied: bool,
    /// Versi yang kini tersimpan di server; `null` bila `error` terisi.
    pub version: Option<i64>,
    /// `not_found` (soal tidak ada di paper), `validation_failed`, atau `null`.
    pub error: Option<String>,
}

impl SyncResultResponse {
    fn new(question_id: String, result: AnswerResult) -> Self {
        let (applied, version, error) = match result {
            AnswerResult::Saved { applied, version } => (applied, Some(version), None),
            AnswerResult::UnknownQuestion => (false, None, Some(ErrorCode::NotFound)),
            AnswerResult::InvalidValue => (false, None, Some(ErrorCode::ValidationFailed)),
        };
        Self {
            question_id,
            applied,
            version,
            error: error.map(|code| code.as_str().to_owned()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SyncAnswersResponse {
    /// Satu hasil per jawaban, urut kiriman.
    pub results: Vec<SyncResultResponse>,
}

impl SyncAnswersResponse {
    /// `items` = ID soal dan apakah itemnya terbaca; `saved` = hasil item yang terbaca, urut kiriman.
    pub fn new(items: Vec<(String, bool)>, saved: Vec<AnswerResult>) -> Self {
        let mut saved = saved.into_iter();
        Self {
            results: items
                .into_iter()
                .map(|(question, readable)| {
                    let result = readable.then(|| saved.next()).flatten();
                    SyncResultResponse::new(question, result.unwrap_or(AnswerResult::InvalidValue))
                })
                .collect(),
        }
    }
}

/// `POST /student/exams/{id}/submit` (Q-146).
#[derive(Debug, Serialize, ToSchema)]
pub struct SubmitExamResponse {
    pub participant_id: String,
    /// Selalu `selesai`.
    pub status: String,
    /// Saat ujian dikumpulkan.
    #[schema(format = DateTime)]
    pub finished_at: String,
    /// Nilai akhir 0–100 tanpa pembulatan; `null` bila *Tampil Nilai* mati. Uraian bernilai 0 sampai
    /// dikoreksi.
    pub final_score: Option<f64>,
    /// Waktu server saat respons dibuat.
    #[schema(format = DateTime)]
    pub server_now: String,
}

impl SubmitExamResponse {
    pub fn new(submitted: Submitted, now: OffsetDateTime) -> Self {
        Self {
            participant_id: submitted.participant.to_string(),
            status: ParticipantStatus::Selesai.as_str().to_owned(),
            finished_at: timestamp(submitted.finished_at),
            final_score: submitted.final_score,
            server_now: timestamp(now),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SOAL: &str = "0193a000-0000-7000-8000-000000000001";

    fn put(body: Value) -> Result<AnswerDraft, AppError> {
        serde_json::from_value::<SaveAnswerRequest>(body)
            .expect("terbaca")
            .draft(SOAL)
    }

    fn fields(err: AppError) -> Vec<(String, String)> {
        let AppError::Validation { fields, .. } = err else {
            panic!("422: {err:?}");
        };
        fields.into_iter().map(|f| (f.field, f.code)).collect()
    }

    #[test]
    fn value_null_mengosongkan_sedangkan_value_yang_hilang_ditolak() {
        let draft = put(json!({ "version": 3, "value": null })).expect("dikosongkan");
        assert_eq!(draft.value, AnswerValue(Value::Null));
        assert_eq!((draft.version, draft.doubtful), (3, false));
        assert_eq!(
            fields(put(json!({ "version": 0 })).expect_err("tanpa value")),
            [
                ("version".to_owned(), "invalid".to_owned()),
                ("value".to_owned(), "required".to_owned()),
            ]
        );
        assert_eq!(
            fields(put(json!({ "value": "a" })).expect_err("tanpa versi")),
            [("version".to_owned(), "required".to_owned())]
        );
    }

    fn sync(answers: Value) -> Result<Vec<(String, Option<AnswerDraft>)>, AppError> {
        serde_json::from_value::<SyncAnswersRequest>(json!({ "answers": answers }))
            .expect("terbaca")
            .items()
    }

    #[test]
    fn sync_menerima_1_sampai_200_item() {
        let item = json!({ "question_id": SOAL, "version": 1, "value": "a" });
        assert_eq!(sync(json!(vec![&item; 200])).expect("200").len(), 200);
        for (count, code) in [(0, "required"), (201, "invalid")] {
            let err = sync(json!(vec![&item; count])).expect_err("batas");
            assert_eq!(fields(err), [("answers".to_owned(), code.to_owned())]);
        }
    }

    #[test]
    fn item_sync_yang_rusak_tidak_menolak_item_lain() {
        let items = sync(json!([
            { "question_id": "lama", "version": "satu", "value": "a" },
            { "question_id": SOAL, "version": 2, "value": "a", "doubtful": true },
            7,
            { "question_id": "bukan-uuid", "version": 1, "value": null },
        ]))
        .expect("kiriman");
        assert_eq!(
            items
                .iter()
                .map(|(id, draft)| (id.as_str(), draft.is_some()))
                .collect::<Vec<_>>(),
            [
                ("lama", false),
                (SOAL, true),
                ("", false),
                ("bukan-uuid", true)
            ]
        );
        let readable = items.into_iter().map(|(id, d)| (id, d.is_some())).collect();
        let response = SyncAnswersResponse::new(
            readable,
            vec![
                AnswerResult::Saved {
                    applied: true,
                    version: 2,
                },
                AnswerResult::UnknownQuestion,
            ],
        );
        let result = |id: &str, applied, version, error: Option<&str>| SyncResultResponse {
            question_id: id.to_owned(),
            applied,
            version,
            error: error.map(str::to_owned),
        };
        assert_eq!(
            response.results,
            [
                result("lama", false, None, Some("validation_failed")),
                result(SOAL, true, Some(2), None),
                result("", false, None, Some("validation_failed")),
                result("bukan-uuid", false, None, Some("not_found")),
            ]
        );
    }
}
