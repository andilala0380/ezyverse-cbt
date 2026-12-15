//! Query tinjauan akses simetris (BE §9.10; PRD 3.7; Q-080 s.d. Q-083). Hanya membaca. Kedua arah
//! memakai aturan yang sama: penugasan yang berlaku sekarang, peran asal terdekat (kedalaman
//! `role_closure` terkecil, lalu key), dan jalur terpendek di `role_hierarchy`.

use std::collections::HashMap;

use application::ports::review::{
    AssignmentAccess, Divergence, DivergenceFilter, DivergenceKey, Holder, HolderKey,
    PermissionSource, RoleRef, UserAccess, UserSummary,
};
use domain::authz::constraints::ScopeRefs;
use domain::authz::hierarchy::shortest_path;
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::{UserId, UserRole, UserStatus};
use uuid::Uuid;

use super::TenantTx;
use super::authz::assignment_scope;

fn decode(what: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("{what} tidak sah").into())
}

fn user_role(text: &str) -> Result<UserRole, sqlx::Error> {
    UserRole::parse(text).map_err(|_| decode("users.role"))
}

fn role_ref(id: Uuid, key: String, name: String) -> RoleRef {
    RoleRef {
        id: RoleId::from_uuid(id),
        key,
        name,
    }
}

/// Hierarki peran tenant untuk menyusun jalur pewarisan.
pub struct RoleGraph {
    /// `(senior, junior)`, urut key junior.
    edges: Vec<(RoleId, RoleId)>,
    keys: HashMap<RoleId, String>,
}

impl RoleGraph {
    pub async fn load(tx: &mut TenantTx<'_>) -> Result<Self, sqlx::Error> {
        let tenant = tx.tenant_id().as_uuid();
        let keys = sqlx::query!("SELECT id, key FROM roles WHERE tenant_id = $1", tenant)
            .fetch_all(tx.conn())
            .await?
            .into_iter()
            .map(|row| (RoleId::from_uuid(row.id), row.key))
            .collect();
        let edges = sqlx::query!(
            "SELECT h.senior_id, h.junior_id
               FROM role_hierarchy h
               JOIN roles j ON j.tenant_id = h.tenant_id AND j.id = h.junior_id
              WHERE h.tenant_id = $1
              ORDER BY j.key, h.senior_id",
            tenant
        )
        .fetch_all(tx.conn())
        .await?
        .into_iter()
        .map(|row| {
            (
                RoleId::from_uuid(row.senior_id),
                RoleId::from_uuid(row.junior_id),
            )
        })
        .collect();
        Ok(Self { edges, keys })
    }

    /// Key peran dari `from` turun ke `to`. `role_closure` dan `role_hierarchy` dipelihara dalam
    /// transaksi yang sama, jadi jalur selalu ada untuk pasangan dari `role_closure`; bila tidak,
    /// kedua ujung saja.
    fn path(&self, from: RoleId, to: RoleId) -> Vec<String> {
        let ids = shortest_path(&self.edges, from, to).unwrap_or_else(|| {
            if from == to {
                vec![from]
            } else {
                vec![from, to]
            }
        });
        ids.iter()
            .map(|id| self.keys.get(id).cloned().unwrap_or_default())
            .collect()
    }
}

