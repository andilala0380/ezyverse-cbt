//! `roles`, `role_hierarchy`, `role_closure`, `role_permissions`, `user_role_assignments`,
//! `sod_constraints`, dan `role_cardinality` (BE §9.2, §9.3, §9.5) lewat [`TenantTx`].
//!
//! Seed, perubahan hierarki, penugasan, pencabutan, dan perubahan batasan per tenant diserialkan
//! dengan advisory lock transaksi (pengganti `SELECT … FOR UPDATE` BE §9.5, yang butuh hak
//! `UPDATE`), sehingga pemeriksaan siklus, SSD, dan kardinalitas tidak berpacu dengan transaksi
//! lain. Setiap
//! peran punya baris `role_closure` diri sendiri (depth 0); pembuat peran wajib menulisnya.
//!
//! Setiap perubahan yang di-commit menaikkan `tenants.authz_epoch` dalam transaksi yang sama
//! (BE §9.8, Q-064), sehingga cache izin dan PolicySet tenant dihitung ulang.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use application::ports::audit::AuditEntry;
use application::ports::rbac::{
    AddParentOutcome, AssignOutcome, NewAssignment, RbacPortError, RbacStore, RevokeOutcome,
    SeedOutcome, SetMaxOutcome, SetPermissionsOutcome,
};
use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::{
    SUPPORT_ROLE_KEY, SUPPORT_ROLE_NAME, SystemRoleDef, locked_change, support_permissions,
};
use domain::authz::constraints::{
    CONFLICT_OF_INTEREST_ROLES, CardinalityRule, SYSTEM_CARDINALITY, SYSTEM_SSD_MAX_COUNT, SodKind,
    SodRule, ssd_violation, system_ssd_pairs,
};
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::UserRole;
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::authz::bump_epoch;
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
pub(super) async fn lock_tenant_rbac(tx: &mut TenantTx<'_>) -> Result<(), sqlx::Error> {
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

pub(super) async fn role_id_by_key(
    tx: &mut TenantTx<'_>,
    key: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM roles WHERE tenant_id = $1 AND key = $2",
        tx.tenant_id().as_uuid(),
        key
    )
    .fetch_optional(tx.conn())
    .await
}

/// Peran sistem yang di-seed: peran akun (`users.role`) dan peran Support (Q-101).
struct SeedRole<'a> {
    key: &'a str,
    name: &'a str,
    is_locked: bool,
    permissions: Vec<&'static str>,
    juniors: Vec<&'static str>,
}

impl SeedRole<'_> {
    fn account(def: &SystemRoleDef) -> SeedRole<'static> {
        SeedRole {
            key: def.key(),
            name: def.name,
            is_locked: def.is_locked(),
            permissions: def.permissions.to_vec(),
            juniors: def.inherits.iter().map(|role| role.as_str()).collect(),
        }
    }

    /// Peran Support: terkunci (tidak dapat diwarisi peran kustom) dan tanpa junior.
    fn support() -> SeedRole<'static> {
        SeedRole {
            key: SUPPORT_ROLE_KEY,
            name: SUPPORT_ROLE_NAME,
            is_locked: true,
            permissions: support_permissions(),
            juniors: Vec::new(),
        }
    }
}

/// Membuat peran sistem `def` bila belum ada, bersama izin bawaan, baris closure diri sendiri, sisi
/// ke juniornya, dan entri audit. `false` bila peran sudah ada (tidak diubah, Q-055).
async fn create_system_role(
    tx: &mut TenantTx<'_>,
    def: &SeedRole<'_>,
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
        def.key,
        def.name,
        def.is_locked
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
    for junior in &def.juniors {
        let junior_id = role_id_by_key(tx, junior)
            .await?
            .ok_or(sqlx::Error::RowNotFound)?;
        insert_edge(tx, id, junior_id).await?;
    }
    let mut entry = AuditEntry::new(actor, AuditAction::AccessManage, None);
    entry.resource_type = Some("role".to_owned());
    entry.resource_id = Some(id.to_string());
    entry.details.insert("key".to_owned(), json!(def.key));
    entry
        .details
        .insert("permissions".to_owned(), json!(def.permissions));
    insert_audit_entry(tx, &entry).await?;
    Ok(true)
}

