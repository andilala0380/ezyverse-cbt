//! `passages` (PRD QB-05; Q-127 opsi a) lewat [`TenantTx`].
//!
//! Wacana yang masih dipakai soal tidak dihapus: baris wacana dikunci `FOR UPDATE` lebih dulu,
//! sedangkan penyimpanan soal yang merujuknya mengunci `FOR SHARE`, sehingga pemeriksaan
//! pemakaian dan soft delete tidak berpacu dengan soal yang baru merujuknya.
//!
//! Membuat, menyunting, dan menghapus wacana lebih dulu mengunci baris paketnya lewat
//! [`guard_package`] dan ditolak bila paket sudah dikerjakan peserta (QB-12, Q-135). Paket selalu
//! dikunci sebelum wacana, sama seperti adapter soal, sehingga urutan kuncinya tidak saling menunggu.

use application::ports::audit::AuditEntry;
use application::ports::passages::{
    NewPassage, Passage, PassageDeleted, PassagePortError, PassageQuery, PassageSaved,
    PassageStore,
};
use domain::media::{MediaAssetId, MediaKind};
use domain::question_bank::{PassageId, QuestionPackageId};
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::question_packages::{PackageGuard, guard_package};
use super::{PgTenantUnitOfWork, TenantTx};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PassagePortError {
    PassagePortError::new(err)
}

/// Paket wacana `id` yang belum dihapus, dikunci lewat [`guard_package`]; `Missing` bila wacana
/// sudah tidak ada. `package_id` wacana tidak pernah berubah, jadi aman dibaca sebelum dikunci.
async fn guard_passage_package(
    tx: &mut TenantTx<'_>,
    id: PassageId,
) -> Result<PackageGuard, PassagePortError> {
    let package = sqlx::query_scalar!(
        "SELECT package_id FROM passages
          WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
        tx.tenant_id().as_uuid(),
        id.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    match package {
        None => Ok(PackageGuard::Missing),
        Some(package) => guard_package(tx, QuestionPackageId::from_uuid(package))
            .await
            .map_err(port),
    }
}

struct PassageRow {
    id: Uuid,
    package_id: Uuid,
    title: String,
    content: String,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl From<PassageRow> for Passage {
    fn from(row: PassageRow) -> Self {
        Self {
            id: PassageId::from_uuid(row.id),
            package_id: QuestionPackageId::from_uuid(row.package_id),
            title: row.title,
            content: row.content,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

async fn fetch_passage(
    tx: &mut TenantTx<'_>,
    id: PassageId,
) -> Result<Option<Passage>, PassagePortError> {
    let row = sqlx::query_as!(
        PassageRow,
        "SELECT id, package_id, title, content, created_at, updated_at FROM passages
          WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
        tx.tenant_id().as_uuid(),
        id.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    Ok(row.map(Passage::from))
}

#[derive(Clone)]
pub struct PgPassages {
    uow: PgTenantUnitOfWork,
}

impl PgPassages {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl PassageStore for PgPassages {
    async fn list(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        query: &PassageQuery,
    ) -> Result<Vec<Passage>, PassagePortError> {
        let (after_at, after_id) = match query.after {
            Some((at, id)) => (Some(at), Some(id.as_uuid())),
            None => (None, None),
        };
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_as!(
            PassageRow,
            "SELECT id, package_id, title, content, created_at, updated_at FROM passages
              WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL
                AND ($3::timestamptz IS NULL OR (created_at, id) > ($3, $4::uuid))
              ORDER BY created_at, id
              LIMIT $5",
            tenant.as_uuid(),
            package.as_uuid(),
            after_at,
            after_id,
            i64::from(query.fetch)
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows.into_iter().map(Passage::from).collect())
    }

    async fn find(
        &self,
        tenant: TenantId,
        id: PassageId,
    ) -> Result<Option<Passage>, PassagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let found = fetch_passage(&mut tx, id).await?;
        tx.commit().await.map_err(port)?;
        Ok(found)
    }

    async fn media_kinds(
        &self,
        tenant: TenantId,
        ids: &[MediaAssetId],
    ) -> Result<Vec<(MediaAssetId, MediaKind)>, PassagePortError> {
        let wanted: Vec<Uuid> = ids.iter().map(MediaAssetId::as_uuid).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            "SELECT id, kind FROM media_assets
              WHERE tenant_id = $1 AND id = ANY($2) AND category = 'media'
                AND deleted_at IS NULL",
            tenant.as_uuid(),
            &wanted
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter()
            .map(|row| {
                Ok((
                    MediaAssetId::from_uuid(row.id),
                    MediaKind::parse(&row.kind).map_err(port)?,
                ))
            })
            .collect()
    }

    async fn create(
        &self,
        tenant: TenantId,
        passage: &NewPassage,
        audit: &AuditEntry,
    ) -> Result<PassageSaved, PassagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match guard_package(&mut tx, passage.package_id)
            .await
            .map_err(port)?
        {
            PackageGuard::Missing => return Ok(PassageSaved::NotFound),
            PackageGuard::Locked => return Ok(PassageSaved::Locked),
            PackageGuard::Open => {}
        }
        sqlx::query!(
            "INSERT INTO passages (tenant_id, id, package_id, title, content, created_by)
             VALUES ($1, $2, $3, $4, $5, $6)",
            tenant.as_uuid(),
            passage.id.as_uuid(),
            passage.package_id.as_uuid(),
            passage.title,
            passage.content,
            passage.created_by.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let created = fetch_passage(&mut tx, passage.id)
            .await?
            .ok_or_else(|| port("wacana yang baru dibuat tidak terbaca"))?;
        tx.commit().await.map_err(port)?;
        Ok(PassageSaved::Saved(created))
    }

    async fn update(
        &self,
        tenant: TenantId,
        id: PassageId,
        title: &str,
        content: &str,
        audit: &AuditEntry,
    ) -> Result<PassageSaved, PassagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match guard_passage_package(&mut tx, id).await? {
            PackageGuard::Missing => return Ok(PassageSaved::NotFound),
            PackageGuard::Locked => return Ok(PassageSaved::Locked),
            PackageGuard::Open => {}
        }
        let updated = sqlx::query!(
            "UPDATE passages SET title = $3, content = $4, updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            tenant.as_uuid(),
            id.as_uuid(),
            title,
            content
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if updated.rows_affected() == 0 {
            return Ok(PassageSaved::NotFound);
        }
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let passage = fetch_passage(&mut tx, id)
            .await?
            .ok_or_else(|| port("wacana yang baru disunting tidak terbaca"))?;
        tx.commit().await.map_err(port)?;
        Ok(PassageSaved::Saved(passage))
    }

    async fn delete(
        &self,
        tenant: TenantId,
        id: PassageId,
        audit: &AuditEntry,
    ) -> Result<PassageDeleted, PassagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        match guard_passage_package(&mut tx, id).await? {
            PackageGuard::Missing => return Ok(PassageDeleted::NotFound),
            PackageGuard::Locked => return Ok(PassageDeleted::Locked),
            PackageGuard::Open => {}
        }
        let locked = sqlx::query_scalar!(
            "SELECT id FROM passages
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
                FOR UPDATE",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        if locked.is_none() {
            return Ok(PassageDeleted::NotFound);
        }
        let in_use = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM questions
                               WHERE tenant_id = $1 AND passage_id = $2
                                 AND deleted_at IS NULL) AS "in_use!""#,
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        if in_use {
            return Ok(PassageDeleted::InUse);
        }
        sqlx::query!(
            "UPDATE passages SET deleted_at = now(), updated_at = now()
              WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(PassageDeleted::Deleted)
    }
}