/// Penugasan yang berlaku sekarang dan memberi `permission`, urut [`HolderKey`], setelah `after`.
pub async fn holders(
    tx: &mut TenantTx<'_>,
    graph: &RoleGraph,
    permission: &str,
    after: Option<&HolderKey>,
    limit: u32,
) -> Result<Vec<Holder>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let rows = sqlx::query!(
        r#"WITH grants AS (
               SELECT DISTINCT ON (a.id)
                      a.id, a.user_id, a.role_id, rp.role_id AS source_id, a.scope_type,
                      a.exam_id, a.session_slot_id, a.room_id, a.class_id, a.subject_id,
                      a.valid_from, a.valid_until
                 FROM role_permissions rp
                 JOIN role_closure c
                   ON c.tenant_id = rp.tenant_id AND c.descendant_id = rp.role_id
                 JOIN roles s ON s.tenant_id = rp.tenant_id AND s.id = rp.role_id
                 JOIN user_role_assignments a
                   ON a.tenant_id = rp.tenant_id AND a.role_id = c.ancestor_id
                WHERE rp.tenant_id = $1 AND rp.permission_key = $2
                  AND a.valid_from <= now()
                  AND (a.valid_until IS NULL OR a.valid_until > now())
                ORDER BY a.id, c.depth, s.key
           )
           SELECT g.id AS "id!", u.id AS "user_id!", u.username AS "username!",
                  u.role AS "user_role!", ar.id AS "role_id!", ar.key AS "role_key!",
                  ar.name AS "role_name!", sr.id AS "source_id!", sr.key AS "source_key!",
                  sr.name AS "source_name!", g.scope_type AS "scope_type!", g.exam_id,
                  g.session_slot_id, g.room_id, g.class_id, g.subject_id,
                  g.valid_from AS "valid_from!", g.valid_until
             FROM grants g
             JOIN users u ON u.tenant_id = $1 AND u.id = g.user_id
             JOIN roles ar ON ar.tenant_id = $1 AND ar.id = g.role_id
             JOIN roles sr ON sr.tenant_id = $1 AND sr.id = g.source_id
            WHERE $3::text IS NULL
               OR (u.username, ar.key, g.id) > ($3::text, $4::text, $5::uuid)
            ORDER BY u.username, ar.key, g.id
            LIMIT $6"#,
        tenant,
        permission,
        after.map(|key| key.username.as_str()),
        after.map(|key| key.role_key.as_str()),
        after.map(|key| key.assignment),
        i64::from(limit)
    )
    .fetch_all(tx.conn())
    .await?;

    rows.into_iter()
        .map(|row| {
            let refs = ScopeRefs {
                exam_id: row.exam_id,
                session_slot_id: row.session_slot_id,
                room_id: row.room_id,
                class_id: row.class_id,
                subject_id: row.subject_id,
            };
            Ok(Holder {
                assignment: RoleAssignmentId::from_uuid(row.id),
                user: UserSummary {
                    id: UserId::from_uuid(row.user_id),
                    username: row.username,
                    role: user_role(&row.user_role)?,
                },
                path: graph.path(
                    RoleId::from_uuid(row.role_id),
                    RoleId::from_uuid(row.source_id),
                ),
                assigned_role: role_ref(row.role_id, row.role_key, row.role_name),
                source_role: role_ref(row.source_id, row.source_key, row.source_name),
                scope: assignment_scope(&row.scope_type, refs)?,
                valid_from: row.valid_from,
                valid_until: row.valid_until,
            })
        })
        .collect()
}

