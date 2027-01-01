//! Lonceng notifikasi staf (PRD NTF-02, NTF-05, NTF-06; BE §12; Q-173 opsi a, ADR-0032). Isinya
//! hanya kejadian siswa yang diawasi pembacanya (Q-179 opsi a, ADR-0036).

use domain::authz::catalog::perm;
use domain::exam::ExamId;
use domain::notification::NotificationId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared::error::{AppError, DenyReason};
use shared::pagination::{Page, decode_cursor, page_limit};

use uuid::Uuid;

use crate::master::Fields;
use crate::ports::authz::{Authorizer, Principal, SessionRoleStore};
use crate::ports::notifications::{
    Notification, NotificationInbox, NotificationQuery, NotificationRetention, Viewer, Visibility,
};
use crate::realtime::{active_keys, is_staff};
use crate::session_roles::GetSessionRoles;

/// Nama entitas untuk `not_found`.
const ENTITY: &str = "notification";

#[derive(Debug, Clone, Default)]
pub struct ListNotificationsInput {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPage {
    pub page: Page<Notification>,
    pub unread: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct NotificationCursor {
    id: u128,
}

pub struct ReadNotifications<N, Z, A> {
    inbox: N,
    roles: GetSessionRoles<Z>,
    authorizer: A,
}

impl<N, Z, A> ReadNotifications<N, Z, A>
where
    N: NotificationInbox,
    Z: SessionRoleStore,
    A: Authorizer,
{
    pub fn new(inbox: N, roles: Z, authorizer: A) -> Self {
        Self {
            inbox,
            roles: GetSessionRoles::new(roles),
            authorizer,
        }
    }

    async fn visibility(&self, who: &Principal) -> Result<Visibility, AppError> {
        let exams = self.inbox.exams(who.tenant).await?;
        let supervision = self
            .authorizer
            .supervision(who, perm::EXAMS_MONITOR, &exams)
            .await?;
        let exams = exams.iter().zip(supervision.exams);
        Ok(Visibility {
            school: supervision.school,
            exams: exams
                .filter_map(|(exam, coverage)| Some((ExamId::from_uuid(exam.id), coverage?)))
                .collect(),
        })
    }

    /// Syarat yang sama dengan kanal `staff` (BE §11.3): minimal satu peran staf aktif.
    async fn viewer(&self, who: &Principal) -> Result<Viewer, AppError> {
        let roles = active_keys(self.roles.current(who).await?);
        if !is_staff(&roles) {
            return Err(AppError::Forbidden {
                reason: DenyReason::Forbidden,
                details: Value::Null,
            });
        }
        Ok(if who.impersonating {
            Viewer::Impersonator
        } else {
            Viewer::Staff(who.user)
        })
    }

    pub async fn list(
        &self,
        who: &Principal,
        input: ListNotificationsInput,
    ) -> Result<NotificationPage, AppError> {
        let viewer = self.viewer(who).await?;
        let mut fields = Fields::default();
        let before = input
            .cursor
            .as_deref()
            .map(decode_cursor::<NotificationCursor>);
        if before == Some(None) {
            fields.push("cursor", "invalid");
        }
        let limit = page_limit(input.limit);
        if limit.is_none() {
            fields.push("limit", "invalid");
        }
        fields.finish()?;
        let limit = limit.ok_or_else(|| AppError::internal("batas halaman tidak ada"))?;
        let query = NotificationQuery {
            before: before
                .flatten()
                .map(|cursor| NotificationId::from_uuid(Uuid::from_u128(cursor.id))),
            fetch: limit.saturating_add(1),
        };
        let visibility = self.visibility(who).await?;
        let inbox = self
            .inbox
            .list(who.tenant, viewer, &visibility, query)
            .await?;
        let page = Page::from_rows(inbox.items, limit, |item| NotificationCursor {
            id: item.id.as_uuid().as_u128(),
        });
        Ok(NotificationPage {
            page,
            unread: inbox.unread,
        })
    }

    /// Menandai semua sampai `up_to` sudah dibaca, seperti membuka lonceng.
    pub async fn mark_read(&self, who: &Principal, up_to: &str) -> Result<(), AppError> {
        let viewer = self.viewer(who).await?;
        let mut fields = Fields::default();
        let id = Uuid::parse_str(up_to.trim()).ok();
        if id.is_none() {
            let code = if up_to.trim().is_empty() {
                "required"
            } else {
                "invalid"
            };
            fields.push("up_to", code);
        }
        fields.finish()?;
        let (Some(id), Viewer::Staff(user)) = (id, viewer) else {
            return Ok(());
        };
        let known = self
            .inbox
            .mark_read(who.tenant, user, NotificationId::from_uuid(id))
            .await?;
        known.then_some(()).ok_or(AppError::not_found(ENTITY))
    }
}

/// Bagian notifikasi dari job `retention_purge` (BE §12).
pub struct PurgeNotifications<N> {
    store: N,
}

impl<N: NotificationRetention> PurgeNotifications<N> {
    pub fn new(store: N) -> Self {
        Self { store }
    }

    /// Jumlah baris yang dihapus di semua tenant. Galat satu tenant tidak menghentikan tenant lain;
    /// galat pertama dikembalikan setelah semuanya diperiksa.
    pub async fn execute(&self) -> Result<u64, AppError> {
        let mut purged = 0;
        let mut first_error = None;
        for tenant in self.store.tenants().await? {
            loop {
                match self.store.purge(tenant).await {
                    Ok(0) => break,
                    Ok(count) => purged += count,
                    Err(error) => {
                        first_error.get_or_insert(error);
                        break;
                    }
                }
            }
        }
        match first_error {
            Some(error) => Err(error.into()),
            None => Ok(purged),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use domain::tenant::TenantId;

    use super::*;
    use crate::ports::identity::PortError;

    const fn tenant(n: u128) -> TenantId {
        TenantId::from_uuid(Uuid::from_u128(n))
    }

    /// Kelompok yang tersisa per tenant; `None` = galat.
    struct Fake(Mutex<BTreeMap<u128, Vec<Option<u64>>>>);

    impl NotificationRetention for Fake {
        async fn tenants(&self) -> Result<Vec<TenantId>, PortError> {
            Ok(self.0.lock().unwrap().keys().map(|&n| tenant(n)).collect())
        }

        async fn purge(&self, tenant: TenantId) -> Result<u64, PortError> {
            let mut batches = self.0.lock().unwrap();
            let left = batches.get_mut(&tenant.as_uuid().as_u128()).unwrap();
            if left.is_empty() {
                return Ok(0);
            }
            left.remove(0)
                .ok_or_else(|| PortError::new(std::io::Error::other("tidak tersedia")))
        }
    }

    #[tokio::test]
    async fn penghapusan_diulang_sampai_habis_dan_galat_satu_tenant_tidak_menghentikan_yang_lain() {
        let fake = Fake(Mutex::new(BTreeMap::from([
            (1, vec![Some(5), None, Some(9)]),
            (2, vec![Some(5), Some(5), Some(2)]),
        ])));
        let purge = PurgeNotifications::new(fake);
        assert!(purge.execute().await.is_err());
        let left = purge.store.0.lock().unwrap().clone();
        assert_eq!(left[&1], [Some(9)], "berhenti di galatnya");
        assert!(left[&2].is_empty());
        assert_eq!(purge.execute().await.unwrap(), 9);
    }
}
