//! Pemeriksaan *Sudah Masuk* (BE §11.7, §12; ADR-0024): peserta ujian aktif yang belum mulai, dan
//! siapa yang terakhir diumumkan masuk. Implementasi di `infrastructure`.

use std::future::Future;

use domain::exam::ExamId;
use domain::identity::UserId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;

use super::identity::PortError;

/// Peserta berstatus `terjadwal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingStudent {
    pub student: StudentId,
    pub user: UserId,
    /// `None` bila belum punya baris `exam_participants` (Q-130).
    pub participant: Option<ParticipantId>,
}

/// Satu ujian aktif. `waiting` kosong bila semua pesertanya sudah mulai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveExam {
    pub exam: ExamId,
    pub waiting: Vec<WaitingStudent>,
}

/// Peserta yang ternyata sudah tidak `terjadwal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartedStudent {
    pub student: StudentId,
    pub participant: ParticipantId,
    pub status: ParticipantStatus,
}

pub trait LoginRosters: Send + Sync {
    /// Semua tenant yang belum dihentikan.
    fn tenants(&self) -> impl Future<Output = Result<Vec<TenantId>, PortError>> + Send;

    /// Ujian yang aktif saat ini: jendela salah satu sesinya mulai paling lama
    /// [`domain::exam_time::MONITOR_LEAD`] lagi dan belum berakhir.
    fn active(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<ActiveExam>, PortError>> + Send;

    /// Di antara `students`, yang status tersimpannya di `exam` bukan `terjadwal`.
    fn started(
        &self,
        tenant: TenantId,
        exam: ExamId,
        students: &[StudentId],
    ) -> impl Future<Output = Result<Vec<StartedStudent>, PortError>> + Send;
}

pub trait LoginTracker: Send + Sync {
    /// `true` untuk satu pemanggil saja per tenant dan putaran.
    fn claim_round(
        &self,
        tenant: TenantId,
        round: i64,
    ) -> impl Future<Output = Result<bool, PortError>> + Send;

    /// Membandingkan presence `waiting` dengan yang terakhir diumumkan, menyimpan keadaan baru, dan
    /// mengembalikan siswa yang berubah: `true` bila kini masuk. Atomik di semua node, sehingga
    /// satu perubahan hanya dikembalikan sekali. Siswa di luar `waiting` dilupakan.
    fn changes(
        &self,
        tenant: TenantId,
        exam: ExamId,
        waiting: &[WaitingStudent],
    ) -> impl Future<Output = Result<Vec<(StudentId, bool)>, PortError>> + Send;
}
