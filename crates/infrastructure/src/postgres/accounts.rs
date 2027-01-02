//! Buka kunci login (PRD AUTH-02; Q-181). Hitungan kegagalan ada di Dragonfly dengan cadangan
//! `login_attempts` (BE §8.5); keduanya dihapus di sini, bersama entri auditnya.

use std::collections::{HashMap, HashSet};

use application::ports::accounts::{AccountStore, UnlockableAccount};
use application::ports::audit::AuditEntry;
use application::ports::identity::PortError;
use domain::identity::UserId;
use domain::master::ClassId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::identity::{clear_attempts, locked_attempts};
use super::staff::locked_role_holders;
use super::{PgTenantUnitOfWork, TenantTx};
use crate::dragonfly::DragonflyLoginCounter;

/// [`AccountStore`] di atas `users` dan kedua penghitung kegagalan login.
#[derive(Clone)]
pub struct PgAccounts {
    uow: PgTenantUnitOfWork,
    counter: DragonflyLoginCounter,
}

impl PgAccounts {
    /// Pool harus terhubung sebagai `ezcbt_app`.
    pub fn new(pool: PgPool, counter: DragonflyLoginCounter) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
            counter,
        }
    }
}

/// Mengunci baris akun sampai transaksi selesai. Urut ID agar dua permintaan tidak saling menunggu.
async fn lock_accounts(
    tx: &mut TenantTx<'_>,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT id, username FROM users
          WHERE tenant_id = $1 AND id = ANY($2)
          ORDER BY id
            FOR NO KEY UPDATE",
        tx.tenant_id().as_uuid(),
        ids
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(rows.into_iter().map(|row| (row.id, row.username)).collect())
}

impl AccountStore for PgAccounts {
    async fn find(
        &self,
        tenant: TenantId,
        ids: &[UserId],
    ) -> Result<HashMap<UserId, UnlockableAccount>, PortError> {
        let ids: Vec<_> = ids.iter().map(|id| id.as_uuid()).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(PortError::new)?;
        let rows = sqlx::query!(
            r#"SELECT u.id,
                      (SELECT s.class_id FROM students s
                        WHERE s.tenant_id = u.tenant_id AND s.user_id = u.id) AS "class_id?"
                 FROM users u
                WHERE u.tenant_id = $1 AND u.id = ANY($2)
                  AND NOT EXISTS (SELECT 1 FROM students s
                                   WHERE s.tenant_id = u.tenant_id AND s.user_id = u.id
                                     AND s.deleted_at IS NOT NULL)
                  AND NOT EXISTS (SELECT 1 FROM staff_profiles sp
                                   WHERE sp.tenant_id = u.tenant_id AND sp.user_id = u.id
                                     AND sp.deleted_at IS NOT NULL)"#,
            tenant.as_uuid(),
            &ids
        )
        .fetch_all(tx.conn())
        .await
        .map_err(PortError::new)?;
        let locked_roles = locked_role_holders(&mut tx, &ids)
            .await
            .map_err(PortError::new)?;
        tx.commit().await.map_err(PortError::new)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let account = UnlockableAccount {
                    class_id: row.class_id.map(ClassId::from_uuid),
                    locked_role: locked_roles.contains(&row.id),
                };
                (UserId::from_uuid(row.id), account)
            })
            .collect())
    }

    async fn unlock(
        &self,
        tenant: TenantId,
        accounts: &[(UserId, AuditEntry)],
    ) -> Result<HashSet<UserId>, PortError> {
        if accounts.is_empty() {
            return Ok(HashSet::new());
        }
        let ids: Vec<_> = accounts.iter().map(|(id, _)| id.as_uuid()).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(PortError::new)?;
        let usernames = lock_accounts(&mut tx, &ids).await.map_err(PortError::new)?;
        let names: Vec<_> = usernames.values().cloned().collect();
        // Dibaca setelah baris akun dikunci: permintaan yang menunggu melihat hasil yang lebih dulu.
        let mut locked = locked_attempts(&mut tx, &names)
            .await
            .map_err(PortError::new)?;
        let counted = match self.counter.locked(tenant, &names).await {
            Ok(counted) => Some(counted),
            // Seperti login: tanpa Dragonfly, yang berlaku hanya cadangannya.
            Err(error) => {
                tracing::warn!(%error, "kunci login Dragonfly tidak terbaca; hanya login_attempts yang dibuka");
                None
            }
        };
        let reachable = counted.is_some();
        locked.extend(counted.unwrap_or_default());

        let mut opened = HashSet::new();
        let mut cleared = Vec::new();
        for (id, entry) in accounts {
            let Some(username) = usernames.get(&id.as_uuid()) else {
                continue;
            };
            if locked.contains(username) {
                insert_audit_entry(&mut tx, entry)
                    .await
                    .map_err(PortError::new)?;
                opened.insert(*id);
                cleared.push(username.clone());
            }
        }
        if !cleared.is_empty() {
            clear_attempts(&mut tx, &cleared)
                .await
                .map_err(PortError::new)?;
            // Sebelum commit: bila gagal, auditnya ikut batal dan permintaan dapat diulang.
            if reachable {
                self.counter
                    .clear_all(tenant, &cleared)
                    .await
                    .map_err(PortError::new)?;
            }
        }
        tx.commit().await.map_err(PortError::new)?;
        Ok(opened)
    }
}
