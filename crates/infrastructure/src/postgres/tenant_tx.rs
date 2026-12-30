//! `TenantTx` (BE §5.4): satu-satunya cara menyentuh data tenant.
//!
//! Setiap transaksi diawali `set_config('app.tenant_id', $1, true)`, sehingga konteks RLS
//! (BE §5.3) hanya berlaku untuk transaksi itu dan aman dengan PgBouncer mode transaksi
//! (ADR-0005). `SET`/`SET LOCAL` dan `set_config(…, false)` tidak dipakai. Transaksi yang di-drop
//! tanpa `commit` di-rollback oleh sqlx sebelum koneksinya dipakai lagi.
//!
//! Repository tetap menyertakan `tenant_id` di setiap `WHERE` (lapis kedua); RLS pagar terakhir.
//! Field `outbox` (§11.6) ditambahkan bersama `OutboundEvent` di F0-19.

use domain::tenant::TenantId;
use sqlx::{Connection as _, PgConnection, PgPool, Postgres, Transaction};

use super::InfraError;

/// Pembuka [`TenantTx`]. Pool harus terhubung sebagai `ezcbt_app` (lihat [`super::connect_pool`]).
#[derive(Clone)]
pub struct PgTenantUnitOfWork {
    pool: PgPool,
}

impl PgTenantUnitOfWork {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn begin(&self, tenant: TenantId) -> Result<TenantTx<'static>, InfraError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "SELECT set_config('app.tenant_id', $1, true)",
            tenant.to_string()
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(TenantTx {
            tx,
            tenant_id: tenant,
        })
    }
}

/// Transaksi dengan konteks satu tenant.
pub struct TenantTx<'c> {
    tx: Transaction<'c, Postgres>,
    tenant_id: TenantId,
}

impl TenantTx<'_> {
    pub fn tenant_id(&self) -> TenantId {
        self.tenant_id
    }

    /// Koneksi transaksi untuk repository di `infrastructure::postgres` (dan tes isolasi).
    pub fn conn(&mut self) -> &mut PgConnection {
        &mut self.tx
    }

    /// Bagian transaksi yang dapat dibatalkan sendiri dengan [`Self::rollback`]; [`Self::commit`]-nya
    /// baru berlaku bersama transaksi luarnya.
    pub async fn savepoint(&mut self) -> Result<TenantTx<'_>, InfraError> {
        Ok(TenantTx {
            tenant_id: self.tenant_id,
            tx: self.tx.begin().await?,
        })
    }

    pub async fn commit(self) -> Result<(), InfraError> {
        self.tx.commit().await?;
        Ok(())
    }

    pub async fn rollback(self) -> Result<(), InfraError> {
        self.tx.rollback().await?;
        Ok(())
    }
}
