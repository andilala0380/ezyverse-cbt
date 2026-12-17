//! Konteks tenant per request (BE §5.2).

use domain::tenant::{TenantId, TenantStatus, TenantTimezone};

use crate::ports::tenancy::{DirectoryError, TenantDirectory, TenantHostCache, TenantProfile};

/// Hasil resolusi tenant, disisipkan ke setiap request di host tenant (BE §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TenantCtx {
    pub tenant_id: TenantId,
    pub status: TenantStatus,
    pub timezone: TenantTimezone,
    /// `tenant_settings.version`, untuk invalidasi cache pengaturan.
    pub settings_version: u64,
}

/// Klaim `tid` access token yang tanda tangannya sah, bila request membawanya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bearer {
    Absent,
    /// Token pengguna tenant.
    Tenant(TenantId),
    /// Token tanpa `tid` (pengguna platform).
    NoTenant,
}

impl Bearer {
    /// Token ber-`tid` hanya cocok dengan tenant itu; token tanpa `tid` tidak cocok dengan tenant
    /// mana pun. `None` = tidak ada konteks tenant (host platform atau pendaftaran).
    pub fn matches(self, tenant: Option<TenantId>) -> bool {
        match self {
            Self::Absent => true,
            Self::Tenant(tid) => Some(tid) == tenant,
            Self::NoTenant => tenant.is_none(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("host tidak dikenal")]
    UnknownHost,
    #[error("tid token berbeda dengan tenant host")]
    TenantMismatch,
    #[error("tenant sudah diakhiri")]
    Terminated,
    #[error(transparent)]
    Directory(#[from] DirectoryError),
}

/// Host tenant → [`TenantCtx`]. Urutan dijaga di sini: `tid` token dicek sebelum data tenant
/// (`tenant_settings`) dibaca, sehingga token tenant lain ditolak tanpa query ke data tenant.
#[derive(Clone)]
pub struct ResolveTenant<D, C> {
    directory: D,
    cache: C,
}

impl<D: TenantDirectory, C: TenantHostCache> ResolveTenant<D, C> {
    pub fn new(directory: D, cache: C) -> Self {
        Self { directory, cache }
    }

    /// `host` sudah dinormalisasi (huruf kecil, tanpa port).
    pub async fn execute(&self, host: &str, bearer: Bearer) -> Result<TenantCtx, ResolveError> {
        if let Some(ctx) = self.cache.get(host).await {
            check(ctx.tenant_id, ctx.status, bearer)?;
            return Ok(ctx);
        }
        let found = self
            .directory
            .find_by_host(host)
            .await?
            .ok_or(ResolveError::UnknownHost)?;
        check(found.tenant_id, found.status, bearer)?;
        let ctx = TenantCtx {
            tenant_id: found.tenant_id,
            status: found.status,
            timezone: found.timezone,
            settings_version: self.directory.settings_version(found.tenant_id).await?,
        };
        self.cache.put(host, &ctx).await;
        Ok(ctx)
    }
}

/// BE §5.2 langkah 6 lalu 7.
fn check(tenant: TenantId, status: TenantStatus, bearer: Bearer) -> Result<(), ResolveError> {
    if !bearer.matches(Some(tenant)) {
        return Err(ResolveError::TenantMismatch);
    }
    if status == TenantStatus::Terminated {
        return Err(ResolveError::Terminated);
    }
    Ok(())
}

/// Profil publik tenant untuk `GET /bootstrap`.
#[derive(Clone)]
pub struct GetTenantProfile<D> {
    directory: D,
}

impl<D: TenantDirectory> GetTenantProfile<D> {
    pub fn new(directory: D) -> Self {
        Self { directory }
    }

    pub async fn execute(&self, ctx: &TenantCtx) -> Result<TenantProfile, DirectoryError> {
        self.directory.profile(ctx.tenant_id).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};

    use uuid::Uuid;

    use super::*;
    use crate::ports::tenancy::HostTenant;

    const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0xa));
    const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0xb));

    /// Port tiruan yang mencatat setiap panggilan.
    #[derive(Clone, Default)]
    struct Fake {
        calls: Arc<Mutex<Vec<String>>>,
        cached: Option<TenantCtx>,
        status: Option<TenantStatus>,
    }

    impl Fake {
        fn log(&self, call: &str) {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(call.to_owned());
        }

        fn calls(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    impl TenantDirectory for Fake {
        async fn find_by_host(&self, host: &str) -> Result<Option<HostTenant>, DirectoryError> {
            self.log(&format!("find_by_host {host}"));
            Ok((host == "a.test").then_some(HostTenant {
                tenant_id: A,
                status: self.status.unwrap_or(TenantStatus::Active),
                timezone: TenantTimezone::Wib,
            }))
        }

        async fn settings_version(&self, tenant: TenantId) -> Result<u64, DirectoryError> {
            self.log(&format!("settings_version {tenant}"));
            Ok(7)
        }

        async fn profile(&self, _: TenantId) -> Result<TenantProfile, DirectoryError> {
            unreachable!("tidak dipakai ResolveTenant")
        }
    }

    impl TenantHostCache for Fake {
        async fn get(&self, host: &str) -> Option<TenantCtx> {
            self.log(&format!("cache get {host}"));
            self.cached
        }

        async fn put(&self, host: &str, ctx: &TenantCtx) {
            self.log(&format!("cache put {host} v{}", ctx.settings_version));
        }

        async fn evict(&self, host: &str) {
            self.log(&format!("cache evict {host}"));
        }
    }

    fn ctx(tenant: TenantId, status: TenantStatus) -> TenantCtx {
        TenantCtx {
            tenant_id: tenant,
            status,
            timezone: TenantTimezone::Wib,
            settings_version: 3,
        }
    }

    async fn resolve(fake: &Fake, host: &str, bearer: Bearer) -> Result<TenantCtx, ResolveError> {
        ResolveTenant::new(fake.clone(), fake.clone())
            .execute(host, bearer)
            .await
    }

    #[tokio::test]
    async fn cache_hit_tidak_menyentuh_database() {
        let fake = Fake {
            cached: Some(ctx(A, TenantStatus::Active)),
            ..Fake::default()
        };
        let got = resolve(&fake, "a.test", Bearer::Tenant(A)).await;
        assert_eq!(got.ok(), Some(ctx(A, TenantStatus::Active)));
        assert_eq!(fake.calls(), ["cache get a.test"]);
    }

    #[tokio::test]
    async fn cache_miss_membaca_database_lalu_mengisi_cache() {
        let fake = Fake::default();
        let got = resolve(&fake, "a.test", Bearer::Absent).await;
        assert_eq!(got.ok().map(|c| c.settings_version), Some(7));
        assert_eq!(
            fake.calls(),
            [
                "cache get a.test".to_owned(),
                "find_by_host a.test".to_owned(),
                format!("settings_version {A}"),
                "cache put a.test v7".to_owned(),
            ]
        );
    }

    #[tokio::test]
    async fn token_tenant_lain_ditolak_tanpa_membaca_data_tenant() {
        for cached in [None, Some(ctx(A, TenantStatus::Active))] {
            for bearer in [Bearer::Tenant(B), Bearer::NoTenant] {
                let fake = Fake {
                    cached,
                    ..Fake::default()
                };
                let got = resolve(&fake, "a.test", bearer).await;
                assert!(matches!(got, Err(ResolveError::TenantMismatch)), "{got:?}");
                assert!(
                    fake.calls()
                        .iter()
                        .all(|c| !c.starts_with("settings_version") && !c.starts_with("cache put")),
                    "{:?}",
                    fake.calls()
                );
            }
        }
    }

    #[tokio::test]
    async fn host_tak_dikenal() {
        let got = resolve(&Fake::default(), "x.test", Bearer::Absent).await;
        assert!(matches!(got, Err(ResolveError::UnknownHost)), "{got:?}");
    }

    #[tokio::test]
    async fn tenant_diakhiri_ditolak_dan_ditangguhkan_diteruskan() {
        let terminated = Fake {
            status: Some(TenantStatus::Terminated),
            ..Fake::default()
        };
        let got = resolve(&terminated, "a.test", Bearer::Absent).await;
        assert!(matches!(got, Err(ResolveError::Terminated)), "{got:?}");
        assert!(!terminated.calls().iter().any(|c| c.starts_with("settings")));

        let cached = Fake {
            cached: Some(ctx(A, TenantStatus::Terminated)),
            ..Fake::default()
        };
        let got = resolve(&cached, "a.test", Bearer::Absent).await;
        assert!(matches!(got, Err(ResolveError::Terminated)), "{got:?}");

        let suspended = Fake {
            status: Some(TenantStatus::Suspended),
            ..Fake::default()
        };
        let got = resolve(&suspended, "a.test", Bearer::Absent).await;
        assert_eq!(got.ok().map(|c| c.status), Some(TenantStatus::Suspended));
    }

    #[test]
    fn bearer_tanpa_konteks_tenant() {
        assert!(Bearer::Absent.matches(None));
        assert!(Bearer::NoTenant.matches(None));
        assert!(!Bearer::Tenant(A).matches(None));
        assert!(!Bearer::NoTenant.matches(Some(A)));
    }
}
