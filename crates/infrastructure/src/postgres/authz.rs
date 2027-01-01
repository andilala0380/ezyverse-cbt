//! Data otorisasi (BE §9.3, §9.6–9.8; Q-063, Q-064, Q-069): izin efektif, mode kebijakan, log
//! keputusan dan divergensi, serta `authz_epoch`.

use std::collections::HashMap;
use std::sync::Arc;

use application::ports::audit::AuditEntry;
use application::ports::authz::{
    AuthzEpochs, AuthzPortError, EffectivePermissions, Grant, PolicyModeStore, SetModeOutcome,
};
use domain::authz::assignment_window::{AssignmentLimits, SessionWindow};
use domain::authz::catalog::SUPPORT_ROLE_KEY;
use domain::authz::constraints::{AssignmentScope, ScopeRefs};
use domain::authz::policy::PolicyMode;
use domain::authz::{RoleId, ScopeType};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::session_roles::session_activation;
use super::tenancy::live_tenants;
use super::{PgTenantUnitOfWork, TenantTx};
use crate::cedar::PolicyLibrary;
use crate::cedar::decision::ProctoredExam;

/// Menaikkan `tenants.authz_epoch` tenant transaksi `tx` (Q-064) dan mengembalikan nilai barunya.
pub async fn bump_epoch(tx: &mut TenantTx<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(r#"SELECT bump_authz_epoch() AS "epoch!""#)
        .fetch_one(tx.conn())
        .await
}

/// Cakupan penugasan dari kolom `user_role_assignments`.
pub(crate) fn assignment_scope(
    scope_type: &str,
    refs: ScopeRefs,
) -> Result<AssignmentScope, sqlx::Error> {
    ScopeType::parse(scope_type)
        .ok()
        .and_then(|scope_type| AssignmentScope::from_parts(scope_type, refs))
        .ok_or_else(|| sqlx::Error::Decode("cakupan penugasan tidak sah".into()))
}

/// Keadaan tenant untuk satu keputusan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantAuthzState {
    pub epoch: i64,
    /// `sessions.authz_epoch` sesi keputusan (Q-073); 0 bila sesi tidak ada.
    pub session_epoch: i64,
    pub status: String,
    pub proctor_scope: String,
    pub assignment_limits: AssignmentLimits,
    /// Jam database.
    pub now: OffsetDateTime,
}

/// `authz_epoch` tenant dan sesi, status, dan pengaturan pengawasan tenant `tx`. Tenant tanpa
/// `tenant_settings` memakai bawaan kolomnya.
pub async fn tenant_state(
    tx: &mut TenantTx<'_>,
    session: SessionId,
) -> Result<TenantAuthzState, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let row = sqlx::query!(
        r#"SELECT t.authz_epoch, t.status, coalesce(s.proctor_scope, 'all_exams') AS "proctor_scope!",
                  coalesce(s.proctor_assignment_before_minutes, 30) AS "before_minutes!",
                  coalesce(s.proctor_assignment_after_minutes, 60) AS "after_minutes!",
                  coalesce(se.authz_epoch, 0) AS "session_epoch!",
                  clock_timestamp() AS "now!"
             FROM tenants t
             LEFT JOIN tenant_settings s ON s.tenant_id = t.id
             LEFT JOIN sessions se ON se.tenant_id = t.id AND se.id = $2
            WHERE t.id = $1"#,
        tenant,
        session.as_uuid()
    )
    .fetch_one(tx.conn())
    .await?;
    Ok(TenantAuthzState {
        epoch: row.authz_epoch,
        session_epoch: row.session_epoch,
        status: row.status,
        proctor_scope: row.proctor_scope,
        assignment_limits: AssignmentLimits {
            before: Duration::minutes(row.before_minutes.into()),
            after: Duration::minutes(row.after_minutes.into()),
        },
        now: row.now,
    })
}

