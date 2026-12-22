//! Ujian milik siswa dan batas percobaan token (PRD STU-01, 04, EXM-03, 04; BE §8.5, §13.1;
//! Q-131 opsi a). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;
use std::time::Duration;

use domain::exam::{ExamId, ExamToken};
use domain::identity::UserId;
use domain::master::SubjectId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use time::OffsetDateTime;

use super::identity::PortError;

/// Galat adapter ujian siswa; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter ujian siswa")]
pub struct StudentExamPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl StudentExamPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu ujian tempat siswa menjadi peserta (Q-131): akun aktif, kelasnya terdaftar di ujian,
/// agamanya memenuhi filter, dan sesinya dijadwalkan; ujian belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudentExam {
    pub id: ExamId,
    pub student: StudentId,
    pub title: String,
    pub subject_id: SubjectId,
    pub subject_name: String,
    pub exam_type_name: String,
    pub duration_minutes: i32,
    /// Soal ujian yang belum dihapus.
    pub question_count: u32,
    pub religion_filter: Option<String>,
    pub session_slot_name: String,
    /// Jendela sesi siswa.
    pub starts_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
    /// Status `exam_participants`; `terjadwal` bila barisnya belum ada.
    pub status: ParticipantStatus,
    pub hide_token: bool,
    pub token: ExamToken,
    /// Pembuat ujian (atribut Cedar `owner`).
    pub created_by: UserId,
}

pub trait StudentExamStore: Send + Sync {
    /// Semua ujian tempat siswa milik `user` menjadi peserta, urut `starts_at` lalu judul.
    fn list(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<Vec<StudentExam>, StudentExamPortError>> + Send;

    /// Ujian `exam` bila siswa milik `user` pesertanya; selain itu `None`.
    fn find(
        &self,
        tenant: TenantId,
        user: UserId,
        exam: ExamId,
    ) -> impl Future<Output = Result<Option<StudentExam>, StudentExamPortError>> + Send;
}

/// Penghitung token salah per peserta `t:{tid}:rl:token:{participant}` (BE §8.5, EXM-04). Tanpa
/// cadangan: bila Dragonfly gagal, pemanggil menolak mulai (gagal tertutup, Q-131).
pub trait TokenAttempts: Send + Sync {
    /// Sisa lama blokir bila sudah [`domain::exam::TOKEN_MAX_FAILURES`] kali salah.
    fn locked_for(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Option<Duration>, PortError>> + Send;

    /// Satu token salah; kegagalan pertama membuka jendela [`domain::exam::TOKEN_LOCK`], dan
    /// kegagalan ke-[`domain::exam::TOKEN_MAX_FAILURES`] memblokir selama itu.
    fn record_failure(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    /// Token benar: penghitung dihapus.
    fn clear(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
}