/// Seed peran sistem `roles` dan peran Support, penugasan peran akun, dan batasan sistem di `tx`
/// (lihat [`RbacStore::seed_system_roles`]). Dipakai juga provisioning tenant (F0-18).
pub(super) async fn seed_in(
    tx: &mut TenantTx<'_>,
    roles: &[SystemRoleDef],
    actor: Actor,
) -> Result<SeedOutcome, SeedError> {
    lock_tenant_rbac(tx).await?;
    let mut outcome = SeedOutcome::default();
    let seeds = roles
        .iter()
        .map(SeedRole::account)
        .chain(std::iter::once(SeedRole::support()));
    for def in seeds {
        if create_system_role(tx, &def, actor).await? {
            outcome.roles_created += 1;
        }
    }
    outcome.assignments_created = usize::try_from(assign_account_roles(tx, actor).await?)?;
    outcome.constraints_created = usize::try_from(seed_system_constraints(tx, actor).await?)?;
    mark_primary_admin(tx).await?;
    if outcome != SeedOutcome::default() {
        bump_epoch(tx).await?;
    }
    Ok(outcome)
}

/// Admin utama (SET-05, Q-142): `admin_sekolah` tertua, bila tenant belum punya. Saat provisioning
/// itu admin pertama yang baru dibuat. Tidak memengaruhi izin, jadi `authz_epoch` tidak naik.
async fn mark_primary_admin(tx: &mut TenantTx<'_>) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET is_primary = true
          WHERE tenant_id = $1
            AND id = (SELECT id FROM users
                       WHERE tenant_id = $1 AND role = $2
                       ORDER BY created_at, id LIMIT 1)
            AND NOT EXISTS (SELECT 1 FROM users WHERE tenant_id = $1 AND is_primary)",
        tx.tenant_id().as_uuid(),
        UserRole::AdminSekolah.as_str()
    )
    .execute(tx.conn())
    .await?;
    Ok(())
}

/// Galat [`seed_in`].
#[derive(Debug, thiserror::Error)]
pub(super) enum SeedError {
    #[error(transparent)]
    Sql(#[from] sqlx::Error),
    #[error("jumlah baris seed di luar jangkauan")]
    Count(#[from] std::num::TryFromIntError),
}

/// `true` bila salah satu `roles` adalah peran Support (Q-101).
async fn has_platform_role(tx: &mut TenantTx<'_>, roles: &[Uuid]) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM roles
                           WHERE tenant_id = $1 AND id = ANY($2) AND is_system AND key = $3)
           AS "exists!""#,
        tx.tenant_id().as_uuid(),
        roles,
        SUPPORT_ROLE_KEY
    )
    .fetch_one(tx.conn())
    .await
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
        actor.id(),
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
        let outcome = seed_in(&mut tx, roles, actor)
            .await
            .map_err(RbacPortError::new)?;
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
        finish(tx, outcome == AddParentOutcome::Added).await?;
        Ok(outcome)
    }

    async fn assign_role(
        &self,
        tenant: TenantId,
        assignment: &NewAssignment,
        audit: &AuditEntry,
    ) -> Result<AssignOutcome, RbacPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(RbacPortError::new)?;
        let outcome = assign_in(&mut tx, assignment, audit)
            .await
            .map_err(RbacPortError::new)?;
        finish(tx, outcome == AssignOutcome::Assigned).await?;
        Ok(outcome)
    }

    async fn revoke_role(
        &self,
        tenant: TenantId,
        assignment: RoleAssignmentId,
        audit: &AuditEntry,
    ) -> Result<RevokeOutcome, RbacPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(RbacPortError::new)?;
        let outcome = revoke_in(&mut tx, assignment, audit)
            .await
            .map_err(RbacPortError::new)?;
        finish(tx, outcome == RevokeOutcome::Revoked).await?;
        Ok(outcome)
    }

    async fn set_role_max_active(
        &self,
        tenant: TenantId,
        role: RoleId,
        max_active: Option<NonZeroU32>,
        audit: &AuditEntry,
    ) -> Result<SetMaxOutcome, RbacPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(RbacPortError::new)?;
        let outcome = set_max_in(&mut tx, role.as_uuid(), max_active, audit)
            .await
            .map_err(RbacPortError::new)?;
        finish(tx, outcome == SetMaxOutcome::Updated).await?;
        Ok(outcome)
    }

    async fn set_role_permissions(
        &self,
        tenant: TenantId,
        role: RoleId,
        permissions: &BTreeSet<&'static str>,
        audit: &AuditEntry,
    ) -> Result<SetPermissionsOutcome, RbacPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(RbacPortError::new)?;
        let outcome = set_permissions_in(&mut tx, role.as_uuid(), permissions, audit)
            .await
            .map_err(RbacPortError::new)?;
        finish(tx, matches!(outcome, SetPermissionsOutcome::Updated { .. })).await?;
        Ok(outcome)
    }
}

