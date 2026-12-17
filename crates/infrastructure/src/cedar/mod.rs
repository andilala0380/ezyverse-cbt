//! Adapter Cedar untuk port `Authorizer` (BE §9.6–9.8; PRD 3.5, 3.6; ADR-0009).

pub mod access;
mod authorizer;
pub mod decision;
pub mod library;
pub mod review;
pub mod schema;

use std::future::Future;

use application::ports::authz::EffectivePermissions;
use domain::identity::SessionId;
use domain::tenant::TenantId;

pub use access::CedarAccessCatalog;
pub use authorizer::CedarAuthorizer;
pub use library::{ComposedPolicies, PolicyLibrary};
pub use review::CedarAccessReview;

/// Galat memuat kebijakan atau membangun request.
#[derive(Debug, thiserror::Error)]
pub enum CedarError {
    #[error("kebijakan Cedar tidak sah: {0}")]
    Load(String),
    #[error("request Cedar tidak sah: {0}")]
    Request(String),
}

impl CedarError {
    pub(crate) fn load(message: impl Into<String>) -> Self {
        Self::Load(message.into())
    }

    pub(crate) fn request(message: impl Into<String>) -> Self {
        Self::Request(message.into())
    }
}

/// Cache izin efektif per sesi (`t:{tid}:authz:{sid}`, BE §9.8). Upaya terbaik: kegagalan berarti
/// cache kosong, dan izin dihitung dari PostgreSQL.
pub trait GrantCache: Send + Sync {
    fn get(
        &self,
        tenant: TenantId,
        session: SessionId,
    ) -> impl Future<Output = Option<EffectivePermissions>> + Send;

    fn put(
        &self,
        tenant: TenantId,
        session: SessionId,
        permissions: &EffectivePermissions,
    ) -> impl Future<Output = ()> + Send;
}

/// Tanpa cache: selalu dihitung dari PostgreSQL.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGrantCache;

impl GrantCache for NoGrantCache {
    async fn get(&self, _tenant: TenantId, _session: SessionId) -> Option<EffectivePermissions> {
        None
    }

    async fn put(&self, _tenant: TenantId, _session: SessionId, _: &EffectivePermissions) {}
}
