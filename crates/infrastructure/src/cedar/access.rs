//! [`AccessCatalog`] (Q-095 s.d. Q-098): query dari [`crate::postgres::access`] dan daftar
//! kebijakan dari [`PolicyLibrary`].

use std::sync::Arc;

use application::ports::access::{
    AccessCatalog, AssignmentFilter, AssignmentKey, AssignmentRow, Constraints, PolicyState,
    RoleDetail,
};
use application::ports::authz::AuthzPortError;
use domain::authz::RoleAssignmentId;
use domain::tenant::TenantId;
use sqlx::PgPool;

use super::PolicyLibrary;
use crate::postgres::authz::load_modes;
use crate::postgres::{PgTenantUnitOfWork, access};

fn port(error: impl std::error::Error + Send + Sync + 'static) -> AuthzPortError {
    AuthzPortError::new(error)
}

/// [`AccessCatalog`] berbasis PostgreSQL. Pool harus terhubung sebagai `ezcbt_app`.
pub struct CedarAccessCatalog {
    uow: PgTenantUnitOfWork,
    library: Arc<PolicyLibrary>,
}

impl CedarAccessCatalog {
    pub fn new(pool: PgPool, library: Arc<PolicyLibrary>) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
            library,
        }
    }
}

impl AccessCatalog for CedarAccessCatalog {
    async fn roles(&self, tenant: TenantId) -> Result<Vec<RoleDetail>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let roles = access::roles(&mut tx).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(roles)
    }

    async fn assignments(
        &self,
        tenant: TenantId,
        filter: AssignmentFilter,
        after: Option<&AssignmentKey>,
        limit: u32,
    ) -> Result<Vec<AssignmentRow>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = access::assignments(&mut tx, filter, after, limit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows)
    }

    async fn assignment(
        &self,
        tenant: TenantId,
        id: RoleAssignmentId,
    ) -> Result<Option<AssignmentRow>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = access::assignment(&mut tx, id).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(row)
    }

    async fn constraints(&self, tenant: TenantId) -> Result<Constraints, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let constraints = access::constraints(&mut tx).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(constraints)
    }

    async fn policies(&self, tenant: TenantId) -> Result<Vec<PolicyState>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let modes = load_modes(&mut tx).await.map_err(port)?;
        let mut params = access::policy_params(&mut tx).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(self.library.states(&modes, &mut params))
    }
}
