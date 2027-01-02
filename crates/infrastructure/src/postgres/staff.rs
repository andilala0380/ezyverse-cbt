//! Akun guru dan staf (PRD MST-08, SET-05; Q-142): baris `users` selain peran `siswa` beserta
//! `staff_profiles`, lewat [`TenantTx`].
//!
//! Setiap penulisan memegang [`lock_tenant_rbac`], sehingga proteksi admin terakhir dan pemeriksaan
//! peran terkunci berurutan dengan penulisan staf lain dan perubahan penugasan.
//!
//! Profil dibaca lewat subkueri skalar, bukan `LEFT JOIN`: nullability kolom `LEFT JOIN` ditebak
//! sqlx dari rencana kueri, yang berbeda antar-basis data, sehingga cache `.sqlx` tidak stabil.

use std::collections::HashSet;

use application::ports::audit::AuditEntry;
use application::ports::rbac::{AssignOutcome, AssignmentValidity, NewAssignment};
use application::ports::staff::{
    CreateStaffOutcome, NewStaff, Staff, StaffPatch, StaffPortError, StaffQuery, StaffRefusal,
    StaffStore, StaffUsernameOwner, UpdatedStaff,
};
use domain::audit::{Actor, AuditAction};
use domain::authz::RoleId;
use domain::authz::constraints::{AssignmentScope, CardinalityRule, ConstraintCode};
use domain::identity::{SessionId, UserId, UserRole, UserStatus};
use domain::staff::{StaffName, StaffUsername};
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::authz::bump_epoch;
use super::identity::revoke_all;
use super::rbac::{assign_in, count_active, load_cardinality, lock_tenant_rbac, role_id_by_key};
use super::students::contains_pattern;
use super::{PgTenantUnitOfWork, TenantTx};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> StaffPortError {
    StaffPortError::new(err)
}

