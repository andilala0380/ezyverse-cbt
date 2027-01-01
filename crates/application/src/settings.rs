//! Pengaturan tenant (PRD PRC-11, 3.3, SET-02, AUD-02; Q-172 opsi a; ADR-0037). Isinya baru sakelar
//! *Kumpulkan otomatis saat waktu habis* dan cakupan pengawas; pengaturan lain menyusul di F3-08.

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use shared::error::AppError;

use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Action, Authorizer, Principal, Resource};
use crate::ports::auto_submit::{ExpiredExam, ExpiredExams};
use crate::ports::realtime::{EventPublisher, publish_authz_changed};
use crate::ports::settings::{SettingsChange, SettingsStore, TenantSettings};
use crate::ports::tenancy::TenantHostCache;

pub struct ManageSettings<S, E, C, P, A> {
    store: S,
    expired: E,
    cache: C,
    publisher: P,
    authorizer: A,
}

impl<S, E, C, P, A> ManageSettings<S, E, C, P, A>
where
    S: SettingsStore,
    E: ExpiredExams,
    C: TenantHostCache,
    P: EventPublisher,
    A: Authorizer,
{
    pub fn new(store: S, expired: E, cache: C, publisher: P, authorizer: A) -> Self {
        Self {
            store,
            expired,
            cache,
            publisher,
            authorizer,
        }
    }

    async fn permit(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    pub async fn get(&self, who: &Principal) -> Result<TenantSettings, AppError> {
        self.permit(who, perm::SETTINGS_VIEW).await?;
        Ok(self.store.get(who.tenant).await?)
    }

    pub async fn update(
        &self,
        who: &Principal,
        change: SettingsChange,
    ) -> Result<TenantSettings, AppError> {
        self.permit(who, perm::SETTINGS_SECURITY).await?;
        let mut audit = AuditEntry::new(
            Actor::User(who.user),
            AuditAction::SettingsSecurity,
            Some(who.client_ip),
        );
        audit.resource_type = Some("tenant_settings".to_owned());
        let saved = self.store.update(who.tenant, change, audit).await?;
        for host in &saved.hosts {
            self.cache.evict(host).await;
        }
        if saved.authz_changed {
            publish_authz_changed(&self.publisher, who.tenant).await;
        }
        Ok(saved.settings)
    }

    /// Peserta yang dikumpulkan job pada putaran pertama bila sakelarnya dinyalakan sekarang
    /// (PRC-11), per ujian.
    pub async fn auto_submit_preview(&self, who: &Principal) -> Result<Vec<ExpiredExam>, AppError> {
        self.permit(who, perm::SETTINGS_SECURITY).await?;
        Ok(self.expired.preview(who.tenant).await?)
    }
}