/// Akses `user` dari semua penugasannya yang berlaku sekarang; `None` bila pengguna tidak ada.
pub async fn user_access(
    tx: &mut TenantTx<'_>,
    graph: &RoleGraph,
    user: UserId,
) -> Result<Option<UserAccess>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let Some(account) = sqlx::query!(
        "SELECT username, role, status FROM users WHERE tenant_id = $1 AND id = $2",
        tenant,
        user.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await?
    else {
        return Ok(None);
    };

    let assignments = sqlx::query!(
        "SELECT a.id, r.id AS role_id, r.key, r.name, a.scope_type, a.exam_id,
                a.session_slot_id, a.room_id, a.class_id, a.subject_id, a.valid_from,
                a.valid_until
           FROM user_role_assignments a
           JOIN roles r ON r.tenant_id = a.tenant_id AND r.id = a.role_id
          WHERE a.tenant_id = $1 AND a.user_id = $2
            AND a.valid_from <= now() AND (a.valid_until IS NULL OR a.valid_until > now())
          ORDER BY r.key, a.id",
        tenant,
        user.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;

    let sources = sqlx::query!(
        r#"SELECT DISTINCT ON (a.id, rp.permission_key)
                  a.id AS "assignment!", a.role_id AS "role_id!",
                  rp.permission_key AS "key!", s.id AS "source_id!", s.key AS "source_key!",
                  s.name AS "source_name!"
             FROM user_role_assignments a
             JOIN role_closure c ON c.tenant_id = a.tenant_id AND c.ancestor_id = a.role_id
             JOIN role_permissions rp
               ON rp.tenant_id = a.tenant_id AND rp.role_id = c.descendant_id
             JOIN roles s ON s.tenant_id = a.tenant_id AND s.id = rp.role_id
            WHERE a.tenant_id = $1 AND a.user_id = $2
              AND a.valid_from <= now() AND (a.valid_until IS NULL OR a.valid_until > now())
            ORDER BY a.id, rp.permission_key, c.depth, s.key"#,
        tenant,
        user.as_uuid()
    )
    .fetch_all(tx.conn())
    .await?;
    let mut by_assignment: HashMap<Uuid, Vec<PermissionSource>> = HashMap::new();
    for row in sources {
        by_assignment
            .entry(row.assignment)
            .or_default()
            .push(PermissionSource {
                key: row.key,
                path: graph.path(
                    RoleId::from_uuid(row.role_id),
                    RoleId::from_uuid(row.source_id),
                ),
                source_role: role_ref(row.source_id, row.source_key, row.source_name),
            });
    }

    let assignments = assignments
        .into_iter()
        .map(|row| {
            let refs = ScopeRefs {
                exam_id: row.exam_id,
                session_slot_id: row.session_slot_id,
                room_id: row.room_id,
                class_id: row.class_id,
                subject_id: row.subject_id,
            };
            Ok(AssignmentAccess {
                id: RoleAssignmentId::from_uuid(row.id),
                permissions: by_assignment.remove(&row.id).unwrap_or_default(),
                role: role_ref(row.role_id, row.key, row.name),
                scope: assignment_scope(&row.scope_type, refs)?,
                valid_from: row.valid_from,
                valid_until: row.valid_until,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;

    Ok(Some(UserAccess {
        user: UserSummary {
            id: user,
            username: account.username,
            role: user_role(&account.role)?,
        },
        status: UserStatus::parse(&account.status).map_err(|_| decode("users.status"))?,
        assignments,
    }))
}

pub async fn user_exists(tx: &mut TenantTx<'_>, user: UserId) -> Result<bool, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM users WHERE tenant_id = $1 AND id = $2) AS "exists!""#,
        tenant,
        user.as_uuid()
    )
    .fetch_one(tx.conn())
    .await
}

/// `authz_divergences` terbaru dulu sesuai `filter`, setelah `after`.
pub async fn divergences(
    tx: &mut TenantTx<'_>,
    filter: &DivergenceFilter,
    after: Option<&DivergenceKey>,
    limit: u32,
) -> Result<Vec<Divergence>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let after_at = after.and_then(DivergenceKey::created_at);
    let rows = sqlx::query!(
        r#"SELECT d.id, d.created_at, d.user_id, u.username, d.action, d.resource_type,
                  d.resource_id, d.enforce_decision, d.shadow_decision, d.policy_ids
             FROM authz_divergences d
             JOIN users u ON u.tenant_id = d.tenant_id AND u.id = d.user_id
            WHERE d.tenant_id = $1
              AND ($2::timestamptz IS NULL OR d.created_at >= $2)
              AND ($3::timestamptz IS NULL OR d.created_at < $3)
              AND ($4::text IS NULL OR $4 = ANY (d.policy_ids))
              AND ($5::timestamptz IS NULL OR (d.created_at, d.id) < ($5, $6::uuid))
            ORDER BY d.created_at DESC, d.id DESC
            LIMIT $7"#,
        tenant,
        filter.from,
        filter.to,
        filter.policy_id.as_deref(),
        after_at,
        after.map(|key| key.id),
        i64::from(limit)
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Divergence {
            id: row.id,
            created_at: row.created_at,
            user_id: UserId::from_uuid(row.user_id),
            username: row.username,
            action: row.action,
            resource_type: row.resource_type,
            resource_id: row.resource_id,
            enforce_allowed: row.enforce_decision == "allow",
            shadow_allowed: row.shadow_decision == "allow",
            policy_ids: row.policy_ids,
        })
        .collect())
}
