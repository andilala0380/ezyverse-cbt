//! Query API Kontrol Akses (Q-095 s.d. Q-098). Hanya membaca.

use std::collections::{BTreeMap, HashMap};

use application::ports::access::{
    AssignmentFilter, AssignmentKey, AssignmentRow, Cardinality, Constraints, Grantor, RoleDetail,
    SodConstraint,
};
use application::ports::review::{RoleRef, UserSummary};
use domain::authz::activation::{HeldRole, by_priority};
use domain::authz::constraints::{ScopeRefs, SodKind, sod_constraint_code};
use domain::authz::{RoleAssignmentId, RoleId};
use domain::identity::{UserId, UserRole};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::TenantTx;
use super::authz::assignment_scope;
use super::rbac::count_active;

fn decode(what: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("{what} tidak sah").into())
}

fn to_u32(value: impl TryInto<u32>, what: &str) -> Result<u32, sqlx::Error> {
    value.try_into().map_err(|_| decode(what))
}

/// ID, key, dan nama semua peran tenant.
async fn role_refs(tx: &mut TenantTx<'_>) -> Result<HashMap<Uuid, RoleRef>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    Ok(sqlx::query!(
        "SELECT id, key, name FROM roles WHERE tenant_id = $1",
        tenant
    )
    .fetch_all(tx.conn())
    .await?
    .into_iter()
    .map(|row| {
        let role = RoleRef {
            id: RoleId::from_uuid(row.id),
            key: row.key,
            name: row.name,
        };
        (row.id, role)
    })
    .collect())
}

