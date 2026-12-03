//! `ezcbt-migrator dev-deks` (Q-027): mengganti DEK tiruan di DB dev (`dek_kek_version = 0`,
//! Q-023) dengan DEK acak yang dibungkus KEK aktif. Hanya untuk `EZCBT_ENV=development`.

use infrastructure::crypto::{CryptoError, KeyRing, PLACEHOLDER_KEK_VERSION};
use shared::config::Environment;
use sqlx::PgPool;

#[derive(Debug, thiserror::Error)]
pub enum DevDeksError {
    #[error("dev-deks hanya boleh dijalankan dengan EZCBT_ENV=development")]
    NotDevelopment,
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("gagal memperbarui DEK tenant: {0}")]
    Database(#[from] sqlx::Error),
}

/// Mengembalikan jumlah tenant yang DEK-nya diganti. Aman dijalankan ulang: tenant yang sudah
/// punya DEK asli tidak disentuh. Satu transaksi, sehingga gagal di tengah tidak meninggalkan sisa.
pub async fn replace_placeholder_deks(
    pool: &PgPool,
    env: Environment,
    ring: &KeyRing,
) -> Result<usize, DevDeksError> {
    if env != Environment::Development {
        return Err(DevDeksError::NotDevelopment);
    }
    let mut tx = pool.begin().await?;
    let ids = sqlx::query_scalar!(
        "SELECT id FROM tenants WHERE dek_kek_version = $1 ORDER BY id FOR UPDATE",
        PLACEHOLDER_KEK_VERSION
    )
    .fetch_all(&mut *tx)
    .await?;
    for id in &ids {
        let (_, wrapped) = ring.generate_dek(*id)?;
        sqlx::query!(
            "UPDATE tenants SET dek_wrapped = $2, dek_kek_version = $3 WHERE id = $1",
            id,
            wrapped.bytes,
            wrapped.kek_version
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(ids.len())
}
