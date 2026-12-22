//! Peserta ujian dan perpindahan statusnya (PRD EXM-11; BE §13.5; Q-130 opsi a). Implementasi di
//! `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::exam::ExamId;
use domain::identity::UserId;
use domain::participant::{ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use time::OffsetDateTime;

/// Galat adapter peserta; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter peserta")]
pub struct ParticipantPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl ParticipantPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Hasil [`ParticipantStore::transition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionOutcome {
    /// Status berpindah dan jejaknya tercatat.
    Changed {
        from: ParticipantStatus,
        to: ParticipantStatus,
    },
    /// Perpindahan tidak ada di diagram EXM-11; tidak ada yang berubah.
    Invalid { from: ParticipantStatus },
    /// Peserta tidak ada di tenant ini.
    NotFound,
}

/// Hasil [`ParticipantStore::start`] (Q-131).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartOutcome {
    /// `terjadwal` → `berlangsung` dengan jejaknya; urutan soal dibuat bila belum ada.
    Started { started_at: OffsetDateTime },
    /// Sudah `berlangsung`; tidak ada yang berubah.
    Resumed { started_at: OffsetDateTime },
    /// `diblokir` atau `selesai`; tidak ada yang berubah.
    Invalid { from: ParticipantStatus },
    /// Peserta tidak ada di tenant ini.
    NotFound,
}

pub trait ParticipantStore: Send + Sync {
    /// Baris peserta `student` di ujian `exam`, dibuat berstatus `terjadwal` bila belum ada
    /// (idempoten, Q-130). `None` bila ujian atau siswa tidak ada atau sudah dihapus. Kelayakan
    /// peserta (kelas, agama) diperiksa pemanggil.
    fn ensure(
        &self,
        tenant: TenantId,
        exam: ExamId,
        student: StudentId,
    ) -> impl Future<Output = Result<Option<ParticipantId>, ParticipantPortError>> + Send;

    /// Menerapkan `event` dalam satu transaksi: mengunci baris peserta, memeriksa diagram EXM-11,
    /// memperbarui status beserta `started_at` (diisi `start` pertama), `finished_at` (diisi saat
    /// masuk `selesai`, dikosongkan `reopen`), dan `strike_reset_at` (diisi `unblock`), lalu
    /// mencatat jejak dengan pelakunya.
    fn transition(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        event: ParticipantEvent,
        actor: ParticipantActor,
    ) -> impl Future<Output = Result<TransitionOutcome, ParticipantPortError>> + Send;

    /// Siswa `actor` menekan Mulai (`domain::participant::begin`), dalam satu transaksi yang
    /// mengunci baris peserta: `terjadwal` berpindah `start` seperti [`Self::transition`], lalu
    /// urutan soal dan opsi dibuat dari `exam_questions` dengan CSPRNG bila belum ada (sekali per
    /// peserta, tidak dibuat ulang setelah Keluarkan atau Buka Kembali).
    fn start(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        actor: UserId,
    ) -> impl Future<Output = Result<StartOutcome, ParticipantPortError>> + Send;
}
