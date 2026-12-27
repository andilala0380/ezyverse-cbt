//! Kunci `Idempotency-Key` di `idempotency_keys` (Q-115): berlaku 24 jam, dibaca dan ditulis dalam
//! transaksi perintah yang dilindunginya.

use application::ports::job_runs::{IdempotentRequest, Replay};
use serde_json::Value;

use super::TenantTx;

/// Keadaan kunci yang belum kedaluwarsa dibandingkan dengan request ini.
pub(super) async fn replay(
    tx: &mut TenantTx<'_>,
    request: &IdempotentRequest,
) -> Result<Replay, sqlx::Error> {
    let stored = sqlx::query!(
        "SELECT user_id, route, request_hash, response FROM idempotency_keys
          WHERE tenant_id = $1 AND key = $2 AND created_at > now() - interval '24 hours'",
        tx.tenant_id().as_uuid(),
        request.key
    )
    .fetch_optional(tx.conn())
    .await?;
    Ok(match stored {
        None => Replay::Fresh,
        Some(row)
            if row.user_id == request.user.as_uuid()
                && row.route == request.route
                && row.request_hash == request.request_hash =>
        {
            Replay::Same(row.response)
        }
        Some(_) => Replay::Conflict,
    })
}

/// Mencatat kunci beserta jawabannya; `false` bila kunci sudah dipakai. Request kembar yang
/// berjalan bersamaan menunggu di sini hingga yang pertama selesai.
pub(super) async fn claim(
    tx: &mut TenantTx<'_>,
    request: &IdempotentRequest,
    response: &Value,
) -> Result<bool, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    // Kunci yang sudah lewat 24 jam boleh dipakai lagi.
    sqlx::query!(
        "DELETE FROM idempotency_keys
          WHERE tenant_id = $1 AND key = $2 AND created_at <= now() - interval '24 hours'",
        tenant,
        request.key
    )
    .execute(tx.conn())
    .await?;
    let inserted = sqlx::query_scalar!(
        "INSERT INTO idempotency_keys (tenant_id, key, user_id, route, request_hash, response)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (tenant_id, key) DO NOTHING
         RETURNING key",
        tenant,
        request.key,
        request.user.as_uuid(),
        request.route,
        &request.request_hash[..],
        response
    )
    .fetch_optional(tx.conn())
    .await?;
    Ok(inserted.is_some())
}
