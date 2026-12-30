//! Peserta yang waktunya habis tanpa mengumpulkan (PRD PRC-10; BE §12, §13.2). Implementasi di
//! `infrastructure`.

use std::future::Future;

use domain::exam::ExamId;
use domain::identity::UserId;
use domain::participant::ParticipantId;
use domain::student::StudentId;
use domain::tenant::TenantId;

use super::identity::PortError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpiredParticipant {
    pub participant: ParticipantId,
    pub student: StudentId,
    pub user: UserId,
}

/// Ujian yang punya peserta lewat waktu; `participants` tidak pernah kosong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpiredExam {
    pub exam: ExamId,
    pub title: String,
    pub participants: Vec<ExpiredParticipant>,
}

pub trait ExpiredExams: Send + Sync {
    /// Semua tenant yang belum dihentikan. Yang ditangguhkan termasuk: ujian yang sedang berjalan
    /// tetap diselesaikan (PRD 4.4 butir 4).
    fn tenants(&self) -> impl Future<Output = Result<Vec<TenantId>, PortError>> + Send;

    /// Peserta `berlangsung` atau `diblokir` yang [`domain::exam_time::ExamTime::auto_submit_due`].
    /// Kosong bila tenant tidak menyalakan `auto_submit_expired`.
    fn expired(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<ExpiredExam>, PortError>> + Send;

    /// [`Self::expired`] tanpa melihat `auto_submit_expired`: yang dikumpulkan pada putaran pertama
    /// bila setelan itu dinyalakan sekarang (PRC-11).
    fn preview(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<ExpiredExam>, PortError>> + Send;

    /// Mengumpulkan `participant` atas nama sistem dengan jawaban yang tersimpan. `false`, tanpa
    /// mengubah apa pun, bila ia sudah dikumpulkan, dikeluarkan, atau baru mendapat tambahan waktu.
    fn collect(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<bool, PortError>> + Send;
}
