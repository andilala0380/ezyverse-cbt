//! `roles`, `role_hierarchy`, `role_closure`, `role_permissions`, dan `user_role_assignments`
//! (BE §9.2, §9.3) lewat [`TenantTx`].
//!
//! Perubahan hierarki dan seed per tenant diserialkan dengan advisory lock transaksi, sehingga
//! pemeriksaan siklus dan pembaruan `role_closure` tidak berpacu dengan transaksi lain. Setiap
//! peran punya baris `role_closure` diri sendiri (depth 0); pembuat peran wajib menulisnya.

use application::ports::audit::AuditEntry;
use application::ports::rbac::{AddParentOutcome, RbacPortError, RbacStore, SeedOutcome};
use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::catalog::SystemRoleDef;
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::{PgTenantUnitOfWork, TenantTx};

/// [`RbacStore`]. Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgRbacStore {
    uow: PgTenantUnitOfWork,
}

impl PgRbacStore {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

/// Mengunci perubahan RBAC tenant `tx` sampai transaksi selesai.
async fn lock_tenant_rbac(tx: &mut TenantTx<'_>) -> Result<(), sqlx::Error> {
    let key = format!("rbac:{}", tx.tenant_id());
    sqlx::query!(
        r#"SELECT 1 AS "locked!" FROM pg_advisory_xact_lock(hashtextextended($1, 0))"#,
        key
    )
    .fetch_one(tx.conn())
    .await
    .map(|_| ())
}

/// Menambah sisi `senior` → `junior` dan jalur barunya di `role_closure`. `false` bila sisi
/// sudah ada. Pemanggil memegang [`lock_tenant_rbac`] dan sudah memastikan tidak ada siklus.
async fn insert_edge(
    tx: &mut TenantTx<'_>,
    senior: Uuid,
    junior: Uuid,
) -> Result<bool, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let inserted = sqlx::query!(
        "INSERT INTO role_hierarchy (tenant_id, senior_id, junior_id) VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
        tenant,
        senior,
        junior
    )
    .execute(tx.conn())
    .await?
    .rows_affected();
    if inserted == 0 {
        return Ok(false);
    }
    // Setiap leluhur senior (termasuk dirinya) kini mencapai setiap keturunan junior (termasuk
    // dirinya); depth disimpan sebagai jalur terpendek.
    sqlx::query!(
        "INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth)
         SELECT $1, a.ancestor_id, d.descendant_id, min(a.depth + 1 + d.depth)
           FROM role_closure a
           JOIN role_closure d ON d.tenant_id = a.tenant_id
          WHERE a.tenant_id = $1 AND a.descendant_id = $2 AND d.ancestor_id = $3
          GROUP BY a.ancestor_id, d.descendant_id
         ON CONFLICT (tenant_id, ancestor_id, descendant_id)
         DO UPDATE SET depth = EXCLUDED.depth WHERE role_closure.depth > EXCLUDED.depth",
        tenant,
        senior,
        junior
    )
    .execute(tx.conn())
    .await?;
    Ok(true)
}

async fn role_id_by_key(tx: &mut TenantTx<'_>, key: &str) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM roles WHERE tenant_id = $1 AND key = $2",
        tx.tenant_id().as_uuid(),
        key
    )
    .fetch_optional(tx.conn())
    .await
}

/// Membuat peran sistem `def` bila belum ada, bersama izin bawaan, baris closure diri sendiri, sisi
/// ke juniornya, dan entri audit. `false` bila peran sudah ada (tidak diubah, Q-055).
async fn create_system_role(
    tx: &mut TenantTx<'_>,
    def: &SystemRoleDef,
    actor: Actor,
) -> Result<bool, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let created = sqlx::query_scalar!(
        "INSERT INTO roles (tenant_id, id, key, name, is_system, is_locked)
         VALUES ($1, $2, $3, $4, true, $5)
         ON CONFLICT (tenant_id, key) DO NOTHING
         RETURNING id",
        tenant,
        Uuid::now_v7(),
        def.key(),
        def.name,
        def.is_locked()
    )
    .fetch_optional(tx.conn())
    .await?;
    let Some(id) = created else {
        return Ok(false);
    };
    sqlx::query!(
        "INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth)
         VALUES ($1, $2, $2, 0)",
        tenant,
        id
    )
    .execute(tx.conn())
    .await?;
    let permissions: Vec<String> = def.permissions.iter().map(|&k| k.to_owned()).collect();
    sqlx::query!(
        "INSERT INTO role_permissions (tenant_id, role_id, permission_key)
         SELECT $1, $2, key FROM unnest($3::text[]) AS key",
        tenant,
        id,
        &permissions
    )
    .execute(tx.conn())
    .await?;
    for junior in def.inherits {
        let junior_id = role_id_by_key(tx, junior.as_str())
            .await?
            .ok_or(sqlx::Error::RowNotFound)?;
        insert_edge(tx, id, junior_id).await?;
    }
    let mut entry = AuditEntry::new(actor, AuditAction::AccessManage, None);
    entry.resource_type = Some("role".to_owned());
    entry.resource_id = Some(id.to_string());
    entry.details.insert("key".to_owned(), json!(def.key()));
    entry
        .details
        .insert("permissions".to_owned(), json!(def.permissions));
    insert_audit_entry(tx, &entry).await?;
    Ok(true)
}

