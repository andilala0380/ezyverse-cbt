//! Peran aktif sesi (BE §9.4; Q-071 s.d. Q-075): `session_active_roles`, `sessions.authz_epoch`,
//! dan resolusi peran aktif lewat [`domain::authz::activation::resolve`].

use std::collections::{BTreeMap, BTreeSet};

use application::ports::audit::AuditEntry;
use application::ports::authz::{
    AuthzPortError, SessionRole, SessionRoleStore, SessionRoles, SetRolesOutcome,
};
use application::ports::identity::Account;
use domain::authz::RoleId;
use domain::authz::activation::{Activation, HeldRole, by_priority, resolve};
use domain::authz::catalog::SUPPORT_ROLE_KEY;
use domain::authz::constraints::{SodKind, SodRule, dsd_violations};
use domain::identity::{SessionId, UserId, UserRole, UserStatus};
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::{PgTenantUnitOfWork, TenantTx};

/// Peran yang ditugaskan dan sedang berlaku, dengan nama untuk respons.
#[derive(Debug, Clone)]
pub struct HeldRoleRow {
    pub role: HeldRole,
    pub name: String,
}

/// Peran yang berlaku, pilihan sesi, dan peran aktif hasil resolusi.
#[derive(Debug, Clone)]
pub struct SessionActivation {
    pub held: Vec<HeldRoleRow>,
    pub activation: Activation,
}

impl SessionActivation {
    /// Peran sesi urut prioritas (Q-072).
    pub fn view(&self) -> SessionRoles {
        let held: Vec<HeldRole> = self.held.iter().map(|row| row.role.clone()).collect();
        let names: BTreeMap<RoleId, &str> = self
            .held
            .iter()
            .map(|row| (row.role.id, row.name.as_str()))
            .collect();
        SessionRoles {
            roles: by_priority(&held)
                .into_iter()
                .map(|role| SessionRole {
                    id: role.id,
                    key: role.key.clone(),
                    name: names.get(&role.id).copied().unwrap_or_default().to_owned(),
                    active: self.activation.active.contains(&role.id),
                })
                .collect(),
            role_switch_required: self.activation.role_switch_required,
        }
    }

    fn active_keys(&self) -> Vec<&str> {
        let mut keys: Vec<&str> = self
            .held
            .iter()
            .filter(|row| self.activation.active.contains(&row.role.id))
            .map(|row| row.role.key.as_str())
            .collect();
        keys.sort_unstable();
        keys
    }
}

fn to_u32(value: impl TryInto<u32, Error = std::num::TryFromIntError>) -> Result<u32, sqlx::Error> {
    value
        .try_into()
        .map_err(|err| sqlx::Error::Decode(Box::new(err)))
}

/// Aturan DSD yang aktif di tenant `tx`.
async fn dsd_rules(tx: &mut TenantTx<'_>) -> Result<Vec<SodRule>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT id, role_ids, max_count FROM sod_constraints
          WHERE tenant_id = $1 AND enabled AND kind = 'dsd'",
        tx.tenant_id().as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(SodRule {
                id: row.id,
                kind: SodKind::Dsd,
                role_ids: row.role_ids.into_iter().map(RoleId::from_uuid).collect(),
                max_count: to_u32(row.max_count)?,
            })
        })
        .collect()
}

