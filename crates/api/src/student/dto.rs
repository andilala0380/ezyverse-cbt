//! DTO rute siswa `/student/*` (BE §6.4). Modul ini tidak mengimpor tipe soal admin, agar kunci
//! jawaban tidak mungkin terbawa. Token ujian hanya ada di daftar ujian, dan hanya bila
//! `hide_token` mati (PRD EXM-03); halaman konfirmasi tidak pernah menerimanya.

use application::student_exams::{ListedExam, Started};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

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
