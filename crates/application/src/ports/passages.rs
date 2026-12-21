//! Wacana multimedia milik satu paket soal (PRD QB-05; Q-127 opsi a). Implementasi di
//! `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::identity::UserId;
use domain::media::{MediaAssetId, MediaKind};
use domain::question_bank::{PassageId, QuestionPackageId};
use domain::tenant::TenantId;
use time::OffsetDateTime;

use crate::ports::audit::AuditEntry;

/// Galat adapter wacana; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter wacana")]
pub struct PassagePortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl PassagePortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu wacana yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub id: PassageId,
    pub package_id: QuestionPackageId,
    pub title: String,
    /// Markdown; media dirujuk `media:{media_id}`.
    pub content: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Halaman wacana satu paket, urut `created_at, id`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PassageQuery {
    /// Hanya wacana sesudah `(created_at, id)` ini.
    pub after: Option<(OffsetDateTime, PassageId)>,
    pub fetch: u32,
}

/// Wacana baru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPassage {
    pub id: PassageId,
    pub package_id: QuestionPackageId,
    pub title: String,
    pub content: String,
    pub created_by: UserId,
}

/// Hasil [`PassageStore::delete`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassageDeleted {
    Deleted,
    NotFound,
    /// Masih dipakai soal yang belum dihapus (Q-127).
    InUse,
}

pub trait PassageStore: Send + Sync {
    fn list(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        query: &PassageQuery,
    ) -> impl Future<Output = Result<Vec<Passage>, PassagePortError>> + Send;

    fn find(
        &self,
        tenant: TenantId,
        id: PassageId,
    ) -> impl Future<Output = Result<Option<Passage>, PassagePortError>> + Send;

    /// Jenis media dari `ids` yang merupakan media soal (`media_assets` kategori `media`) milik
    /// `tenant` dan belum dihapus; ID lain tidak tercantum.
    fn media_kinds(
        &self,
        tenant: TenantId,
        ids: &[MediaAssetId],
    ) -> impl Future<Output = Result<Vec<(MediaAssetId, MediaKind)>, PassagePortError>> + Send;

    /// Wacana disisipkan beserta `audit` dalam satu transaksi; `None` bila paket sudah tidak ada.
    fn create(
        &self,
        tenant: TenantId,
        passage: &NewPassage,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<Option<Passage>, PassagePortError>> + Send;

    /// Judul dan konten diganti beserta `audit` dalam satu transaksi; `None` bila wacana sudah
    /// tidak ada.
    fn update(
        &self,
        tenant: TenantId,
        id: PassageId,
        title: &str,
        content: &str,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<Option<Passage>, PassagePortError>> + Send;

    /// Dalam satu transaksi: wacana dikunci `FOR UPDATE`, ditolak bila masih dipakai soal yang
    /// belum dihapus, selain itu soft delete beserta `audit`.
    fn delete(
        &self,
        tenant: TenantId,
        id: PassageId,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<PassageDeleted, PassagePortError>> + Send;
}