/// Bila `success`: naikkan `authz_epoch` lalu commit; selain itu rollback (tidak ada perubahan yang
/// tertinggal).
async fn finish(mut tx: TenantTx<'_>, success: bool) -> Result<(), RbacPortError> {
    if success {
        bump_epoch(&mut tx).await.map_err(RbacPortError::new)?;
        tx.commit().await
    } else {
        tx.rollback().await
    }
    .map_err(RbacPortError::new)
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
    if has_platform_role(tx, &[senior, junior]).await? {
        return Ok(AddParentOutcome::PlatformRole);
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

/// Batasan sistem yang belum ada (Q-059, Q-060): SSD {siswa, peran staf} per peran staf dan
/// kardinalitas [`SYSTEM_CARDINALITY`], masing-masing dengan entri audit. Mengembalikan jumlah baris
/// baru. Peran sistem harus sudah ada.
async fn seed_system_constraints(tx: &mut TenantTx<'_>, actor: Actor) -> Result<i64, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let staff: Vec<String> = system_ssd_pairs()
        .map(|(_, staff)| staff.as_str().to_owned())
        .collect();
    let max_count = to_i32(SYSTEM_SSD_MAX_COUNT)?;
    let mut created = sqlx::query_scalar!(
        r#"WITH pairs AS (
               SELECT s.id AS student_id, r.id AS staff_id
                 FROM roles s
                 JOIN roles r ON r.tenant_id = s.tenant_id
                WHERE s.tenant_id = $1 AND s.key = $2 AND r.key = ANY($3)
           ), created AS (
               INSERT INTO sod_constraints (tenant_id, id, kind, role_ids, max_count, enabled,
                                            is_system)
               SELECT $1, uuidv7(), 'ssd', ARRAY[p.student_id, p.staff_id], $4::int, true, true
                 FROM pairs p
                WHERE NOT EXISTS (SELECT 1 FROM sod_constraints c
                                   WHERE c.tenant_id = $1 AND c.kind = 'ssd' AND c.is_system
                                     AND c.role_ids @> ARRAY[p.student_id, p.staff_id]
                                     AND c.role_ids <@ ARRAY[p.student_id, p.staff_id])
               RETURNING id, role_ids, max_count
           ), audited AS (
               INSERT INTO audit_logs (tenant_id, id, actor_kind, actor_id, action, resource_type,
                                       resource_id, details)
               SELECT $1, uuidv7(), $5, $6, $7, 'sod_constraint', c.id::text,
                      jsonb_build_object('kind', 'ssd', 'role_ids', c.role_ids,
                                         'max_count', c.max_count)
                 FROM created c
           )
           SELECT count(*) AS "count!" FROM created"#,
        tenant,
        UserRole::Siswa.as_str(),
        &staff,
        max_count,
        actor.kind(),
        actor.id(),
        AuditAction::AccessManage.as_str()
    )
    .fetch_one(tx.conn())
    .await?;
    for (role, rule) in SYSTEM_CARDINALITY {
        created += sqlx::query_scalar!(
            r#"WITH created AS (
                   INSERT INTO role_cardinality (tenant_id, role_id, min_active, max_active)
                   SELECT $1, r.id, $3::int, $4::int FROM roles r
                    WHERE r.tenant_id = $1 AND r.key = $2
                   ON CONFLICT DO NOTHING
                   RETURNING role_id, min_active, max_active
               ), audited AS (
                   INSERT INTO audit_logs (tenant_id, id, actor_kind, actor_id, action,
                                           resource_type, resource_id, details)
                   SELECT $1, uuidv7(), $5, $6, $7, 'role_cardinality', c.role_id::text,
                          jsonb_build_object('min_active', c.min_active,
                                             'max_active', c.max_active)
                     FROM created c
               )
               SELECT count(*) AS "count!" FROM created"#,
            tenant,
            role.as_str(),
            to_i32(rule.min_active)?,
            rule.max_active.map(|m| to_i32(m.get())).transpose()?,
            actor.kind(),
            actor.id(),
            AuditAction::AccessManage.as_str()
        )
        .fetch_one(tx.conn())
        .await?;
    }
    created += seed_conflict_of_interest(tx, actor).await?;
    Ok(created)
}