/// Jendela sesi dan pemilik paket soal tiap `exams`; ujian tanpa jendela tidak ada di hasilnya. Akhir jendela termasuk Tambah Waktu sesinya dan
/// Tambah Waktu pribadi: milik `student` (ID peserta atau akunnya), atau yang terpanjang di sesi itu
/// bila `None`, sehingga pengawas tidak kehilangan ujian selama masih ada siswa yang mengerjakan.
pub async fn proctored_exams(
    tx: &mut TenantTx<'_>,
    exams: &[Uuid],
    student: Option<Uuid>,
) -> Result<HashMap<Uuid, ProctoredExam>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT w.exam_id, w.session_slot_id, w.starts_at, q.owner_id,
                  w.ends_at + make_interval(mins =>
                      exam_extension_minutes(w.tenant_id, w.exam_id, w.session_slot_id, NULL)
                      + coalesce((SELECT max(personal.minutes)
                                    FROM (SELECT sum(x.minutes)::integer AS minutes
                                            FROM exam_time_extensions x
                                            JOIN exam_participants p
                                              ON p.tenant_id = x.tenant_id AND p.id = x.participant_id
                                            JOIN students s
                                              ON s.tenant_id = p.tenant_id AND s.id = p.student_id
                                           WHERE x.tenant_id = w.tenant_id
                                             AND x.exam_id = w.exam_id
                                             AND s.session_slot_id = w.session_slot_id
                                             AND ($3::uuid IS NULL OR $3 IN (p.id, s.user_id))
                                           GROUP BY p.id) personal), 0)) AS "ends_at!"
             FROM exam_session_windows w
             JOIN exams e ON e.tenant_id = w.tenant_id AND e.id = w.exam_id
             JOIN question_packages q ON q.tenant_id = e.tenant_id AND q.id = e.package_id
            WHERE w.tenant_id = $1 AND w.exam_id = ANY($2)"#,
        tx.tenant_id().as_uuid(),
        exams,
        student,
    )
    .fetch_all(tx.conn())
    .await?;
    let mut found: HashMap<Uuid, ProctoredExam> = HashMap::new();
    for row in rows {
        let exam = found.entry(row.exam_id).or_default();
        exam.package_owner = Some(UserId::from_uuid(row.owner_id));
        exam.windows.push(SessionWindow {
            session_slot_id: row.session_slot_id,
            starts_at: row.starts_at,
            ends_at: row.ends_at,
        });
    }
    Ok(found)
}

/// Izin efektif sesi `session` milik `user` (BE §9.3, §9.4): grant dari penugasan yang berlaku
/// sekarang untuk peran aktif sesi saja, pada `state`.
/// `via_admin_branch` / `via_curriculum_branch`: peran yang ditugaskan sama dengan atau mewarisi
/// `operator` / `koordinator_kurikulum` (BE §9.6, ADR-0009).
pub async fn load_permissions(
    tx: &mut TenantTx<'_>,
    user: UserId,
    session: SessionId,
    state: &TenantAuthzState,
) -> Result<EffectivePermissions, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let activation = session_activation(tx, user, session).await?;
    let active: Vec<Uuid> = activation
        .activation
        .active
        .iter()
        .map(RoleId::as_uuid)
        .collect();
    let rows = sqlx::query!(
        r#"WITH active AS (
               SELECT a.role_id, a.scope_type, a.exam_id, a.session_slot_id, a.room_id,
                      a.class_id, a.subject_id
                 FROM user_role_assignments a
                WHERE a.tenant_id = $1 AND a.user_id = $2 AND a.role_id = ANY($3)
                  AND a.valid_from <= now()
                  AND (a.valid_until IS NULL OR a.valid_until > now())
           ),
           branch AS (
               SELECT DISTINCT c.ancestor_id AS role_id, r.key
                 FROM role_closure c
                 JOIN roles r ON r.tenant_id = c.tenant_id AND r.id = c.descendant_id
                WHERE c.tenant_id = $1 AND r.key IN ('operator', 'koordinator_kurikulum')
           )
           SELECT DISTINCT a.role_id AS "role_id!", a.scope_type AS "scope_type!",
                  a.exam_id, a.session_slot_id, a.room_id, a.class_id, a.subject_id,
                  rp.permission_key AS "permission!",
                  EXISTS (SELECT 1 FROM branch b WHERE b.role_id = a.role_id
                                                   AND b.key = 'operator') AS "via_admin!",
                  EXISTS (SELECT 1 FROM branch b WHERE b.role_id = a.role_id
                                                   AND b.key = 'koordinator_kurikulum')
                    AS "via_curriculum!"
             FROM active a
             JOIN role_closure c ON c.tenant_id = $1 AND c.ancestor_id = a.role_id
             JOIN role_permissions rp ON rp.tenant_id = $1 AND rp.role_id = c.descendant_id
            ORDER BY 1, 8"#,
        tenant,
        user.as_uuid(),
        &active
    )
    .fetch_all(tx.conn())
    .await?;

    let mut grants = Vec::with_capacity(rows.len());
    for row in rows {
        let refs = ScopeRefs {
            exam_id: row.exam_id,
            session_slot_id: row.session_slot_id,
            room_id: row.room_id,
            class_id: row.class_id,
            subject_id: row.subject_id,
        };
        let scope = assignment_scope(&row.scope_type, refs)?;
        let role = RoleId::from_uuid(row.role_id);
        grants.push(Grant {
            permission: row.permission,
            role,
            scope,
            via_admin_branch: row.via_admin,
            via_curriculum_branch: row.via_curriculum,
        });
    }
    let valid_until = sqlx::query_scalar!(
        r#"SELECT min(t) FROM (
               SELECT valid_from AS t FROM user_role_assignments
                WHERE tenant_id = $1 AND user_id = $2 AND valid_from > now()
               UNION ALL
               SELECT valid_until FROM user_role_assignments
                WHERE tenant_id = $1 AND user_id = $2 AND valid_until > now()
           ) boundaries"#,
        tenant,
        user.as_uuid()
    )
    .fetch_one(tx.conn())
    .await?;

    Ok(EffectivePermissions {
        epoch: state.epoch,
        session_epoch: state.session_epoch,
        roles: activation.activation.active.into_iter().collect(),
        grants,
        valid_until,
    })
}

