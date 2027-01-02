//! `school_profiles` (PRD SET-01, AUD-02; Q-184 opsi a) lewat [`TenantTx`].

use application::ports::audit::AuditEntry;
use application::ports::identity::PortError;
use application::ports::school_profile::{SchoolProfile, SchoolProfileStore};
use application::ports::storage::NewMediaAsset;
use domain::media::MediaAssetId;
use domain::school_profile::{ProfileImage, ProfileText};
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;

use super::audit::insert_audit_entry;
use super::media::{insert_media_asset, soft_delete_media_asset};
use super::{PgTenantUnitOfWork, TenantTx};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PortError {
    PortError::new(err)
}

/// Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgSchoolProfile {
    uow: PgTenantUnitOfWork,
}

impl PgSchoolProfile {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

/// Nama sekolah yang terdaftar di platform.
async fn registered_name(tx: &mut TenantTx<'_>, tenant: TenantId) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT name FROM tenants WHERE id = $1", tenant.as_uuid())
        .fetch_one(tx.conn())
        .await
}

async fn read(tx: &mut TenantTx<'_>, tenant: TenantId) -> Result<SchoolProfile, PortError> {
    let registered = registered_name(tx, tenant).await.map_err(port)?;
    let row = sqlx::query!(
        "SELECT name, address, city, phone, principal_name, principal_nip, logo_asset_id,
                signature_asset_id
           FROM school_profiles WHERE tenant_id = $1",
        tenant.as_uuid(),
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    Ok(match row {
        None => SchoolProfile {
            text: ProfileText {
                name: registered,
                ..ProfileText::default()
            },
            logo: None,
            signature: None,
        },
        Some(row) => SchoolProfile {
            text: ProfileText {
                name: row.name.unwrap_or(registered),
                address: row.address,
                city: row.city,
                phone: row.phone,
                principal_name: row.principal_name,
                principal_nip: row.principal_nip,
            },
            logo: row.logo_asset_id.map(MediaAssetId::from_uuid),
            signature: row.signature_asset_id.map(MediaAssetId::from_uuid),
        },
    })
}

/// Seperti [`read`], dengan baris yang dibuat bila belum ada dan dikunci sampai transaksi selesai.
async fn lock(tx: &mut TenantTx<'_>, tenant: TenantId) -> Result<SchoolProfile, PortError> {
    sqlx::query!(
        "INSERT INTO school_profiles (tenant_id) VALUES ($1)
         ON CONFLICT (tenant_id) DO UPDATE SET updated_at = school_profiles.updated_at",
        tenant.as_uuid(),
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    read(tx, tenant).await
}

impl SchoolProfileStore for PgSchoolProfile {
    async fn get(&self, tenant: TenantId) -> Result<SchoolProfile, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let profile = read(&mut tx, tenant).await?;
        tx.commit().await.map_err(port)?;
        Ok(profile)
    }

    async fn save_text(
        &self,
        tenant: TenantId,
        text: &ProfileText,
        mut audit: AuditEntry,
    ) -> Result<SchoolProfile, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let before = lock(&mut tx, tenant).await?;
        if before.text == *text {
            return Ok(before);
        }
        for ((field, from), (_, to)) in before.text.fields().into_iter().zip(text.fields()) {
            if from != to {
                audit
                    .details
                    .insert(field.to_owned(), json!({ "from": from, "to": to }));
            }
        }
        sqlx::query!(
            "UPDATE school_profiles
                SET name = NULLIF($2, (SELECT t.name FROM tenants t WHERE t.id = $1)),
                    address = $3, city = $4, phone = $5, principal_name = $6, principal_nip = $7,
                    updated_at = now()
              WHERE tenant_id = $1",
            tenant.as_uuid(),
            text.name,
            text.address,
            text.city,
            text.phone,
            text.principal_name,
            text.principal_nip,
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, &audit).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(SchoolProfile {
            text: text.clone(),
            ..before
        })
    }

    async fn set_image(
        &self,
        tenant: TenantId,
        image: ProfileImage,
        asset: Option<&NewMediaAsset>,
        mut audit: AuditEntry,
    ) -> Result<SchoolProfile, PortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let mut profile = lock(&mut tx, tenant).await?;
        let slot = match image {
            ProfileImage::Logo => &mut profile.logo,
            ProfileImage::Signature => &mut profile.signature,
        };
        let old = std::mem::replace(slot, asset.map(|asset| asset.id));
        if let Some(asset) = asset {
            insert_media_asset(&mut tx, tenant, asset)
                .await
                .map_err(port)?;
        } else if old.is_none() {
            return Ok(profile);
        }
        sqlx::query!(
            "UPDATE school_profiles
                SET logo_asset_id = $2, signature_asset_id = $3, updated_at = now()
              WHERE tenant_id = $1",
            tenant.as_uuid(),
            profile.logo.map(|id| id.as_uuid()),
            profile.signature.map(|id| id.as_uuid()),
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if let Some(old) = old {
            soft_delete_media_asset(&mut tx, tenant, old.as_uuid())
                .await
                .map_err(port)?;
        }
        let what = if asset.is_some() {
            "changed"
        } else {
            "removed"
        };
        audit.details.insert(image.as_str().to_owned(), json!(what));
        insert_audit_entry(&mut tx, &audit).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(profile)
    }
}
