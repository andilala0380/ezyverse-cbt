//! Object storage (BE §14; ADR-0003) dan catatan media (`media_assets`). Implementasi di
//! `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::identity::UserId;
use domain::media::{ByteRange, MediaAssetId, MediaCategory, MediaFormat};
use domain::tenant::TenantId;
use time::OffsetDateTime;

/// Galat adapter penyimpanan; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter penyimpanan")]
pub struct StoragePortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl StoragePortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Galat sumber byte yang sedang dialirkan.
#[derive(Debug, thiserror::Error)]
pub enum StreamError {
    /// Sumber melewati batas ukuran pemanggil.
    #[error("aliran melewati batas ukuran")]
    TooLarge,
    /// Sumber terputus atau gagal dibaca (mis. klien memutus upload).
    #[error("aliran byte gagal dibaca")]
    Broken(#[source] Box<dyn StdError + Send + Sync>),
}

/// Aliran byte yang dibaca per chunk, sehingga berkas tidak pernah dimuat utuh ke memori.
pub trait ByteSource: Send {
    /// Chunk berikutnya; `None` di akhir aliran. Chunk kosong boleh muncul dan diabaikan.
    fn next_chunk(&mut self) -> impl Future<Output = Result<Option<Vec<u8>>, StreamError>> + Send;
}

/// Galat [`ObjectStorage::put_stream`]: sumber yang gagal dibedakan dari penyimpanan yang gagal.
#[derive(Debug, thiserror::Error)]
pub enum PutError {
    #[error(transparent)]
    Source(StreamError),
    #[error(transparent)]
    Storage(StoragePortError),
}

/// Ukuran dan jenis objek yang tersimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectInfo {
    pub size_bytes: u64,
    pub content_type: Option<String>,
}

/// Object storage S3-compatible (BE §14). Kunci objek selalu `tenants/{tenant_id}/{kategori}/…`.
pub trait ObjectStorage: Send + Sync {
    type Reader: ByteSource + 'static;

    /// Mengalirkan `body` ke `key` dan mengembalikan jumlah byte tersimpan. Bila sumber atau
    /// penyimpanan gagal di tengah jalan, tidak ada objek yang tertinggal di `key` dan upload
    /// bertahap yang belum selesai dibatalkan.
    fn put_stream<B: ByteSource>(
        &self,
        key: &str,
        content_type: &str,
        body: B,
    ) -> impl Future<Output = Result<u64, PutError>> + Send;

    /// Isi objek sebagai aliran; `None` bila objek tidak ada.
    fn get_stream(
        &self,
        key: &str,
    ) -> impl Future<Output = Result<Option<Self::Reader>, StoragePortError>> + Send;

    /// Rentang byte `range` objek sebagai aliran; `None` bila objek tidak ada. Pemanggil
    /// memastikan rentang berada di dalam ukuran objek.
    fn get_range(
        &self,
        key: &str,
        range: ByteRange,
    ) -> impl Future<Output = Result<Option<Self::Reader>, StoragePortError>> + Send;

    /// Menghapus objek; objek yang tidak ada bukan galat.
    fn delete(&self, key: &str) -> impl Future<Output = Result<(), StoragePortError>> + Send;

    /// Ukuran dan jenis objek; `None` bila objek tidak ada.
    fn head(
        &self,
        key: &str,
    ) -> impl Future<Output = Result<Option<ObjectInfo>, StoragePortError>> + Send;
}

/// Media yang baru tersimpan di object storage, untuk dicatat di `media_assets`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMediaAsset {
    pub id: MediaAssetId,
    /// `media` untuk media soal, `photos` untuk foto siswa (Q-121).
    pub category: MediaCategory,
    pub format: MediaFormat,
    pub size_bytes: u64,
    pub storage_key: String,
    pub original_name: Option<String>,
    pub created_by: UserId,
}

/// Satu baris `media_assets` yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaAsset {
    pub id: MediaAssetId,
    pub format: MediaFormat,
    pub size_bytes: u64,
    pub original_name: Option<String>,
    pub created_at: OffsetDateTime,
}

/// Media yang belum dihapus, untuk diunduh (BE §14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMedia {
    pub format: MediaFormat,
    pub size_bytes: u64,
    pub storage_key: String,
}

pub trait MediaAssetStore: Send + Sync {
    fn insert(
        &self,
        tenant: TenantId,
        asset: &NewMediaAsset,
    ) -> impl Future<Output = Result<MediaAsset, StoragePortError>> + Send;

    /// Media `id` milik `tenant` yang belum dihapus, apa pun kategorinya; `None` bila tidak ada.
    fn find(
        &self,
        tenant: TenantId,
        id: MediaAssetId,
    ) -> impl Future<Output = Result<Option<StoredMedia>, StoragePortError>> + Send;
}
