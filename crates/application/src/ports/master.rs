//! Data master tenant (PRD 6.3). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::master::{AcademicYearId, AcademicYearName, AcademicYearPeriod};
use domain::tenant::TenantId;
use time::{Date, OffsetDateTime};

/// Galat adapter data master; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter data master")]
pub struct MasterPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl MasterPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu tahun ajaran yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcademicYear {
    pub id: AcademicYearId,
    pub name: String,
    pub start_date: Date,
    pub end_date: Date,
    pub is_active: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Tahun ajaran baru untuk [`AcademicYearStore::create`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAcademicYear {
    pub id: AcademicYearId,
    pub name: AcademicYearName,
    pub period: AcademicYearPeriod,
}

/// Perubahan untuk [`AcademicYearStore::update`]; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcademicYearPatch {
    pub name: Option<AcademicYearName>,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
    /// Menjadikan tahun ini satu-satunya yang aktif.
    pub activate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateYearOutcome {
    Created(AcademicYear),
    /// Nama sudah dipakai tahun ajaran lain yang belum dihapus.
    NameTaken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateYearOutcome {
    Updated(AcademicYear),
    NotFound,
    NameTaken,
    /// Tanggal mulai tidak sebelum tanggal selesai setelah digabung dengan nilai tersimpan.
    InvalidPeriod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteYearOutcome {
    Deleted,
    NotFound,
    /// Tahun ajaran aktif tidak dapat dihapus (Q-110).
    Active,
}

/// Perubahan tahun ajaran satu tenant diserialkan, sehingga tepat satu tahun aktif tetap berlaku
/// meski ada pembuatan, aktivasi, atau penghapusan bersamaan (PRD MST-07, Q-110).
pub trait AcademicYearStore: Send + Sync {
    /// Semua tahun ajaran yang belum dihapus, nama menurun (terbaru dulu).
    fn list(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<AcademicYear>, MasterPortError>> + Send;

    /// Menyimpan tahun ajaran baru; aktif bila tenant belum punya tahun aktif.
    fn create(
        &self,
        tenant: TenantId,
        year: &NewAcademicYear,
    ) -> impl Future<Output = Result<CreateYearOutcome, MasterPortError>> + Send;

    /// Mengubah tahun ajaran. Dengan `activate`, tahun lain dinonaktifkan dalam transaksi yang sama.
    fn update(
        &self,
        tenant: TenantId,
        id: AcademicYearId,
        patch: &AcademicYearPatch,
    ) -> impl Future<Output = Result<UpdateYearOutcome, MasterPortError>> + Send;

    /// Soft delete (BE §10.5); tahun aktif ditolak.
    fn delete(
        &self,
        tenant: TenantId,
        id: AcademicYearId,
    ) -> impl Future<Output = Result<DeleteYearOutcome, MasterPortError>> + Send;
}