/// Izin efektif sesi impersonasi (PRD 3.4 DSD, Q-101): hanya peran Support (beserta junior-nya,
/// bila ada), bercakupan tenant, tanpa penugasan dan tanpa baris `sessions`.
pub async fn load_support_permissions(
    tx: &mut TenantTx<'_>,
    state: &TenantAuthzState,
) -> Result<EffectivePermissions, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT DISTINCT r.id AS "role_id!", rp.permission_key AS "permission!"
             FROM roles r
             JOIN role_closure c ON c.tenant_id = r.tenant_id AND c.ancestor_id = r.id
             JOIN role_permissions rp ON rp.tenant_id = r.tenant_id
                                     AND rp.role_id = c.descendant_id
            WHERE r.tenant_id = $1 AND r.key = $2 AND r.is_system
            ORDER BY 2"#,
        tx.tenant_id().as_uuid(),
        SUPPORT_ROLE_KEY
    )
    .fetch_all(tx.conn())
    .await?;
    let mut roles = Vec::new();
    let grants = rows
        .into_iter()
        .map(|row| {
            let role = RoleId::from_uuid(row.role_id);
            if !roles.contains(&role) {
                roles.push(role);
            }
            Grant {
                permission: row.permission,
                role,
                scope: AssignmentScope::Tenant,
                via_admin_branch: false,
                via_curriculum_branch: false,
            }
        })
        .collect();
    Ok(EffectivePermissions {
        epoch: state.epoch,
        session_epoch: state.session_epoch,
        roles,
        grants,
        valid_until: None,
    })
}

/// Mode kebijakan yang disimpan tenant `tx`. Nilai yang tidak dikenal (tidak mungkin, dijaga
/// `CHECK`) dilewati.
pub async fn load_modes(tx: &mut TenantTx<'_>) -> Result<HashMap<String, PolicyMode>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let rows = sqlx::query!(
        "SELECT policy_id, mode FROM authz_policies WHERE tenant_id = $1",
        tenant
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| Some((row.policy_id, PolicyMode::parse(&row.mode).ok()?)))
        .collect())
}

/// Satu baris `authz_decision_logs` (Q-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRecord<'a> {
    pub user: UserId,
    pub session: Uuid,
    pub roles: &'a [RoleId],
    pub action: &'a str,
    pub resource_type: &'a str,
    pub resource_id: Option<String>,
    pub allowed: bool,
    pub rbac_granted: bool,
    pub policy_ids: &'a [String],
    pub mode: PolicyMode,
}

fn decision_text(allowed: bool) -> &'static str {
    if allowed { "allow" } else { "deny" }
}

pub async fn insert_decision(
    tx: &mut TenantTx<'_>,
    record: &DecisionRecord<'_>,
) -> Result<(), sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let roles: Vec<Uuid> = record.roles.iter().map(RoleId::as_uuid).collect();
    sqlx::query!(
        "INSERT INTO authz_decision_logs
             (tenant_id, id, user_id, session_id, active_role_ids, action, resource_type,
              resource_id, decision, rbac_granted, policy_ids, mode)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        tenant,
        Uuid::now_v7(),
        record.user.as_uuid(),
        record.session,
        &roles,
        record.action,
        record.resource_type,
        record.resource_id,
        decision_text(record.allowed),
        record.rbac_granted,
        record.policy_ids,
        record.mode.as_str()
    )
    .execute(tx.conn())
    .await?;
    Ok(())
}

/// Satu baris `authz_divergences` (Q-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivergenceRecord<'a> {
    pub user: UserId,
    pub session: Uuid,
    pub action: &'a str,
    pub resource_type: &'a str,
    pub resource_id: Option<String>,
    pub enforce_allowed: bool,
    pub shadow_allowed: bool,
    pub policy_ids: &'a [String],
}