/// Peran aktif sesi `session` milik `user` saat ini (BE §9.4, Q-074).
pub async fn session_activation(
    tx: &mut TenantTx<'_>,
    user: UserId,
    session: SessionId,
) -> Result<SessionActivation, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let rows = sqlx::query!(
        r#"SELECT r.id, r.key, r.name,
                  (SELECT count(*) FROM role_closure c
                    WHERE c.tenant_id = r.tenant_id AND c.ancestor_id = r.id
                      AND c.descendant_id <> r.id) AS "juniors!"
             FROM roles r
            WHERE r.tenant_id = $1
              AND EXISTS (SELECT 1 FROM user_role_assignments a
                           WHERE a.tenant_id = $1 AND a.user_id = $2 AND a.role_id = r.id
                             AND a.valid_from <= now()
                             AND (a.valid_until IS NULL OR a.valid_until > now()))"#,
        tenant,
        user.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;
    let held = rows
        .into_iter()
        .map(|row| {
            Ok(HeldRoleRow {
                role: HeldRole {
                    id: RoleId::from_uuid(row.id),
                    key: row.key,
                    juniors: to_u32(row.juniors)?,
                },
                name: row.name,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    let choices: BTreeMap<RoleId, bool> = sqlx::query!(
        "SELECT role_id, active FROM session_active_roles
          WHERE tenant_id = $1 AND session_id = $2",
        tenant,
        session.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?
    .into_iter()
    .map(|row| (RoleId::from_uuid(row.role_id), row.active))
    .collect();
    let rules = dsd_rules(tx).await?;
    let roles: Vec<HeldRole> = held.iter().map(|row| row.role.clone()).collect();
    let activation = resolve(&roles, &choices, &rules);
    Ok(SessionActivation { held, activation })
}

/// [`SessionRoleStore`]. Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgSessionRoleStore {
    uow: PgTenantUnitOfWork,
}

impl PgSessionRoleStore {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

fn port(error: impl std::error::Error + Send + Sync + 'static) -> AuthzPortError {
    AuthzPortError::new(error)
}

impl SessionRoleStore for PgSessionRoleStore {
    async fn resolve(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> Result<SessionRoles, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let activation = session_activation(&mut tx, user, session)
            .await
            .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(activation.view())
    }

    async fn set(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
        roles: &BTreeSet<RoleId>,
        audit: &AuditEntry,
    ) -> Result<SetRolesOutcome, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let outcome = set_in(&mut tx, user, session, roles, audit)
            .await
            .map_err(port)?;
        if matches!(outcome, SetRolesOutcome::Updated(_)) {
            tx.commit().await.map_err(port)?;
        } else {
            tx.rollback().await.map_err(port)?;
        }
        Ok(outcome)
    }

    async fn account(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> Result<Option<Account>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query!(
            "SELECT id, username, role, status FROM users WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            user.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        row.map(|row| {
            Ok(Account {
                id: UserId::from_uuid(row.id),
                username: row.username,
                role: UserRole::parse(&row.role).map_err(port)?,
                status: UserStatus::parse(&row.status).map_err(port)?,
            })
        })
        .transpose()
    }

    async fn support_role(&self, tenant: TenantId) -> Result<Option<SessionRole>, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let row = sqlx::query!(
            "SELECT id, key, name FROM roles WHERE tenant_id = $1 AND key = $2 AND is_system",
            tenant.as_uuid(),
            SUPPORT_ROLE_KEY
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(row.map(|row| SessionRole {
            id: RoleId::from_uuid(row.id),
            key: row.key,
            name: row.name,
            active: true,
        }))
    }
}

async fn set_in(
    tx: &mut TenantTx<'_>,
    user: UserId,
    session: SessionId,
    roles: &BTreeSet<RoleId>,
    audit: &AuditEntry,
) -> Result<SetRolesOutcome, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    // Pilihan satu sesi diserialkan oleh kunci baris sesi.
    let owner = sqlx::query_scalar!(
        "SELECT user_id FROM sessions
          WHERE tenant_id = $1 AND id = $2 AND revoked_at IS NULL
          FOR UPDATE",
        tenant,
        session.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await?;
    if owner != Some(user.as_uuid()) {
        return Ok(SetRolesOutcome::SessionNotFound);
    }
    let before = session_activation(tx, user, session).await?;
    let held: BTreeSet<RoleId> = before.held.iter().map(|row| row.role.id).collect();
    if !roles.is_subset(&held) {
        return Ok(SetRolesOutcome::InvalidRole);
    }
    let rules = dsd_rules(tx).await?;
    if let Some(rule) = dsd_violations(roles, &rules).first() {
        return Ok(SetRolesOutcome::Dsd {
            constraint_id: rule.id,
        });
    }

    let (ids, active): (Vec<Uuid>, Vec<bool>) = held
        .iter()
        .map(|role| (role.as_uuid(), roles.contains(role)))
        .unzip();
    sqlx::query!(
        "DELETE FROM session_active_roles WHERE tenant_id = $1 AND session_id = $2",
        tenant,
        session.as_uuid()
    )
    .execute(tx.conn())
    .await?;
    sqlx::query!(
        "INSERT INTO session_active_roles (tenant_id, session_id, role_id, active)
         SELECT $1, $2, role_id, active FROM unnest($3::uuid[], $4::bool[]) AS c(role_id, active)",
        tenant,
        session.as_uuid(),
        &ids,
        &active
    )
    .execute(tx.conn())
    .await?;
    sqlx::query!(
        "UPDATE sessions SET authz_epoch = authz_epoch + 1 WHERE tenant_id = $1 AND id = $2",
        tenant,
        session.as_uuid()
    )
    .execute(tx.conn())
    .await?;

    let after = session_activation(tx, user, session).await?;
    let mut audit = audit.clone();
    audit
        .details
        .insert("previous_roles".to_owned(), json!(before.active_keys()));
    audit
        .details
        .insert("roles".to_owned(), json!(after.active_keys()));
    insert_audit_entry(tx, &audit).await?;
    Ok(SetRolesOutcome::Updated(after.view()))
}