/// Baris SSD sistem konflik kepentingan (Q-129): satu per tenant, `enabled = false`, dikenali
/// sebagai SSD sistem tanpa peran Siswa. Mengembalikan jumlah baris baru (0 atau 1).
async fn seed_conflict_of_interest(
    tx: &mut TenantTx<'_>,
    actor: Actor,
) -> Result<i64, sqlx::Error> {
    let (author, proctor) = CONFLICT_OF_INTEREST_ROLES;
    sqlx::query_scalar!(
        r#"WITH pair AS (
               SELECT a.id AS author_id, p.id AS proctor_id
                 FROM roles a
                 JOIN roles p ON p.tenant_id = a.tenant_id AND p.key = $3 AND p.is_system
                WHERE a.tenant_id = $1 AND a.key = $2 AND a.is_system
           ), created AS (
               INSERT INTO sod_constraints (tenant_id, id, kind, role_ids, max_count, enabled,
                                            is_system)
               SELECT $1, uuidv7(), 'ssd', ARRAY[p.author_id, p.proctor_id], $4::int, false, true
                 FROM pair p
                WHERE NOT EXISTS (
                          SELECT 1 FROM sod_constraints c
                           WHERE c.tenant_id = $1 AND c.kind = 'ssd' AND c.is_system
                             AND NOT EXISTS (SELECT 1 FROM roles s
                                              WHERE s.tenant_id = c.tenant_id AND s.is_system
                                                AND s.key = $5 AND s.id = ANY(c.role_ids)))
               RETURNING id, role_ids, max_count, enabled
           ), audited AS (
               INSERT INTO audit_logs (tenant_id, id, actor_kind, actor_id, action, resource_type,
                                       resource_id, details)
               SELECT $1, uuidv7(), $6, $7, $8, 'sod_constraint', c.id::text,
                      jsonb_build_object('kind', 'ssd', 'role_ids', c.role_ids,
                                         'max_count', c.max_count, 'enabled', c.enabled)
                 FROM created c
           )
           SELECT count(*) AS "count!" FROM created"#,
        tx.tenant_id().as_uuid(),
        author.as_str(),
        proctor.as_str(),
        to_i32(SYSTEM_SSD_MAX_COUNT)?,
        UserRole::Siswa.as_str(),
        actor.kind(),
        actor.id(),
        AuditAction::AccessManage.as_str()
    )
    .fetch_one(tx.conn())
    .await
}

/// ID baris SSD konflik kepentingan yang menyala (Q-129), bila ada.
pub(super) async fn conflict_rule(tx: &mut TenantTx<'_>) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT c.id FROM sod_constraints c
          WHERE c.tenant_id = $1 AND c.kind = 'ssd' AND c.is_system AND c.enabled
            AND NOT EXISTS (SELECT 1 FROM roles s
                             WHERE s.tenant_id = c.tenant_id AND s.is_system AND s.key = $2
                               AND s.id = ANY(c.role_ids))
          ORDER BY c.id
          LIMIT 1",
        tx.tenant_id().as_uuid(),
        UserRole::Siswa.as_str()
    )
    .fetch_optional(tx.conn())
    .await
}

fn to_i32(value: u32) -> Result<i32, sqlx::Error> {
    i32::try_from(value).map_err(|err| sqlx::Error::Encode(Box::new(err)))
}