struct StaffRow {
    id: Uuid,
    username: String,
    name: Option<String>,
    role: String,
    status: String,
    is_primary: bool,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TryFrom<StaffRow> for Staff {
    type Error = StaffPortError;

    fn try_from(row: StaffRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: UserId::from_uuid(row.id),
            username: row.username,
            name: row.name,
            role: UserRole::parse(&row.role).map_err(port)?,
            status: UserStatus::parse(&row.status).map_err(port)?,
            primary: row.is_primary,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

async fn fetch_staff(tx: &mut TenantTx<'_>, id: UserId) -> Result<Staff, StaffPortError> {
    sqlx::query_as!(
        StaffRow,
        r#"SELECT u.id, u.username,
                  (SELECT sp.name FROM staff_profiles sp
                    WHERE sp.tenant_id = u.tenant_id AND sp.user_id = u.id) AS "name?",
                  u.role, u.status, u.is_primary, u.created_at, u.updated_at
             FROM users u
            WHERE u.tenant_id = $1 AND u.id = $2"#,
        tx.tenant_id().as_uuid(),
        id.as_uuid()
    )
    .fetch_one(tx.conn())
    .await
    .map_err(port)?
    .try_into()
}

fn username_race(err: &sqlx::Error) -> bool {
    err.as_database_error().is_some_and(|db| {
        db.is_unique_violation()
            && matches!(
                db.constraint(),
                Some("users_username_key" | "users_username_ci_key")
            )
    })
}

/// Akun di antara `users` yang memegang peran `is_locked`: peran akunnya sendiri, atau peran yang
/// ditugaskan atau diwarisinya (Q-142).
pub(super) async fn locked_role_holders(
    tx: &mut TenantTx<'_>,
    users: &[Uuid],
) -> Result<HashSet<Uuid>, sqlx::Error> {
    let holders = sqlx::query_scalar!(
        "SELECT u.id
           FROM users u
          WHERE u.tenant_id = $1 AND u.id = ANY($2)
            AND (EXISTS (SELECT 1 FROM roles r
                          WHERE r.tenant_id = u.tenant_id AND r.key = u.role AND r.is_system
                            AND r.is_locked)
                 OR EXISTS (SELECT 1 FROM user_role_assignments a
                              JOIN role_closure c ON c.tenant_id = a.tenant_id
                                                 AND c.ancestor_id = a.role_id
                              JOIN roles r ON r.tenant_id = c.tenant_id AND r.id = c.descendant_id
                             WHERE a.tenant_id = u.tenant_id AND a.user_id = u.id AND r.is_locked
                               AND (a.valid_until IS NULL OR a.valid_until > now())))",
        tx.tenant_id().as_uuid(),
        users
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(holders.into_iter().collect())
}

/// Akun staf yang belum dihapus dan boleh diubah pemanggil. Kunci RBAC tenant diambil lebih dulu.
async fn editable(
    tx: &mut TenantTx<'_>,
    id: UserId,
    locked_allowed: bool,
) -> Result<Result<bool, StaffRefusal>, sqlx::Error> {
    lock_tenant_rbac(tx).await?;
    let tenant = tx.tenant_id().as_uuid();
    let Some(primary) = sqlx::query_scalar!(
        "SELECT u.is_primary
             FROM users u
            WHERE u.tenant_id = $1 AND u.id = $2 AND u.role <> $3
              AND NOT EXISTS (SELECT 1 FROM staff_profiles sp
                               WHERE sp.tenant_id = u.tenant_id AND sp.user_id = u.id
                                 AND sp.deleted_at IS NOT NULL)
              FOR UPDATE OF u",
        tenant,
        id.as_uuid(),
        UserRole::Siswa.as_str()
    )
    .fetch_optional(tx.conn())
    .await?
    else {
        return Ok(Err(StaffRefusal::NotFound));
    };
    if !locked_allowed && !locked_role_holders(tx, &[id.as_uuid()]).await?.is_empty() {
        return Ok(Err(StaffRefusal::LockedRole));
    }
    Ok(Ok(primary))
}

/// Peran berkardinalitas yang dipegang `user`, beserta jumlah aktifnya sebelum perubahan.
/// `permanent_only` seperti [`count_active`].
async fn cardinalities(
    tx: &mut TenantTx<'_>,
    user: UserId,
    permanent_only: bool,
) -> Result<Vec<(Uuid, CardinalityRule, u64)>, sqlx::Error> {
    let roles = sqlx::query_scalar!(
        "SELECT DISTINCT role_id FROM user_role_assignments
          WHERE tenant_id = $1 AND user_id = $2 AND scope_type = 'tenant'",
        tx.tenant_id().as_uuid(),
        user.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;
    let mut rules = Vec::new();
    for role in roles {
        if let Some(rule) = load_cardinality(tx, role).await? {
            rules.push((role, rule, count_active(tx, role, permanent_only).await?));
        }
    }
    Ok(rules)
}

/// Mengaktifkan atau menonaktifkan akun. `Some` bila kardinalitas dilanggar (Q-062): nonaktif
/// terhadap `min_active`, aktif kembali terhadap `max_active`.
async fn set_active(
    tx: &mut TenantTx<'_>,
    user: UserId,
    active: bool,
) -> Result<Option<ConstraintCode>, sqlx::Error> {
    let permanent_only = !active;
    let rules = cardinalities(tx, user, permanent_only).await?;
    sqlx::query!(
        "UPDATE users
            SET status = CASE WHEN NOT $3 THEN 'inactive'
                              WHEN status = 'inactive' THEN 'active'
                              ELSE status END,
                updated_at = now()
          WHERE tenant_id = $1 AND id = $2",
        tx.tenant_id().as_uuid(),
        user.as_uuid(),
        active
    )
    .execute(tx.conn())
    .await?;
    for (role, rule, before) in rules {
        let after = count_active(tx, role, permanent_only).await?;
        if let Some(code) = rule.check(before, after) {
            return Ok(Some(code));
        }
    }
    Ok(None)
}

/// Menonaktifkan akun dengan proteksi SET-05: akun sendiri, admin utama, admin aktif terakhir.
async fn deactivate(
    tx: &mut TenantTx<'_>,
    user: UserId,
    primary: bool,
    actor: Actor,
) -> Result<Result<Vec<SessionId>, StaffRefusal>, sqlx::Error> {
    if actor == Actor::User(user) {
        return Ok(Err(StaffRefusal::Constraint(ConstraintCode::SelfAccount)));
    }
    if primary {
        return Ok(Err(StaffRefusal::Constraint(ConstraintCode::PrimaryAdmin)));
    }
    if let Some(code) = set_active(tx, user, false).await? {
        return Ok(Err(StaffRefusal::Constraint(code)));
    }
    Ok(Ok(revoke_all(tx, user).await?))
}

#[derive(Clone)]
pub struct PgStaff {
    uow: PgTenantUnitOfWork,
}

impl PgStaff {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl StaffStore for PgStaff {
    async fn list(
        &self,
        tenant: TenantId,
        query: &StaffQuery,
    ) -> Result<Vec<Staff>, StaffPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let after = query.after.as_ref();
        let rows = sqlx::query_as!(
            StaffRow,
            r#"SELECT u.id, u.username, sp.name AS "name?", u.role, u.status, u.is_primary,
                      u.created_at, u.updated_at
                 FROM users u
                 CROSS JOIN LATERAL (
                     SELECT (SELECT p.name FROM staff_profiles p
                              WHERE p.tenant_id = u.tenant_id AND p.user_id = u.id) AS name,
                            (SELECT p.deleted_at FROM staff_profiles p
                              WHERE p.tenant_id = u.tenant_id AND p.user_id = u.id) AS deleted_at
                 ) sp
                WHERE u.tenant_id = $1 AND u.role <> $2 AND sp.deleted_at IS NULL
                  AND ($3::text IS NULL OR sp.name ILIKE $3 OR u.username ILIKE $3)
                  AND ($4::text IS NULL OR u.role = $4)
                  AND ($5::bool IS NULL OR (u.status = 'active') = $5)
                  AND ($9::text[] IS NULL OR u.username = ANY($9))
                  AND ($6::text IS NULL
                       OR (sp.name IS NULL, COALESCE(sp.name, '') COLLATE natural_sort,
                           u.username COLLATE "C")
                          > ($7::text IS NULL, COALESCE($7, '') COLLATE natural_sort,
                             $6 COLLATE "C"))
                ORDER BY sp.name IS NULL, COALESCE(sp.name, '') COLLATE natural_sort,
                         u.username COLLATE "C"
                LIMIT $8"#,
            tenant.as_uuid(),
            UserRole::Siswa.as_str(),
            query.search.as_deref().map(contains_pattern),
            query.role.map(|role| role.as_str()),
            query.active,
            after.map(|key| key.username.as_str()),
            after.and_then(|key| key.name.as_deref()),
            i64::from(query.fetch),
            query.usernames.as_deref(),
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter().map(Staff::try_from).collect()
    }

    async fn username_owner(
        &self,
        tenant: TenantId,
        username: &StaffUsername,
    ) -> Result<StaffUsernameOwner, StaffPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // EXISTS, bukan LEFT JOIN: nullability kolom join ditebak sqlx dari rencana query.
        let owner = sqlx::query!(
            r#"SELECT u.id, u.role,
                      EXISTS (SELECT 1 FROM staff_profiles sp
                               WHERE sp.tenant_id = u.tenant_id AND sp.user_id = u.id
                                 AND sp.deleted_at IS NOT NULL) AS "deleted!"
                 FROM users u
                WHERE u.tenant_id = $1 AND lower(u.username) = lower($2)"#,
            tenant.as_uuid(),
            username.as_str()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        let Some(owner) = owner else {
            return Ok(StaffUsernameOwner::Nobody);
        };
        Ok(match UserRole::parse(&owner.role).map_err(port)? {
            UserRole::Siswa => StaffUsernameOwner::Student,
            _ if owner.deleted => StaffUsernameOwner::DeletedStaff,
            role => StaffUsernameOwner::Staff {
                id: UserId::from_uuid(owner.id),
                role,
            },
        })
    }

    async fn create(
        &self,
        tenant: TenantId,
        new: &NewStaff,
        audit: &AuditEntry,
    ) -> Result<CreateStaffOutcome, StaffPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        lock_tenant_rbac(&mut tx).await.map_err(port)?;
        let taken = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM users
                               WHERE tenant_id = $1 AND lower(username) = lower($2)) AS "taken!""#,
            tenant.as_uuid(),
            new.username.as_str()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        if taken {
            return Ok(CreateStaffOutcome::UsernameTaken);
        }
        let inserted = sqlx::query!(
            "INSERT INTO users (tenant_id, id, username, password_hash, role)
             VALUES ($1, $2, $3, $4, $5)",
            tenant.as_uuid(),
            new.id.as_uuid(),
            new.username.as_str(),
            new.password_hash,
            new.role.as_str(),
        )
        .execute(tx.conn())
        .await;
        match inserted {
            Ok(_) => {}
            // Siswa dengan username sama dibuat bersamaan: penulisan siswa tidak memegang kunci RBAC.
            Err(err) if username_race(&err) => return Ok(CreateStaffOutcome::UsernameTaken),
            Err(err) => return Err(port(err)),
        }
        sqlx::query!(
            "INSERT INTO staff_profiles (tenant_id, user_id, name) VALUES ($1, $2, $3)",
            tenant.as_uuid(),
            new.id.as_uuid(),
            new.name.as_str(),
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;

        let role = role_id_by_key(&mut tx, new.role.as_str())
            .await
            .map_err(port)?
            .ok_or_else(|| port("peran sistem belum di-seed"))?;
        // Waktu transaksi, agar penugasan langsung terhitung `valid_from <= now()`.
        let now = sqlx::query_scalar!(r#"SELECT now() AS "now!""#)
            .fetch_one(tx.conn())
            .await
            .map_err(port)?;
        let assignment = NewAssignment {
            id: new.assignment,
            user_id: new.id,
            role_id: RoleId::from_uuid(role),
            scope: AssignmentScope::Tenant,
            validity: AssignmentValidity::new(now, None)
                .ok_or_else(|| port("masa berlaku penugasan awal"))?,
            granted_by: Some(new.created_by),
        };
        let mut entry = AuditEntry::new(
            Actor::User(new.created_by),
            AuditAction::AccessManage,
            Some(new.ip),
        );
        entry.resource_type = Some("user_role_assignment".to_owned());
        entry.resource_id = Some(new.assignment.to_string());
        entry.details.extend([
            ("user_id".to_owned(), json!(new.id.to_string())),
            ("role_id".to_owned(), json!(role.to_string())),
            ("scope_type".to_owned(), json!("tenant")),
        ]);
        match assign_in(&mut tx, &assignment, &entry)
            .await
            .map_err(port)?
        {
            AssignOutcome::Assigned => {}
            refused => return Ok(CreateStaffOutcome::NotAssigned(refused)),
        }
        bump_epoch(&mut tx).await.map_err(port)?;
        let staff = fetch_staff(&mut tx, new.id).await?;
        tx.commit().await.map_err(port)?;
        Ok(CreateStaffOutcome::Created(Box::new(staff)))
    }

    async fn update(
        &self,
        tenant: TenantId,
        id: UserId,
        patch: &StaffPatch,
        locked_allowed: bool,
        audit: &AuditEntry,
    ) -> Result<Result<UpdatedStaff, StaffRefusal>, StaffPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let primary = match editable(&mut tx, id, locked_allowed).await.map_err(port)? {
            Ok(primary) => primary,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut revoked = Vec::new();
        match patch.active {
            Some(false) => match deactivate(&mut tx, id, primary, audit.actor)
                .await
                .map_err(port)?
            {
                Ok(sessions) => revoked = sessions,
                Err(refusal) => return Ok(Err(refusal)),
            },
            Some(true) => {
                if let Some(code) = set_active(&mut tx, id, true).await.map_err(port)? {
                    return Ok(Err(StaffRefusal::Constraint(code)));
                }
            }
            None => {}
        }
        if let Some(name) = &patch.name {
            sqlx::query!(
                "INSERT INTO staff_profiles (tenant_id, user_id, name) VALUES ($1, $2, $3)
                 ON CONFLICT (tenant_id, user_id)
                 DO UPDATE SET name = EXCLUDED.name, updated_at = now()",
                tenant.as_uuid(),
                id.as_uuid(),
                name.as_str(),
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
        }
        if let Some(hash) = &patch.password_hash {
            sqlx::query!(
                "UPDATE users SET password_hash = $3 WHERE tenant_id = $1 AND id = $2",
                tenant.as_uuid(),
                id.as_uuid(),
                hash
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
            revoked.extend(revoke_all(&mut tx, id).await.map_err(port)?);
        }
        if *patch != StaffPatch::default() {
            sqlx::query!(
                "UPDATE users SET updated_at = now() WHERE tenant_id = $1 AND id = $2",
                tenant.as_uuid(),
                id.as_uuid()
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
            insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        }
        let staff = fetch_staff(&mut tx, id).await?;
        tx.commit().await.map_err(port)?;
        Ok(Ok(UpdatedStaff { staff, revoked }))
    }

    async fn delete(
        &self,
        tenant: TenantId,
        id: UserId,
        locked_allowed: bool,
        audit: &AuditEntry,
    ) -> Result<Result<Vec<SessionId>, StaffRefusal>, StaffPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let primary = match editable(&mut tx, id, locked_allowed).await.map_err(port)? {
            Ok(primary) => primary,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let revoked = match deactivate(&mut tx, id, primary, audit.actor)
            .await
            .map_err(port)?
        {
            Ok(revoked) => revoked,
            Err(refusal) => return Ok(Err(refusal)),
        };
        // Akun tanpa profil mendapat profil terhapus dengan nama = username agar hilang dari daftar.
        sqlx::query!(
            "INSERT INTO staff_profiles (tenant_id, user_id, name, deleted_at)
             SELECT u.tenant_id, u.id, btrim(left(btrim(u.username), $3)), now()
               FROM users u WHERE u.tenant_id = $1 AND u.id = $2
             ON CONFLICT (tenant_id, user_id)
             DO UPDATE SET deleted_at = now(), updated_at = now()",
            tenant.as_uuid(),
            id.as_uuid(),
            i32::try_from(StaffName::MAX_CHARS).map_err(port)?,
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(Ok(revoked))
    }
}