/// Semua peran tenant beserta junior langsung dan izinnya, urut prioritas (Q-072, Q-095).
pub async fn roles(tx: &mut TenantTx<'_>) -> Result<Vec<RoleDetail>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let rows = sqlx::query!(
        r#"SELECT r.id, r.key, r.name, r.is_system, r.is_locked,
                  (SELECT count(*) FROM role_closure c
                    WHERE c.tenant_id = r.tenant_id AND c.ancestor_id = r.id AND c.depth > 0)
                  AS "juniors!"
             FROM roles r
            WHERE r.tenant_id = $1"#,
        tenant
    )
    .fetch_all(tx.conn())
    .await?;
    let edges = sqlx::query!(
        "SELECT h.senior_id, j.id, j.key, j.name
           FROM role_hierarchy h
           JOIN roles j ON j.tenant_id = h.tenant_id AND j.id = h.junior_id
          WHERE h.tenant_id = $1
          ORDER BY j.key",
        tenant
    )
    .fetch_all(tx.conn())
    .await?;
    // Kedalaman terkecil per (peran, izin): 0 = langsung, selain itu diwarisi dari junior.
    let grants = sqlx::query!(
        r#"SELECT c.ancestor_id, rp.permission_key, min(c.depth) AS "depth!"
             FROM role_closure c
             JOIN role_permissions rp
               ON rp.tenant_id = c.tenant_id AND rp.role_id = c.descendant_id
            WHERE c.tenant_id = $1
            GROUP BY c.ancestor_id, rp.permission_key
            ORDER BY rp.permission_key"#,
        tenant
    )
    .fetch_all(tx.conn())
    .await?;

    let held = rows
        .iter()
        .map(|row| {
            Ok(HeldRole {
                id: RoleId::from_uuid(row.id),
                key: row.key.clone(),
                juniors: to_u32(row.juniors, "role_closure")?,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    let mut details: HashMap<RoleId, RoleDetail> = rows
        .into_iter()
        .map(|row| {
            let detail = RoleDetail {
                id: RoleId::from_uuid(row.id),
                key: row.key,
                name: row.name,
                is_system: row.is_system,
                is_locked: row.is_locked,
                parents: Vec::new(),
                permissions: Vec::new(),
                inherited_permissions: Vec::new(),
            };
            (detail.id, detail)
        })
        .collect();
    for edge in edges {
        if let Some(detail) = details.get_mut(&RoleId::from_uuid(edge.senior_id)) {
            detail.parents.push(RoleRef {
                id: RoleId::from_uuid(edge.id),
                key: edge.key,
                name: edge.name,
            });
        }
    }
    for grant in grants {
        if let Some(detail) = details.get_mut(&RoleId::from_uuid(grant.ancestor_id)) {
            if grant.depth == 0 {
                detail.permissions.push(grant.permission_key);
            } else {
                detail.inherited_permissions.push(grant.permission_key);
            }
        }
    }
    Ok(by_priority(&held)
        .into_iter()
        .filter_map(|role| details.remove(&role.id))
        .collect())
}

/// Penugasan urut [`AssignmentKey`]: yang belum kedaluwarsa menurut `filter` setelah `after`, atau
/// satu penugasan `only` (termasuk yang sudah kedaluwarsa).
async fn fetch_assignments(
    tx: &mut TenantTx<'_>,
    filter: AssignmentFilter,
    after: Option<&AssignmentKey>,
    only: Option<RoleAssignmentId>,
    limit: u32,
) -> Result<Vec<AssignmentRow>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let rows = sqlx::query!(
        r#"WITH a AS (
               SELECT a.id, a.user_id, u.username, u.role AS user_role, a.role_id,
                      r.key AS role_key, r.name AS role_name,
                      (SELECT count(*) FROM role_closure c
                        WHERE c.tenant_id = r.tenant_id AND c.ancestor_id = r.id
                          AND c.depth > 0)::int AS juniors,
                      a.scope_type, a.exam_id, a.session_slot_id, a.room_id, a.class_id,
                      a.subject_id, a.valid_from, a.valid_until, g.id AS granted_id,
                      g.username AS granted_username, a.created_at
                 FROM user_role_assignments a
                 JOIN users u ON u.tenant_id = a.tenant_id AND u.id = a.user_id
                 JOIN roles r ON r.tenant_id = a.tenant_id AND r.id = a.role_id
                 LEFT JOIN users g ON g.tenant_id = a.tenant_id AND g.id = a.granted_by
                WHERE a.tenant_id = $1
                  AND CASE WHEN $2::uuid IS NULL
                           THEN a.valid_until IS NULL OR a.valid_until > now()
                           ELSE a.id = $2 END
                  AND ($3::uuid IS NULL OR a.user_id = $3)
                  AND ($4::uuid IS NULL OR a.role_id = $4)
           )
           SELECT id AS "id!", user_id AS "user_id!", username AS "username!",
                  user_role AS "user_role!", role_id AS "role_id!", role_key AS "role_key!",
                  role_name AS "role_name!", juniors AS "juniors!",
                  scope_type AS "scope_type!", exam_id, session_slot_id, room_id, class_id,
                  subject_id, valid_from AS "valid_from!", valid_until,
                  granted_id AS "granted_id?", granted_username AS "granted_username?",
                  created_at AS "created_at!"
             FROM a
            WHERE $5::text IS NULL
               OR (username, -juniors, role_key, id) > ($5::text, -$6::int, $7::text, $8::uuid)
            ORDER BY username, juniors DESC, role_key, id
            LIMIT $9"#,
        tenant,
        only.map(|id| id.as_uuid()),
        filter.user.map(|id| id.as_uuid()),
        filter.role.map(|id| id.as_uuid()),
        after.map(|key| key.username.as_str()),
        after
            .map(|key| i32::try_from(key.role_juniors).unwrap_or(i32::MAX))
            .unwrap_or_default(),
        after.map(|key| key.role_key.as_str()),
        after.map(|key| key.id),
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
            let granted_by = match (row.granted_id, row.granted_username) {
                (Some(id), Some(username)) => Some(Grantor {
                    id: UserId::from_uuid(id),
                    username,
                }),
                _ => None,
            };
            Ok(AssignmentRow {
                id: RoleAssignmentId::from_uuid(row.id),
                user: UserSummary {
                    id: UserId::from_uuid(row.user_id),
                    username: row.username,
                    role: UserRole::parse(&row.user_role).map_err(|_| decode("users.role"))?,
                },
                role: RoleRef {
                    id: RoleId::from_uuid(row.role_id),
                    key: row.role_key,
                    name: row.role_name,
                },
                role_juniors: to_u32(row.juniors, "role_closure")?,
                scope: assignment_scope(&row.scope_type, refs)?,
                valid_from: row.valid_from,
                valid_until: row.valid_until,
                granted_by,
                created_at: row.created_at,
            })
        })
        .collect()
}

