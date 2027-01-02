//! Password Kartu Login baru (PRD AUTH-10; Q-182). Implementasi di `infrastructure`.

use std::collections::HashMap;
use std::future::Future;

use domain::identity::{SessionId, UserId};
use domain::master::ClassId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use shared::error::AppError;

use crate::ports::audit::AuditEntry;
use crate::ports::job_runs::IdempotentRequest;
use crate::ports::students::{SealedCredentials, StudentPortError};

/// Pemilik Kartu Login yang belum dihapus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardHolder {
    pub user: UserId,
    pub class: ClassId,
}

/// Alasan siswa yang dipilih tidak mendapat password baru.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetSkip {
    /// Tidak ada di tenant ini atau sudah dihapus.
    NotFound,
    /// Di luar hak pelaku, misalnya kelas di luar cakupannya.
    Forbidden,
}

impl ResetSkip {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Forbidden => "forbidden",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::NotFound, Self::Forbidden]
            .into_iter()
            .find(|reason| reason.as_str() == text)
    }
}

/// Hasil yang juga disimpan untuk kiriman ulang; semuanya urut ID. Tidak memuat password.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResetDone {
    pub processed: Vec<StudentId>,
    pub skipped: Vec<(StudentId, ResetSkip)>,
    /// Bagian dari `processed` yang sesinya dibiarkan karena sedang ujian.
    pub sessions_kept: Vec<StudentId>,
}

/// Password baru seorang siswa beserta entri auditnya.
#[derive(Debug, Clone)]
pub struct NewCredentials {
    pub student: StudentId,
    pub sealed: SealedCredentials,
    pub audit: AuditEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResetOutcome {
    Done {
        done: ResetDone,
        /// Sesi yang dicabut, per akun.
        ended: Vec<(UserId, Vec<SessionId>)>,
    },
    /// Kiriman ulang; tidak ada yang berubah.
    Replayed(ResetDone),
    /// Kunci sudah dipakai untuk isi lain.
    KeyConflict,
}

/// Membuat password Kartu Login untuk banyak siswa sekaligus.
pub trait CardIssuer: Send + Sync {
    /// Password acak (Q-114) tiap siswa, hanya sebagai hash dan ciphertext. Urutan bebas.
    fn issue(
        &self,
        tenant: TenantId,
        students: &[StudentId],
    ) -> impl Future<Output = Result<Vec<(StudentId, SealedCredentials)>, StudentPortError>> + Send;
}

pub trait StudentCredentialStore: Send + Sync {
    /// Siswa di antara `ids` yang ada di tenant dan belum dihapus.
    fn find(
        &self,
        tenant: TenantId,
        ids: &[StudentId],
    ) -> impl Future<Output = Result<HashMap<StudentId, CardHolder>, StudentPortError>> + Send;

    /// Jawaban kiriman sebelumnya dengan kunci yang sama; `None` bila kuncinya belum dipakai.
    fn replay(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
    ) -> impl Future<Output = Result<Option<ResetOutcome>, StudentPortError>> + Send;

    /// Dalam satu transaksi: mengganti password `new`, mencabut sesi siswa yang tidak sedang ujian
    /// (AUTH-04) dan melepas perangkatnya, menulis auditnya, lalu mencatat hasil beserta `skipped`
    /// untuk `request`. `release` dijalankan per akun yang sesinya dicabut, di bawah kunci baris
    /// yang sama dengan login; kegagalannya membatalkan semuanya. Siswa yang dihapus di antaranya
    /// dilewati sebagai [`ResetSkip::NotFound`].
    fn reset<F, Fut>(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
        new: &[NewCredentials],
        skipped: &[(StudentId, ResetSkip)],
        release: F,
    ) -> impl Future<Output = Result<ResetOutcome, AppError>> + Send
    where
        F: Fn(UserId) -> Fut + Send + Sync,
        Fut: Future<Output = Result<(), AppError>> + Send;
}