fn to_u32(value: i32) -> Result<u32, sqlx::Error> {
    u32::try_from(value).map_err(|err| sqlx::Error::Decode(Box::new(err)))
}

/// `role_cardinality` peran `role`, bila ada.
pub(super) async fn load_cardinality(
    tx: &mut TenantTx<'_>,
    role: Uuid,
) -> Result<Option<CardinalityRule>, sqlx::Error> {
    let row = sqlx::query!(
        "SELECT min_active, max_active FROM role_cardinality WHERE tenant_id = $1 AND role_id = $2",
        tx.tenant_id().as_uuid(),
        role
    )
    .fetch_optional(tx.conn())
    .await?;
    row.map(|row| {
        Ok(CardinalityRule {
            min_active: to_u32(row.min_active)?,
            max_active: row
                .max_active
                .map(to_u32)
                .transpose()?
                .and_then(NonZeroU32::new),
        })
    })
    .transpose()
}

/// Jumlah pemegang aktif peran `role` (Q-062): pengguna berbeda berstatus `active` dengan
/// penugasan bercakupan `tenant` yang berlaku sekarang. `permanent_only` (untuk `min_active`)
/// hanya menghitung penugasan tanpa `valid_until`.
pub(super) async fn count_active(
    tx: &mut TenantTx<'_>,
    role: Uuid,
    permanent_only: bool,
) -> Result<u64, sqlx::Error> {
    let count = sqlx::query_scalar!(
        r#"SELECT count(DISTINCT a.user_id) AS "count!"
             FROM user_role_assignments a
             JOIN users u ON u.tenant_id = a.tenant_id AND u.id = a.user_id
            WHERE a.tenant_id = $1 AND a.role_id = $2 AND a.scope_type = 'tenant'
              AND u.status = 'active' AND a.valid_from <= now()
              AND (a.valid_until IS NULL OR (NOT $3::bool AND a.valid_until > now()))"#,
        tx.tenant_id().as_uuid(),
        role,
        permanent_only
    )
    .fetch_one(tx.conn())
    .await?;
    u64::try_from(count).map_err(|err| sqlx::Error::Decode(Box::new(err)))
}

/// SSD peran aktif yang memuat peran `role`. Baris konflik kepentingan (SSD sistem tanpa peran
/// Siswa, Q-129) bukan SSD peran dan tidak ikut.
pub(super) async fn ssd_rules(
    tx: &mut TenantTx<'_>,
    role: Uuid,
) -> Result<Vec<SodRule>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT c.id, c.role_ids, c.max_count FROM sod_constraints c
          WHERE c.tenant_id = $1 AND c.enabled AND c.kind = 'ssd' AND $2 = ANY(c.role_ids)
            AND (NOT c.is_system
                 OR EXISTS (SELECT 1 FROM roles s
                             WHERE s.tenant_id = c.tenant_id AND s.is_system AND s.key = $3
                               AND s.id = ANY(c.role_ids)))",
        tx.tenant_id().as_uuid(),
        role,
        UserRole::Siswa.as_str()
    )
    .fetch_all(tx.conn())
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(SodRule {
                id: row.id,
                kind: SodKind::Ssd,
                role_ids: row.role_ids.into_iter().map(RoleId::from_uuid).collect(),
                max_count: to_u32(row.max_count)?,
            })
        })
        .collect()
}

/// `true` bila peran `role` adalah peran sistem Pengawas.
async fn is_proctor_role(tx: &mut TenantTx<'_>, role: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM roles
                           WHERE tenant_id = $1 AND id = $2 AND is_system AND key = $3)
           AS "proctor!""#,
        tx.tenant_id().as_uuid(),
        role,
        CONFLICT_OF_INTEREST_ROLES.1.as_str()
    )
    .fetch_one(tx.conn())
    .await
}