/// Penugasan yang belum kedaluwarsa, urut [`AssignmentKey`], setelah `after` (Q-096).
pub async fn assignments(
    tx: &mut TenantTx<'_>,
    filter: AssignmentFilter,
    after: Option<&AssignmentKey>,
    limit: u32,
) -> Result<Vec<AssignmentRow>, sqlx::Error> {
    fetch_assignments(tx, filter, after, None, limit).await
}

/// Satu penugasan, termasuk yang sudah kedaluwarsa.
pub async fn assignment(
    tx: &mut TenantTx<'_>,
    id: RoleAssignmentId,
) -> Result<Option<AssignmentRow>, sqlx::Error> {
    let rows = fetch_assignments(tx, AssignmentFilter::default(), None, Some(id), 1).await?;
    Ok(rows.into_iter().next())
}

/// `sod_constraints` dan `role_cardinality` tenant beserta jumlah pemegang aktif (Q-097).
pub async fn constraints(tx: &mut TenantTx<'_>) -> Result<Constraints, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let roles = role_refs(tx).await?;
    let role = |id: Uuid| roles.get(&id).cloned().ok_or_else(|| decode("role_ids"));

    let rows = sqlx::query!(
        "SELECT id, kind, role_ids, max_count, enabled, is_system
           FROM sod_constraints WHERE tenant_id = $1",
        tenant
    )
    .fetch_all(tx.conn())
    .await?;
    let mut sod = rows
        .into_iter()
        .map(|row| {
            let kind = SodKind::parse(&row.kind).map_err(|_| decode("sod_constraints.kind"))?;
            let mut members = row
                .role_ids
                .into_iter()
                .map(role)
                .collect::<Result<Vec<_>, _>>()?;
            members.sort_by(|a, b| a.key.cmp(&b.key));
            let has_student = members
                .iter()
                .any(|member| member.key == UserRole::Siswa.as_str());
            Ok(SodConstraint {
                id: row.id,
                kind,
                roles: members,
                max_count: to_u32(row.max_count, "sod_constraints.max_count")?,
                enabled: row.enabled,
                is_system: row.is_system,
                // Baris tanpa nama Q-061 belum dapat dibuat (Q-097).
                constraint: sod_constraint_code(kind, row.is_system, has_student)
                    .ok_or_else(|| decode("sod_constraints"))?,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    sod.sort_by(|a, b| {
        let first = |c: &SodConstraint| c.roles.first().map(|r| r.key.clone());
        (a.kind.as_str(), first(a), a.id).cmp(&(b.kind.as_str(), first(b), b.id))
    });

    let rows = sqlx::query!(
        "SELECT role_id, min_active, max_active FROM role_cardinality WHERE tenant_id = $1",
        tenant
    )
    .fetch_all(tx.conn())
    .await?;
    let mut cardinality = Vec::with_capacity(rows.len());
    for row in rows {
        cardinality.push(Cardinality {
            role: role(row.role_id)?,
            min_active: to_u32(row.min_active, "role_cardinality.min_active")?,
            max_active: row
                .max_active
                .map(|max| to_u32(max, "role_cardinality.max_active"))
                .transpose()?,
            active_count: count_active(tx, row.role_id, false).await?,
        });
    }
    cardinality.sort_by(|a, b| a.role.key.cmp(&b.role.key));
    Ok(Constraints { sod, cardinality })
}

/// `authz_policies.params` per kebijakan.
pub async fn policy_params(
    tx: &mut TenantTx<'_>,
) -> Result<BTreeMap<String, Map<String, Value>>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    sqlx::query!(
        "SELECT policy_id, params FROM authz_policies WHERE tenant_id = $1",
        tenant
    )
    .fetch_all(tx.conn())
    .await?
    .into_iter()
    .map(|row| match row.params {
        Value::Object(params) => Ok((row.policy_id, params)),
        _ => Err(decode("authz_policies.params")),
    })
    .collect()
}
