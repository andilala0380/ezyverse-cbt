//! `media_assets` (PRD QB-06; BE §14; Q-116) lewat [`TenantTx`].

use application::ports::storage::{
    MediaAsset, MediaAssetStore, NewMediaAsset, StoragePortError, StoredMedia,
};
use domain::media::{FORMATS, MediaAssetId, MediaFormat};
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{PgTenantUnitOfWork, TenantTx};

#[derive(Clone)]
pub struct PgMediaAssets {
    uow: PgTenantUnitOfWork,
}

impl PgMediaAssets {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> StoragePortError {
    StoragePortError::new(err)
}

pub(super) struct MediaRow {
    id: Uuid,
    ext: String,
    size_bytes: i64,
    original_name: Option<String>,
    created_at: OffsetDateTime,
}

fn format_of(ext: &str) -> Result<MediaFormat, StoragePortError> {
    FORMATS
        .iter()
        .copied()
        .find(|format| format.ext == ext)
        .ok_or_else(|| port(format!("ekstensi media tidak dikenal: {ext}")))
}

impl TryFrom<MediaRow> for MediaAsset {
    type Error = StoragePortError;

    fn try_from(row: MediaRow) -> Result<Self, Self::Error> {
        let format = format_of(&row.ext)?;
        Ok(Self {
            id: MediaAssetId::from_uuid(row.id),
            format,
            size_bytes: u64::try_from(row.size_bytes).map_err(port)?,
            original_name: row.original_name,
            created_at: row.created_at,
        })
    }
}

impl MediaAssetStore for PgMediaAssets {
    async fn insert(
        &self,
        tenant: TenantId,
        asset: &NewMediaAsset,
    ) -> Result<MediaAsset, StoragePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = insert_media_asset(&mut tx, tenant, asset).await?;
        tx.commit().await.map_err(port)?;
        row.try_into()
    }

    async fn find(
        &self,
        tenant: TenantId,
        id: MediaAssetId,
    ) -> Result<Option<StoredMedia>, StoragePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query!(
            "SELECT ext, size_bytes, storage_key FROM media_assets
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        row.map(|row| {
            Ok(StoredMedia {
                format: format_of(&row.ext)?,
                size_bytes: u64::try_from(row.size_bytes).map_err(port)?,
                storage_key: row.storage_key,
            })
        })
        .transpose()
    }
}

/// Soft delete media yang sudah diganti atau dilepas, di dalam transaksi pemanggil (BE §10.5).
pub(super) async fn soft_delete_media_asset(
    tx: &mut TenantTx<'_>,
    tenant: TenantId,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE media_assets SET deleted_at = now()
          WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
        tenant.as_uuid(),
        id
    )
    .execute(tx.conn())
    .await?;
    Ok(())
}

/// Mencatat media yang objeknya sudah tersimpan, di dalam transaksi pemanggil.
pub(super) async fn insert_media_asset(
    tx: &mut TenantTx<'_>,
    tenant: TenantId,
    asset: &NewMediaAsset,
) -> Result<MediaRow, StoragePortError> {
    sqlx::query_as!(
        MediaRow,
        "INSERT INTO media_assets (tenant_id, id, category, kind, content_type, ext,
                                       size_bytes, storage_key, original_name, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             RETURNING id, ext, size_bytes, original_name, created_at",
        tenant.as_uuid(),
        asset.id.as_uuid(),
        asset.category.as_str(),
        asset.format.kind.as_str(),
        asset.format.content_type,
        asset.format.ext,
        i64::try_from(asset.size_bytes).map_err(port)?,
        asset.storage_key,
        asset.original_name.as_deref(),
        asset.created_by.as_uuid()
    )
    .fetch_one(tx.conn())
    .await
    .map_err(port)
}