/// Pemeriksaan penugasan bercakupan ujian (PRD 3.4; Q-129): ujian ada dan belum dihapus; cakupan
/// sesi hanya untuk sesi di jadwal ujian; cakupan ruang hanya untuk ruang yang ditempati siswa aktif
/// di kelas peserta yang memenuhi `religion_filter`; Pengawas bukan pemilik paket ujian
/// bila SSD konflik kepentingan menyala. Ujian dibaca tanpa kunci baris: perubahan paket ujian
/// memegang kunci RBAC tenant yang sama, sehingga salah satu melihat hasil yang lain.
async fn exam_scope_check(
    tx: &mut TenantTx<'_>,
    a: &NewAssignment,
) -> Result<Option<AssignOutcome>, sqlx::Error> {
    let Some(exam) = a.scope.exam_id() else {
        return Ok(None);
    };
    let tenant = tx.tenant_id().as_uuid();
    let Some(owner) = sqlx::query_scalar!(
        "SELECT p.owner_id FROM exams e
           JOIN question_packages p ON p.tenant_id = e.tenant_id AND p.id = e.package_id
          WHERE e.tenant_id = $1 AND e.id = $2 AND e.deleted_at IS NULL",
        tenant,
        exam
    )
    .fetch_optional(tx.conn())
    .await?
    else {
        return Ok(Some(AssignOutcome::ExamNotFound));
    };
    if let Some(slot) = a.scope.session_slot_id() {
        let scheduled = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM exam_session_windows
                               WHERE tenant_id = $1 AND exam_id = $2 AND session_slot_id = $3)
               AS "scheduled!""#,
            tenant,
            exam,
            slot
        )
        .fetch_one(tx.conn())
        .await?;
        if !scheduled {
            return Ok(Some(AssignOutcome::PrerequisiteScope));
        }
    }
    if let Some(room) = a.scope.room_id() {
        let occupied = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM students s
                     JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
                     JOIN exam_classes c ON c.tenant_id = s.tenant_id AND c.class_id = s.class_id
                     JOIN exams e ON e.tenant_id = c.tenant_id AND e.id = c.exam_id
                    WHERE s.tenant_id = $1 AND c.exam_id = $2 AND s.room_id = $3
                      AND s.deleted_at IS NULL AND u.status = 'active'
                      AND (e.religion_filter IS NULL OR s.religion = e.religion_filter)
               ) AS "occupied!""#,
            tenant,
            exam,
            room
        )
        .fetch_one(tx.conn())
        .await?;
        if !occupied {
            return Ok(Some(AssignOutcome::PrerequisiteScope));
        }
    }
    if owner == a.user_id.as_uuid()
        && is_proctor_role(tx, a.role_id.as_uuid()).await?
        && let Some(constraint_id) = conflict_rule(tx).await?
    {
        return Ok(Some(AssignOutcome::ConflictOfInterest { constraint_id }));
    }
    Ok(None)
}

/// Cakupan `class`/`subject` merujuk kelas atau mapel tenant ini yang belum dihapus (Q-140).
/// RLS membatasi baris ke tenant transaksi, sehingga rujukan tenant lain sama dengan tidak ada.
/// Seperti prasyarat ujian, rujukan hanya dicek saat penugasan dibuat (Q-129).
async fn master_scope_check(
    tx: &mut TenantTx<'_>,
    a: &NewAssignment,
) -> Result<Option<AssignOutcome>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    if let Some(class) = a.scope.class_id() {
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM classes
                               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL)
               AS "exists!""#,
            tenant,
            class
        )
        .fetch_one(tx.conn())
        .await?;
        if !exists {
            return Ok(Some(AssignOutcome::ClassNotFound));
        }
    }
    if let Some(subject) = a.scope.subject_id() {
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM subjects
                               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL)
               AS "exists!""#,
            tenant,
            subject
        )
        .fetch_one(tx.conn())
        .await?;
        if !exists {
            return Ok(Some(AssignOutcome::SubjectNotFound));
        }
    }
    Ok(None)
}