/// Penugasan bercakupan `tenant` untuk pengguna yang belum punya penugasan peran `users.role`-nya
/// (Q-056), masing-masing dengan entri audit. Mengembalikan jumlah penugasan baru.
async fn assign_account_roles(tx: &mut TenantTx<'_>, actor: Actor) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"WITH created AS (
               INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type)
               SELECT u.tenant_id, uuidv7(), u.id, r.id, 'tenant'
                 FROM users u
                 JOIN roles r ON r.tenant_id = u.tenant_id AND r.key = u.role AND r.is_system
                WHERE u.tenant_id = $1
                  AND NOT EXISTS (SELECT 1 FROM user_role_assignments a
                                   WHERE a.tenant_id = u.tenant_id AND a.user_id = u.id
                                     AND a.role_id = r.id)
               RETURNING id, user_id, role_id
           ), audited AS (
               INSERT INTO audit_logs (tenant_id, id, actor_kind, actor_id, action, resource_type,
                                       resource_id, details)
               SELECT $1, uuidv7(), $2, $3, $4, 'user_role_assignment', c.id::text,
                      jsonb_build_object('user_id', c.user_id, 'role_id', c.role_id,
                                         'scope_type', 'tenant')
                 FROM created c
           )
           SELECT count(*) AS "count!" FROM created"#,
        tx.tenant_id().as_uuid(),
        actor.kind(),
        actor.id().map(|id| id.as_uuid()),
        AuditAction::AccessManage.as_str()
    )
    .fetch_one(tx.conn())
    .await
}

impl RbacStore for PgRbacStore {
    async fn seed_system_roles(
        &self,
        tenant: TenantId,
        roles: &'static [SystemRoleDef],
        actor: Actor,
    ) -> Result<SeedOutcome, RbacPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(RbacPortError::new)?;
        lock_tenant_rbac(&mut tx)
            .await
            .map_err(RbacPortError::new)?;
        let mut outcome = SeedOutcome::default();
        for def in roles {
            if create_system_role(&mut tx, def, actor)
                .await
                .map_err(RbacPortError::new)?
            {
                outcome.roles_created += 1;
            }
        }
        let assigned = assign_account_roles(&mut tx, actor)
            .await
            .map_err(RbacPortError::new)?;
        outcome.assignments_created = usize::try_from(assigned).map_err(RbacPortError::new)?;
        tx.commit().await.map_err(RbacPortError::new)?;
        Ok(outcome)
    }

    async fn add_role_parent(
        &self,
        tenant: TenantId,
        senior: RoleId,
        junior: RoleId,
        audit: &AuditEntry,
    ) -> Result<AddParentOutcome, RbacPortError> {
        let (senior, junior) = (senior.as_uuid(), junior.as_uuid());
        let mut tx = self.uow.begin(tenant).await.map_err(RbacPortError::new)?;
        let outcome = add_parent_in(&mut tx, senior, junior, audit)
            .await
            .map_err(RbacPortError::new)?;
        if outcome == AddParentOutcome::Added {
            tx.commit().await.map_err(RbacPortError::new)?;
        } else {
            tx.rollback().await.map_err(RbacPortError::new)?;
        }
        Ok(outcome)
    }
}

async fn add_parent_in(
    tx: &mut TenantTx<'_>,
    senior: Uuid,
    junior: Uuid,
    audit: &AuditEntry,
) -> Result<AddParentOutcome, sqlx::Error> {
    lock_tenant_rbac(tx).await?;
    let tenant = tx.tenant_id().as_uuid();
    let found = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM roles WHERE tenant_id = $1 AND id IN ($2, $3)"#,
        tenant,
        senior,
        junior
    )
    .fetch_one(tx.conn())
    .await?;
    let expected = if senior == junior { 1 } else { 2 };
    if found != expected {
        return Ok(AddParentOutcome::RoleNotFound);
    }
    // Siklus bila junior sudah mewarisi senior (termasuk junior = senior lewat baris depth 0).
    let cycle = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM role_closure
                           WHERE tenant_id = $1 AND ancestor_id = $2 AND descendant_id = $3)
           AS "cycle!""#,
        tenant,
        junior,
        senior
    )
    .fetch_one(tx.conn())
    .await?;
    if cycle {
        return Ok(AddParentOutcome::Cycle);
    }
    if !insert_edge(tx, senior, junior).await? {
        return Ok(AddParentOutcome::AlreadyExists);
    }
    insert_audit_entry(tx, audit).await?;
    Ok(AddParentOutcome::Added)
}
