//! Tindakan pengawas pada seorang peserta (PRD PRC-03, PRC-12; Q-165 opsi a, ADR-0028).
//! Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::exam::ExamId;
use domain::identity::UserId;
use domain::participant::{ParticipantId, ParticipantStatus};
use domain::tenant::TenantId;
use domain::warning::WarningId;
use time::OffsetDateTime;
use uuid::Uuid;

/// Galat adapter; isinya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("tindakan pengawas gagal")]
pub struct ProctorPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl ProctorPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Peserta yang ditindak: akunnya dan cakupan penugasan pengawasnya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProctoredParticipant {
    pub user: UserId,
    pub session_slot: Option<Uuid>,
    pub room: Option<Uuid>,
    pub class: Uuid,
}

/// Teguran yang sudah divalidasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWarning {
    pub exam: ExamId,
    pub participant: ParticipantId,
    pub message: String,
    pub by: UserId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SentWarning {
    pub id: WarningId,
    /// Waktu server.
    pub sent_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarnOutcome {
    Sent(SentWarning),
    /// Peserta tidak dapat ditegur ([`domain::warning::can_be_warned`]); tidak ada yang tercatat.
    Invalid {
        from: ParticipantStatus,
    },
    /// Peserta tidak ada di ujian ini.
    NotFound,
}

pub trait ProctorStore: Send + Sync {
    /// `None` bila `participant` bukan peserta `exam`.
    fn participant(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
    ) -> impl Future<Output = Result<Option<ProctoredParticipant>, ProctorPortError>> + Send;

    /// Mencatat teguran dalam satu transaksi yang mengunci baris peserta, sehingga statusnya tidak
    /// berubah di antara pemeriksaan dan pencatatan.
    fn warn(
        &self,
        tenant: TenantId,
        warning: &NewWarning,
    ) -> impl Future<Output = Result<WarnOutcome, ProctorPortError>> + Send;
}