pub(super) async fn assign_in(
    tx: &mut TenantTx<'_>,
    a: &NewAssignment,
    audit: &AuditEntry,
) -> Result<AssignOutcome, sqlx::Error> {
    lock_tenant_rbac(tx).await?;
    let tenant = tx.tenant_id().as_uuid();
    let (user, role) = (a.user_id.as_uuid(), a.role_id.as_uuid());
    let Some(account) = sqlx::query!(
        "SELECT role, status FROM users WHERE tenant_id = $1 AND id = $2",
        tenant,
        user
    )
    .fetch_optional(tx.conn())
    .await?
    else {
        return Ok(AssignOutcome::UserNotFound);
    };
    let role_exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM roles WHERE tenant_id = $1 AND id = $2) AS "exists!""#,
        tenant,
        role
    )
    .fetch_one(tx.conn())
    .await?;
    if !role_exists {
        return Ok(AssignOutcome::RoleNotFound);
    }
    if has_platform_role(tx, &[role]).await? {
        return Ok(AssignOutcome::PlatformRole);
    }
    // Prasyarat PRD 3.4: cakupan ruang/sesi hanya untuk akun staf aktif.
    if a.scope.requires_active_staff()
        && (account.status != "active" || account.role == UserRole::Siswa.as_str())
    {
        return Ok(AssignOutcome::NotActiveStaff);
    }
    if let Some(outcome) = exam_scope_check(tx, a).await? {
        return Ok(outcome);
    }
    if let Some(outcome) = master_scope_check(tx, a).await? {
        return Ok(outcome);
    }
    // SSD: peran berbeda dari penugasan yang belum kedaluwarsa (Q-060).
    let held: BTreeSet<RoleId> = sqlx::query_scalar!(
        "SELECT DISTINCT role_id FROM user_role_assignments
          WHERE tenant_id = $1 AND user_id = $2 AND (valid_until IS NULL OR valid_until > now())",
        tenant,
        user
    )
    .fetch_all(tx.conn())
    .await?
    .into_iter()
    .map(RoleId::from_uuid)
    .collect();
    let rules = ssd_rules(tx, role).await?;
    if let Some(rule) = ssd_violation(&held, a.role_id, &rules) {
        return Ok(AssignOutcome::Ssd {
            constraint_id: rule.id,
        });
    }
    let cardinality = load_cardinality(tx, role).await?;
    let before = match cardinality {
        Some(_) => count_active(tx, role, false).await?,
        None => 0,
    };
    sqlx::query!(
        "INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type, exam_id,
                                            session_slot_id, room_id, class_id, subject_id,
                                            valid_from, valid_until, granted_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        tenant,
        a.id.as_uuid(),
        user,
        role,
        a.scope.scope_type().as_str(),
        a.scope.exam_id(),
        a.scope.session_slot_id(),
        a.scope.room_id(),
        a.scope.class_id(),
        a.scope.subject_id(),
        a.validity.valid_from(),
        a.validity.valid_until(),
        a.granted_by.map(|id| id.as_uuid())
    )
    .execute(tx.conn())
    .await?;
    if let Some(rule) = cardinality {
        let after = count_active(tx, role, false).await?;
        if rule.check(before, after).is_some() {
            return Ok(AssignOutcome::MaxActive);
        }
    }
    insert_audit_entry(tx, audit).await?;
    Ok(AssignOutcome::Assigned)
}