pub async fn insert_divergence(
    tx: &mut TenantTx<'_>,
    record: &DivergenceRecord<'_>,
) -> Result<(), sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    sqlx::query!(
        "INSERT INTO authz_divergences
             (tenant_id, id, user_id, session_id, action, resource_type, resource_id,
              enforce_decision, shadow_decision, policy_ids)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        tenant,
        Uuid::now_v7(),
        record.user.as_uuid(),
        record.session,
        record.action,
        record.resource_type,
        record.resource_id,
        decision_text(record.enforce_allowed),
        decision_text(record.shadow_allowed),
        record.policy_ids
    )
    .execute(tx.conn())
    .await?;
    Ok(())
}

/// [`PolicyModeStore`]. Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgPolicyModeStore {
    uow: PgTenantUnitOfWork,
    library: Arc<PolicyLibrary>,
}

impl PgPolicyModeStore {
    pub fn new(pool: PgPool, library: Arc<PolicyLibrary>) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
            library,
        }
    }
}

impl PolicyModeStore for PgPolicyModeStore {
    async fn set_mode(
        &self,
        tenant: TenantId,
        policy_id: &str,
        mode: PolicyMode,
        audit: &AuditEntry,
    ) -> Result<SetModeOutcome, AuthzPortError> {
        if !self.library.knows(policy_id) {
            return Ok(SetModeOutcome::UnknownPolicy);
        }
        let mut tx = self.uow.begin(tenant).await.map_err(AuthzPortError::new)?;
        let outcome = set_mode_in(&mut tx, policy_id, mode, audit)
            .await
            .map_err(AuthzPortError::new)?;
        if outcome == SetModeOutcome::Updated {
            tx.commit().await.map_err(AuthzPortError::new)?;
        } else {
            tx.rollback().await.map_err(AuthzPortError::new)?;
        }
        Ok(outcome)
    }
}

async fn set_mode_in(
    tx: &mut TenantTx<'_>,
    policy_id: &str,
    mode: PolicyMode,
    audit: &AuditEntry,
) -> Result<SetModeOutcome, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    // Baris dikunci (atau dibuat) dulu, sehingga dua perubahan bersamaan berurutan.
    let previous = sqlx::query_scalar!(
        "SELECT mode FROM authz_policies WHERE tenant_id = $1 AND policy_id = $2 FOR UPDATE",
        tenant,
        policy_id
    )
    .fetch_optional(tx.conn())
    .await?;
    if previous.as_deref() == Some(mode.as_str()) {
        return Ok(SetModeOutcome::Unchanged);
    }
    sqlx::query!(
        "INSERT INTO authz_policies (tenant_id, policy_id, mode) VALUES ($1, $2, $3)
         ON CONFLICT (tenant_id, policy_id)
         DO UPDATE SET mode = EXCLUDED.mode, version = authz_policies.version + 1",
        tenant,
        policy_id,
        mode.as_str()
    )
    .execute(tx.conn())
    .await?;
    bump_epoch(tx).await?;
    let mut audit = audit.clone();
    audit
        .details
        .insert("previous_mode".to_owned(), json!(previous));
    insert_audit_entry(tx, &audit).await?;
    Ok(SetModeOutcome::Updated)
}

/// [`AuthzEpochs`] untuk job `assignment_expiry`. Pool harus terhubung sebagai `ezcbt_app`.
#[derive(Clone)]
pub struct PgAuthzEpochs {
    pool: PgPool,
    uow: PgTenantUnitOfWork,
}

impl PgAuthzEpochs {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool.clone()),
            pool,
        }
    }
}

impl AuthzEpochs for PgAuthzEpochs {
    async fn tenants(&self) -> Result<Vec<TenantId>, AuthzPortError> {
        live_tenants(&self.pool).await.map_err(AuthzPortError::new)
    }

    async fn bump_if_assignments_changed(
        &self,
        tenant: TenantId,
        since: OffsetDateTime,
    ) -> Result<bool, AuthzPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(AuthzPortError::new)?;
        let changed = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM user_role_assignments
                    WHERE tenant_id = $1
                      AND ((valid_from > $2 AND valid_from <= now())
                        OR (valid_until > $2 AND valid_until <= now()))
               ) AS "changed!""#,
            tenant.as_uuid(),
            since
        )
        .fetch_one(tx.conn())
        .await
        .map_err(AuthzPortError::new)?;
        if !changed {
            tx.rollback().await.map_err(AuthzPortError::new)?;
            return Ok(false);
        }
        bump_epoch(&mut tx).await.map_err(AuthzPortError::new)?;
        tx.commit().await.map_err(AuthzPortError::new)?;
        Ok(true)
    }
}
