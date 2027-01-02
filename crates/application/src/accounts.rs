//! Buka kunci login (PRD AUTH-02, 9; Q-181): satu atau banyak akun siswa dan staf dengan
//! `accounts:unlock`. Akun pemegang peran `is_locked` (Operator, Admin Sekolah) juga butuh
//! `access:manage`, seperti mengubahnya (Q-142). Juga tanda akun terkunci untuk daftar siswa dan
//! daftar staf.

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::identity::UserId;
use domain::tenant::TenantId;
use shared::error::{AppError, DenyReason};
use shared::pagination::Page;

use crate::master::{Fields, selected_ids};
use crate::ports::accounts::{AccountStore, LoginLocks, UnlockableAccount};
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, Principal, Resource, Target, UserRef};

/// Alasan akun yang dipilih tidak dibuka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnlockSkip {
    /// Tidak ada di tenant ini atau sudah dihapus.
    NotFound,
    /// Di luar hak pelaku, misalnya akun Admin Sekolah tanpa `access:manage`.
    Forbidden,
    NotLocked,
}

impl UnlockSkip {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Forbidden => "forbidden",
            Self::NotLocked => "not_locked",
        }
    }
}

/// Hasil buka kunci; keduanya urut ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unlocked {
    pub processed: Vec<UserId>,
    pub skipped: Vec<(UserId, UnlockSkip)>,
}

/// `POST /admin/users/unlock`.
#[derive(Clone)]
pub struct UnlockAccounts<S, A> {
    store: S,
    authorizer: A,
}

impl<S: AccountStore, A: Authorizer> UnlockAccounts<S, A> {
    pub fn new(store: S, authorizer: A) -> Self {
        Self { store, authorizer }
    }

    pub async fn execute(
        &self,
        who: &Principal,
        user_ids: &[String],
    ) -> Result<Unlocked, AppError> {
        let ids: Vec<_> = selected_ids("user_ids", user_ids)?
            .into_iter()
            .map(UserId::from_uuid)
            .collect();
        let found = self.store.find(who.tenant, &ids).await?;
        let mut allowed = Vec::new();
        let mut skips = Vec::new();
        for &id in &ids {
            let Some(account) = found.get(&id) else {
                skips.push((id, UnlockSkip::NotFound));
                continue;
            };
            match self.authorize(who, id, account).await {
                Ok(()) => allowed.push((id, audit(who, id))),
                // Alasan lain (tenant ditangguhkan) berlaku untuk seluruh permintaan.
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    ..
                }) => skips.push((id, UnlockSkip::Forbidden)),
                Err(err) => return Err(err),
            }
        }
        let opened = self.store.unlock(who.tenant, &allowed).await?;
        let (processed, unlocked): (Vec<_>, Vec<_>) = allowed
            .into_iter()
            .map(|(id, _)| id)
            .partition(|id| opened.contains(id));
        skips.extend(unlocked.into_iter().map(|id| (id, UnlockSkip::NotLocked)));
        skips.sort_by_key(|(id, _)| *id);
        Ok(Unlocked {
            processed,
            skipped: skips,
        })
    }

    async fn authorize(
        &self,
        who: &Principal,
        id: UserId,
        account: &UnlockableAccount,
    ) -> Result<(), AppError> {
        let resource = Resource {
            tenant: who.tenant,
            target: Target::User(UserRef {
                id,
                class_id: account.class_id.map(|class| class.as_uuid()),
                exam: None,
            }),
        };
        self.authorizer
            .authorize(who, perm::ACCOUNTS_UNLOCK, &resource)
            .await?;
        if account.locked_role {
            self.authorizer
                .authorize(who, perm::ACCESS_MANAGE, &Resource::tenant(who.tenant))
                .await?;
        }
        Ok(())
    }
}

fn audit(who: &Principal, id: UserId) -> AuditEntry {
    let mut entry = AuditEntry::new(
        Actor::User(who.user),
        AuditAction::UserUnlock,
        Some(who.client_ip),
    );
    entry.resource_type = Some("user".to_owned());
    entry.resource_id = Some(id.to_string());
    entry
}

/// Baris daftar akun beserta tanda terkuncinya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed<T> {
    pub account: T,
    /// Login akun ini sedang ditolak karena salah password berulang (AUTH-02).
    pub login_locked: bool,
}

/// Saringan `login_locked`: hanya `true` yang dikenal (Q-181).
pub(crate) fn locked_only(fields: &mut Fields, text: Option<&str>) -> bool {
    fields
        .optional("login_locked", text, |text| {
            (text == "true").then_some(()).ok_or(())
        })
        .flatten()
        .is_some()
}

/// Username yang boleh tampil bila saringan `login_locked` dipakai.
pub(crate) async fn locked_usernames<L: LoginLocks>(
    locks: &L,
    tenant: TenantId,
    locked_only: bool,
) -> Result<Option<Vec<String>>, AppError> {
    if !locked_only {
        return Ok(None);
    }
    Ok(Some(locks.all_locked(tenant).await?.into_iter().collect()))
}

/// Menandai akun yang terkunci di satu halaman daftar.
pub(crate) async fn with_locks<L: LoginLocks, T>(
    locks: &L,
    tenant: TenantId,
    page: Page<T>,
    username: impl Fn(&T) -> &str,
) -> Result<Page<Listed<T>>, AppError> {
    let usernames: Vec<_> = page
        .items
        .iter()
        .map(|account| username(account).to_owned())
        .collect();
    let locked = locks.locked(tenant, &usernames).await?;
    Ok(Page {
        items: page
            .items
            .into_iter()
            .map(|account| Listed {
                login_locked: locked.contains(username(&account)),
                account,
            })
            .collect(),
        next_cursor: page.next_cursor,
    })
}

#[cfg(test)]
mod tests;
