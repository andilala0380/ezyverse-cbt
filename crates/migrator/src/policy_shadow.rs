//! `ezcbt-migrator policy-shadow` (ADR-0037, PRD 3.8): platform mengembalikan satu kebijakan satu
//! sekolah ke `shadow` tanpa deploy. Impersonasi tidak dapat melakukannya (ABAC-04). Dicatat di
//! `audit_logs` tenant dengan aktor sistem.

use std::sync::Arc;

use application::authz::{SetPolicyModeCmd, set_policy_mode};
use application::ports::authz::AuthzEpochs as _;
use domain::audit::Actor;
use domain::authz::policy::PolicyMode;
use domain::tenant::TenantId;
use infrastructure::cedar::PolicyLibrary;
use infrastructure::postgres::{PgAuthzEpochs, PgPolicyModeStore};
use shared::error::AppError;
use sqlx::PgPool;
use uuid::Uuid;

pub const USAGE: &str = "penggunaan: ezcbt-migrator policy-shadow <tenant_id> <policy_id> \
     (misalnya ABAC-05)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub tenant: TenantId,
    pub policy_id: String,
}

#[derive(Debug, thiserror::Error)]
pub enum PolicyShadowError {
    #[error("{USAGE}")]
    Usage,
    #[error("tenant tidak dikenal: {0}")]
    UnknownTenant(TenantId),
    #[error("kebijakan tidak dikenal: {0}")]
    UnknownPolicy(String),
    #[error("kebijakan terkunci `enforce`: {0}")]
    Locked(String),
    #[error("galat internal")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Argumen setelah `policy-shadow`.
pub fn parse(args: &[String]) -> Result<Target, PolicyShadowError> {
    let [tenant, policy_id] = args else {
        return Err(PolicyShadowError::Usage);
    };
    Ok(Target {
        tenant: Uuid::parse_str(tenant)
            .map(TenantId::from_uuid)
            .map_err(|_| PolicyShadowError::Usage)?,
        policy_id: policy_id.clone(),
    })
}

/// Pool harus terhubung sebagai `ezcbt_app`. Mengembalikan ringkasan untuk stdout.
pub async fn run(
    pool: PgPool,
    library: Arc<PolicyLibrary>,
    target: Target,
) -> Result<String, PolicyShadowError> {
    let Target { tenant, policy_id } = target;
    let tenants = PgAuthzEpochs::new(pool.clone())
        .tenants()
        .await
        .map_err(|error| PolicyShadowError::Internal(error.into()))?;
    if !tenants.contains(&tenant) {
        return Err(PolicyShadowError::UnknownTenant(tenant));
    }
    let cmd = SetPolicyModeCmd {
        tenant,
        actor: Actor::System,
        policy_id: policy_id.clone(),
        mode: PolicyMode::Shadow,
        ip: None,
    };
    match set_policy_mode(&PgPolicyModeStore::new(pool, library), cmd).await {
        Ok(true) => Ok(format!("{policy_id} tenant {tenant}: shadow")),
        Ok(false) => Ok(format!("{policy_id} tenant {tenant}: sudah shadow")),
        Err(AppError::Forbidden { .. }) => Err(PolicyShadowError::Locked(policy_id)),
        Err(AppError::NotFound { .. }) => Err(PolicyShadowError::UnknownPolicy(policy_id)),
        Err(error) => Err(PolicyShadowError::Internal(error.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TENANT: &str = "0193a000-0000-7000-8000-00000000a001";

    fn parsed(args: &[&str]) -> Option<Target> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        parse(&args).ok()
    }

    #[test]
    fn argumen_harus_tenant_dan_kebijakan() {
        let target = parsed(&[TENANT, "ABAC-05"]).expect("sah");
        assert_eq!(target.tenant.to_string(), TENANT);
        assert_eq!(target.policy_id, "ABAC-05");
        for args in [
            &[][..],
            &[TENANT],
            &["sekolah-a", "ABAC-05"],
            &[TENANT, "ABAC-05", "enforce"],
        ] {
            assert_eq!(parsed(args), None, "{args:?}");
        }
    }
}
