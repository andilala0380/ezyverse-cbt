//! Peserta ujian dan perpindahan statusnya (PRD EXM-11; BE §13.5; Q-130 opsi a). Implementasi di
//! `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::exam::ExamId;
use domain::exam_time::ExamTime;
use domain::identity::UserId;
use domain::participant::{ParticipantActor, ParticipantEvent, ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use time::OffsetDateTime;
use uuid::Uuid;

use super::job_runs::IdempotentRequest;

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

/// Ujian yang sudah dikumpulkan dan dinilai.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Submission {
    pub finished_at: OffsetDateTime,
    /// 0–100 tanpa pembulatan.
    pub final_score: f64,
}

/// Hasil [`ParticipantStore::submit`] (Q-146).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SubmitOutcome {
    /// `berlangsung` → `selesai` dengan jejak dan nilainya.
    Submitted(Submission),
    /// Kunci idempoten sudah dipakai untuk peserta ini; isinya hasil pertama, dan tidak ada yang
    /// berubah, juga bila ujian sudah dibuka kembali.
    Replayed(Submission),
    /// Kunci idempoten sudah dipakai request lain.
    KeyConflict,
    /// Peserta tidak `berlangsung`; tidak ada yang berubah.
    Invalid { from: ParticipantStatus },
    /// Di luar batas submit (EXM-10); tidak ada yang berubah.
    TimeOver,
    /// Peserta tidak ada di tenant ini.
    NotFound,
}

/// Laporan klien anti-cheat (Q-134): ID idempotensi, jenis, dan waktu perangkat (informasi saja).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report<K> {
    pub client_event_id: Uuid,
    pub kind: K,
    pub occurred_at: OffsetDateTime,
}

/// Hasil [`ParticipantStore::record_violation`] (Q-134).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViolationOutcome {
    /// `recorded` false: `client_event_id` sudah tercatat, tidak ada yang berubah. `status`
    /// sesudahnya; `diblokir` dengan `recorded` true berarti laporan ini memblokir peserta.
    Done {
        recorded: bool,
        strikes: i64,
        strike_limit: i64,
        status: ParticipantStatus,
    },
    /// Peserta tidak `berlangsung`; tidak ada yang berubah.
    Invalid { from: ParticipantStatus },
    /// Peserta tidak ada di tenant ini.
    NotFound,
}

/// Hasil [`ParticipantStore::record_indicator`] (Q-134).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndicatorOutcome {
    /// `recorded` false: `client_event_id` sudah tercatat atau batas
    /// [`domain::anticheat::FOCUS_INDICATOR_LIMIT`] tercapai; tidak ada yang berubah.
    Done { recorded: bool, count: i64 },
    /// Peserta tidak `berlangsung`; tidak ada yang berubah.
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
    /// mencatat jejak dengan pelakunya. Masuk `selesai` juga menilai jawaban tersimpan
    /// (`domain::scoring`); kegagalan menilai membatalkan perpindahan (RES-02).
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

    /// Siswa mengumpulkan ujian pada waktu server `now` (Q-146), dalam satu transaksi yang mengunci
    /// baris peserta: kunci idempoten `request` diperiksa lebih dulu, lalu status, lalu batas
    /// submit `time`; sesudah itu berpindah `submit` dan dinilai seperti [`Self::transition`],
    /// dengan `request.user` sebagai pelaku.
    fn submit(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        time: ExamTime,
        now: OffsetDateTime,
        request: &IdempotentRequest,
    ) -> impl Future<Output = Result<SubmitOutcome, ParticipantPortError>> + Send;

    /// Pelanggaran dalam satu transaksi yang mengunci baris peserta (Q-134): `client_event_id`
    /// yang sudah ada tidak dicatat ulang; selain itu peserta harus `berlangsung`. Strike =
    /// pelanggaran sejak `strike_reset_at`; mencapai `tenant_settings.strike_limit` memindahkan
    /// peserta `block` oleh sistem seperti [`Self::transition`].
    fn record_violation(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        report: Report<ViolationKind>,
    ) -> impl Future<Output = Result<ViolationOutcome, ParticipantPortError>> + Send;

    /// Indikasi fokus dengan kunci dan idempotensi yang sama; bukan strike, dan tidak dicatat
    /// lagi setelah [`domain::anticheat::FOCUS_INDICATOR_LIMIT`] per peserta.
    fn record_indicator(
        &self,
        tenant: TenantId,
        participant: ParticipantId,
        report: Report<IndicatorKind>,
    ) -> impl Future<Output = Result<IndicatorOutcome, ParticipantPortError>> + Send;
}
