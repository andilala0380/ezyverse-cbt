//! Tindakan pengawas pada peserta (PRD PRC-03..08, PRC-12; ADR-0028..0031). Implementasi di `infrastructure`.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::future::Future;

use domain::exam::ExamId;
use domain::identity::{SessionId, UserId};
use domain::participant::{BulkAction, BulkSkip, ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::warning::WarningId;
use shared::error::AppError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::job_runs::IdempotentRequest;
use super::participants::TransitionOutcome;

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
    pub student: StudentId,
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

/// Siapa yang mendapat tambahan waktu (Q-166).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionTarget {
    Participant(ParticipantId),
    /// Semua siswa di sesi yang sedang berjalan, juga yang belum mulai.
    RunningSessions,
}

/// Tambahan waktu yang sudah divalidasi. Pelakunya `IdempotentRequest::user`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewExtension {
    pub exam: ExamId,
    pub target: ExtensionTarget,
    pub minutes: i32,
    pub reason: Option<String>,
}

/// Peserta yang tersentuh; siswa yang belum punya baris peserta tidak tercantum.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extended {
    pub processed: Vec<ParticipantId>,
    /// Sudah `selesai`.
    pub finished: Vec<ParticipantId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtendOutcome {
    Extended(Extended),
    /// Kunci dan isi yang sama: hasil pertama, tanpa perubahan.
    Replayed(Extended),
    /// Kunci sudah dipakai untuk isi lain.
    KeyConflict,
    /// Peserta sudah `selesai`.
    Invalid {
        from: ParticipantStatus,
    },
    /// Tidak ada sesi yang sedang berjalan.
    NotOpen,
    /// Peserta tidak ada di ujian ini.
    NotFound,
}

/// *Buka Kembali* yang sudah divalidasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reopening {
    pub exam: ExamId,
    pub participant: ParticipantId,
    /// Tambahan waktu; boleh 0.
    pub minutes: i32,
    pub by: UserId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReopenOutcome {
    Reopened,
    /// Belum `selesai`.
    Invalid {
        from: ParticipantStatus,
    },
    /// Sisa waktu tidak cukup ([`domain::exam_time::ExamTime::minutes_to_reopen`]).
    NoTimeLeft {
        needed_minutes: i64,
    },
    /// Siswanya tidak punya jendela sesi di ujian ini.
    NotOpen,
    /// Peserta tidak ada di ujian ini.
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KickOutcome {
    /// Sesi yang ikut dicabut.
    Kicked(Vec<SessionId>),
    /// Tidak `berlangsung` atau `diblokir`.
    Invalid { from: ParticipantStatus },
    /// Peserta tidak ada di ujian ini.
    NotFound,
}

/// Tindakan massal yang sudah divalidasi dan diperiksa izinnya. Pelakunya `IdempotentRequest::user`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkRequest {
    pub exam: ExamId,
    pub action: BulkAction,
    /// Yang boleh ditindak, tanpa ganda.
    pub participants: Vec<ParticipantId>,
    /// Yang sudah dilewati sebelum dijalankan; ikut dalam hasil.
    pub skipped: Vec<(ParticipantId, BulkSkip)>,
}

/// Hasil tindakan massal, masing-masing urut ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulkDone {
    pub processed: Vec<ParticipantId>,
    pub skipped: Vec<(ParticipantId, BulkSkip)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulkOutcome {
    Done(BulkDone),
    /// Kunci dan isi yang sama: hasil pertama, tanpa perubahan.
    Replayed(BulkDone),
    /// Kunci sudah dipakai untuk isi lain.
    KeyConflict,
}

/// Sisi Dragonfly dari sesi siswa yang dicabut [`ProctorStore::kick`].
pub trait KickedSessions: Send + Sync {
    /// Melepas perangkat aktif `user`, agar ia dapat masuk lagi di perangkat mana pun.
    fn release(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Menolak access token `sessions` dan mengirim `force_logout`-nya; jawaban terakhir masih
    /// diterima (ADR-0016).
    fn ended(
        &self,
        tenant: TenantId,
        user: UserId,
        sessions: &[SessionId],
    ) -> impl Future<Output = ()> + Send;
}

pub trait ProctorStore: Send + Sync {
    /// Yang bukan peserta `exam` tidak ada di hasilnya.
    fn participants(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participants: &[ParticipantId],
    ) -> impl Future<Output = Result<HashMap<ParticipantId, ProctoredParticipant>, ProctorPortError>>
    + Send;

    /// Mencatat teguran dalam satu transaksi yang mengunci baris peserta, sehingga statusnya tidak
    /// berubah di antara pemeriksaan dan pencatatan.
    fn warn(
        &self,
        tenant: TenantId,
        warning: &NewWarning,
    ) -> impl Future<Output = Result<WarnOutcome, ProctorPortError>> + Send;

    /// Mencatat tambahan waktu dan kunci idempotennya dalam satu transaksi. *Sedang berjalan* =
    /// sudah dibuka dan submitnya masih diterima, menurut jam database.
    fn extend(
        &self,
        tenant: TenantId,
        extension: &NewExtension,
        request: &IdempotentRequest,
    ) -> impl Future<Output = Result<ExtendOutcome, ProctorPortError>> + Send;

    /// `diblokir` → `berlangsung` oleh `by`; strike dihitung ulang dari 0.
    fn unblock(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
        by: UserId,
    ) -> impl Future<Output = Result<TransitionOutcome, ProctorPortError>> + Send;

    /// `selesai` → `berlangsung` beserta tambahan waktunya dalam satu transaksi; strike dihitung
    /// ulang dari 0. Sisa waktu diperiksa menurut jam database.
    fn reopen(
        &self,
        tenant: TenantId,
        reopening: &Reopening,
    ) -> impl Future<Output = Result<ReopenOutcome, ProctorPortError>> + Send;

    /// `berlangsung` atau `diblokir` → `selesai` oleh `by`, dinilai dari jawaban tersimpan seperti
    /// submit.
    fn force_submit(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
        by: UserId,
    ) -> impl Future<Output = Result<TransitionOutcome, ProctorPortError>> + Send;

    /// [`Self::unblock`] atau [`Self::force_submit`] untuk banyak peserta beserta kunci idempotennya
    /// dalam satu transaksi. Galat pada satu peserta hanya membatalkan peserta itu
    /// ([`BulkSkip::Failed`]).
    fn bulk(
        &self,
        tenant: TenantId,
        bulk: &BulkRequest,
        request: &IdempotentRequest,
    ) -> impl Future<Output = Result<BulkOutcome, ProctorPortError>> + Send;

    /// `berlangsung` atau `diblokir` → `terjadwal` oleh `by`, bersama pencabutan semua sesi akun
    /// siswanya. `release` dijalankan sebelum commit; kegagalannya membatalkan semuanya.
    fn kick<F, Fut>(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: ParticipantId,
        by: UserId,
        release: F,
    ) -> impl Future<Output = Result<KickOutcome, AppError>> + Send
    where
        F: FnOnce(UserId) -> Fut + Send,
        Fut: Future<Output = Result<(), AppError>> + Send;
}