async fn revoke_in(
    tx: &mut TenantTx<'_>,
    assignment: RoleAssignmentId,
    audit: &AuditEntry,
) -> Result<RevokeOutcome, sqlx::Error> {
    lock_tenant_rbac(tx).await?;
    let tenant = tx.tenant_id().as_uuid();
    let Some(row) = sqlx::query!(
        "SELECT user_id, role_id, scope_type FROM user_role_assignments
          WHERE tenant_id = $1 AND id = $2",
        tenant,
        assignment.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await?
    else {
        return Ok(RevokeOutcome::NotFound);
    };
    let cardinality = load_cardinality(tx, row.role_id).await?;
    let before = match cardinality {
        Some(_) => count_active(tx, row.role_id, true).await?,
        None => 0,
    };
    sqlx::query!(
        "DELETE FROM user_role_assignments WHERE tenant_id = $1 AND id = $2",
        tenant,
        assignment.as_uuid()
    )
    .execute(tx.conn())
    .await?;
    if let Some(rule) = cardinality {
        let after = count_active(tx, row.role_id, true).await?;
        if rule.check(before, after).is_some() {
            return Ok(RevokeOutcome::MinActive);
        }
    }
    let mut entry = audit.clone();
    entry.details.extend([
        ("user_id".to_owned(), json!(row.user_id.to_string())),
        ("role_id".to_owned(), json!(row.role_id.to_string())),
        ("scope_type".to_owned(), json!(row.scope_type)),
    ]);
    insert_audit_entry(tx, &entry).await?;
    Ok(RevokeOutcome::Revoked)
}

async fn set_max_in(
    tx: &mut TenantTx<'_>,
    role: Uuid,
    max_active: Option<NonZeroU32>,
    audit: &AuditEntry,
) -> Result<SetMaxOutcome, sqlx::Error> {
    lock_tenant_rbac(tx).await?;
    let tenant = tx.tenant_id().as_uuid();
    let role_exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM roles WHERE tenant_id = $1 AND id = $2) AS "exists!""#,
        tenant,
        role
    )
    .fetch_one(tx.conn())
    .await?;
    if !role_exists {
        return Ok(SetMaxOutcome::RoleNotFound);
    }
    if let Some(max) = max_active {
        let min = load_cardinality(tx, role)
            .await?
            .map_or(0, |rule| rule.min_active);
        if max.get() < min {
            return Ok(SetMaxOutcome::BelowMinimum);
        }
        if count_active(tx, role, false).await? > u64::from(max.get()) {
            return Ok(SetMaxOutcome::BelowCurrent);
        }
    }
    sqlx::query!(
        "INSERT INTO role_cardinality (tenant_id, role_id, min_active, max_active)
         VALUES ($1, $2, 0, $3)
         ON CONFLICT (tenant_id, role_id) DO UPDATE SET max_active = EXCLUDED.max_active",
        tenant,
        role,
        max_active.map(|m| to_i32(m.get())).transpose()?
    )
    .execute(tx.conn())
    .await?;
    insert_audit_entry(tx, audit).await?;
    Ok(SetMaxOutcome::Updated)
}

async fn set_permissions_in(
    tx: &mut TenantTx<'_>,
    role: Uuid,
    desired: &BTreeSet<&'static str>,
    audit: &AuditEntry,
) -> Result<SetPermissionsOutcome, sqlx::Error> {
    lock_tenant_rbac(tx).await?;
    let tenant = tx.tenant_id().as_uuid();
    let role_exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM roles WHERE tenant_id = $1 AND id = $2) AS "exists!""#,
        tenant,
        role
    )
    .fetch_one(tx.conn())
    .await?;
    if !role_exists {
        return Ok(SetPermissionsOutcome::RoleNotFound);
    }
    if has_platform_role(tx, &[role]).await? {
        return Ok(SetPermissionsOutcome::PlatformRole);
    }
    let held = sqlx::query_scalar!(
        "SELECT permission_key FROM role_permissions WHERE tenant_id = $1 AND role_id = $2",
        tenant,
        role
    )
    .fetch_all(tx.conn())
    .await?;
    let current: BTreeSet<&str> = held.iter().map(String::as_str).collect();
    let desired: BTreeSet<&str> = desired.iter().copied().collect();
    if let Some(permission) = locked_change(&current, &desired) {
        return Ok(SetPermissionsOutcome::LockedChanged {
            permission: permission.to_owned(),
        });
    }
    let added: Vec<String> = desired
        .difference(&current)
        .map(|k| (*k).to_owned())
        .collect();
    let removed: Vec<String> = current
        .difference(&desired)
        .map(|k| (*k).to_owned())
        .collect();
    if added.is_empty() && removed.is_empty() {
        return Ok(SetPermissionsOutcome::Unchanged);
    }
    sqlx::query!(
        "DELETE FROM role_permissions
          WHERE tenant_id = $1 AND role_id = $2 AND permission_key = ANY($3)",
        tenant,
        role,
        &removed
    )
    .execute(tx.conn())
    .await?;
    sqlx::query!(
        "INSERT INTO role_permissions (tenant_id, role_id, permission_key)
         SELECT $1, $2, key FROM unnest($3::text[]) AS key",
        tenant,
        role,
        &added
    )
    .execute(tx.conn())
    .await?;
    let mut entry = audit.clone();
    entry.details.extend([
        ("added".to_owned(), json!(added)),
        ("removed".to_owned(), json!(removed)),
    ]);
    insert_audit_entry(tx, &entry).await?;
    Ok(SetPermissionsOutcome::Updated { added, removed })
}
