//! Password Kartu Login: membuat yang baru (PRD AUTH-10; Q-182) dan membuka yang tersimpan (ADM-01;
//! Q-183). Implementasi di `infrastructure`.

use std::collections::HashMap;
use std::future::Future;

use domain::identity::{SessionId, UserId};
use domain::master::ClassId;
use domain::student::{CardPassword, StudentId};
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

/// Password Kartu Login yang masih terenkripsi beserta pemiliknya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedCard {
    pub holder: CardHolder,
    pub password: Vec<u8>,
}

/// Alasan password siswa yang dipilih tidak dibuka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealSkip {
    /// Tidak ada di tenant ini atau sudah dihapus.
    NotFound,
    /// Di luar hak pelaku, misalnya kelas di luar cakupannya.
    Forbidden,
    /// Data terenkripsinya rusak; siswa perlu password baru.
    Unreadable,
}

impl RevealSkip {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Forbidden => "forbidden",
            Self::Unreadable => "unreadable",
        }
    }
}

/// Password yang dibuka; semuanya urut ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RevealDone {
    pub credentials: Vec<(StudentId, CardPassword)>,
    pub skipped: Vec<(StudentId, RevealSkip)>,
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

/// Password Kartu Login yang tersimpan (BE §8.6).
pub trait CardVault: Send + Sync {
    /// Kartu siswa di antara `ids` yang ada di tenant dan belum dihapus.
    fn sealed(
        &self,
        tenant: TenantId,
        ids: &[StudentId],
    ) -> impl Future<Output = Result<HashMap<StudentId, SealedCard>, StudentPortError>> + Send;

    /// Membuka password `cards`. Kartu yang datanya rusak tidak ada di hasil; kunci tenant yang
    /// tidak dapat dibuka adalah galat.
    fn open(
        &self,
        tenant: TenantId,
        cards: &[(StudentId, SealedCard)],
    ) -> impl Future<Output = Result<HashMap<StudentId, CardPassword>, StudentPortError>> + Send;

    /// Menulis semua `entries` atau tidak sama sekali.
    fn record(
        &self,
        tenant: TenantId,
        entries: &[AuditEntry],
    ) -> impl Future<Output = Result<(), StudentPortError>> + Send;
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
