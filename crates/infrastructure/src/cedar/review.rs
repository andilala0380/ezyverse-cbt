//! [`AccessReview`] (BE §9.10; Q-080 s.d. Q-083): query tinjauan dari
//! [`crate::postgres::authz_review`], kebijakan pembatas dari [`PolicyLibrary`], dan simulasi lewat
//! jalur keputusan yang sama dengan [`super::CedarAuthorizer`], tanpa cache izin dan tanpa menulis
//! log keputusan atau divergensi.

use std::sync::Arc;

use application::ports::authz::{Action, AuthzPortError, Principal, Resource};
use application::ports::review::{
    AccessReview, Divergence, DivergenceFilter, DivergenceKey, Holder, HolderKey,
    RestrictingPolicy, Simulation, UserAccess,
};
use domain::identity::UserId;
use domain::tenant::TenantId;
use sqlx::PgPool;

use super::PolicyLibrary;
use super::authorizer::environment;
use super::decision::{DecisionInput, evaluate};
use crate::postgres::PgTenantUnitOfWork;
use crate::postgres::authz::{load_modes, load_permissions, tenant_state};
use crate::postgres::authz_review::{self, RoleGraph};

fn port(error: impl std::error::Error + Send + Sync + 'static) -> AuthzPortError {
    AuthzPortError::new(error)
}

/// [`AccessReview`] berbasis PostgreSQL dan Cedar. Pool harus terhubung sebagai `ezcbt_app`.
pub struct CedarAccessReview {
    uow: PgTenantUnitOfWork,
    library: Arc<PolicyLibrary>,
    engine: cedar_policy::Authorizer,
}

impl CedarAccessReview {
    pub fn new(pool: PgPool, library: Arc<PolicyLibrary>) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
            library,
            engine: cedar_policy::Authorizer::new(),
        }
    }
}

impl AccessReview for CedarAccessReview {
    async fn holders(
        &self,
        tenant: TenantId,
        permission: &str,
        after: Option<&HolderKey>,
        limit: u32,
    ) -> Result<Vec<Holder>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let graph = RoleGraph::load(&mut tx).await.map_err(port)?;
        let rows = authz_review::holders(&mut tx, &graph, permission, after, limit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows)
    }

    async fn restricting(
        &self,
        tenant: TenantId,
        action: Action,
    ) -> Result<Vec<RestrictingPolicy>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let modes = load_modes(&mut tx).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(self.library.restricting(action, &modes))
    }

    async fn user_access(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> Result<Option<UserAccess>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let graph = RoleGraph::load(&mut tx).await.map_err(port)?;
        let access = authz_review::user_access(&mut tx, &graph, user)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(access)
    }

    async fn user_exists(&self, tenant: TenantId, user: UserId) -> Result<bool, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let exists = authz_review::user_exists(&mut tx, user)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(exists)
    }

    async fn simulate(
        &self,
        who: &Principal,
        action: Action,
        resource: &Resource,
    ) -> Result<Simulation, AuthzPortError> {
        let mut tx = self.uow.begin(who.tenant).await.map_err(port)?;
        let state = tenant_state(&mut tx, who.session).await.map_err(port)?;
        let permissions = load_permissions(&mut tx, who.user, who.session, &state)
            .await
            .map_err(port)?;
        let modes = load_modes(&mut tx).await.map_err(port)?;
        let environment = environment(&mut tx, state, action, resource)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        let policies = self.library.compose(&modes).map_err(port)?;
        let input = DecisionInput {
            principal: who,
            permissions: &permissions,
            action,
            resource,
            environment: &environment,
        };
        let evaluation = evaluate(&self.engine, &policies, &input);
        Ok(Simulation {
            allowed: evaluation.enforce.allowed,
            rbac_granted: evaluation.rbac_granted,
            policy_ids: evaluation.enforce.policy_ids,
        })
    }

    async fn divergences(
        &self,
        tenant: TenantId,
        filter: &DivergenceFilter,
        after: Option<&DivergenceKey>,
        limit: u32,
    ) -> Result<Vec<Divergence>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = authz_review::divergences(&mut tx, filter, after, limit)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows)
    }
}
