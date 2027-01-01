//! `CedarAuthorizer` (BE §9.6): memuat izin efektif (cache atau PostgreSQL) dan PolicySet tenant,
//! memutuskan lewat [`super::decision::evaluate`], lalu menulis log keputusan dan divergensi. Juga
//! menjalankan pemeriksaan RBAC kasar deklarasi rute `.perm(x)` ([`RouteGuard`], Q-079).

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use application::ports::authz::{
    Action, Authorizer, EffectivePermissions, ExamRef, Principal, Resource, RouteGuard,
    Supervision, Target,
};
use domain::authz::exam_coverage::ExamCoverage;
use domain::authz::policy::{ActionGroup, PolicyMode, TENANT_SUSPENDED_POLICY};
use domain::authz::{ResourceKind, Sensitivity};
use domain::identity::UserId;
use domain::tenant::TenantId;
use serde_json::{Value, json};
use shared::error::{AppError, DenyReason};
use shared::metrics::{AUTHZ_DECISIONS_TOTAL, AUTHZ_DIVERGENCES_TOTAL};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::decision::{DecisionInput, Environment, Evaluation, cover, evaluate};
use super::{ComposedPolicies, GrantCache, PolicyLibrary};
use crate::postgres::authz::{
    DecisionRecord, DivergenceRecord, TenantAuthzState, insert_decision, insert_divergence,
    load_modes, load_permissions, load_support_permissions, proctored_exams, tenant_state,
};
use crate::postgres::{PgTenantUnitOfWork, TenantTx};

/// PolicySet satu tenant pada satu `authz_epoch` (BE §9.7).
struct TenantPolicies {
    epoch: i64,
    policies: Arc<ComposedPolicies>,
}

/// [`Authorizer`] berbasis Cedar. Pool harus terhubung sebagai `ezcbt_app`.
pub struct CedarAuthorizer<C> {
    uow: PgTenantUnitOfWork,
    cache: C,
    library: Arc<PolicyLibrary>,
    engine: cedar_policy::Authorizer,
    tenants: RwLock<HashMap<TenantId, TenantPolicies>>,
}

/// Lingkungan keputusan `action` atas `resource`. Jadwal ujian hanya dibaca untuk aksi pengawasan
/// (ADR-0035).
pub(super) async fn environment(
    tx: &mut TenantTx<'_>,
    state: TenantAuthzState,
    action: Action,
    resource: &Resource,
) -> Result<Environment, sqlx::Error> {
    let exam = resource
        .scope_refs()
        .exam_id
        .filter(|_| ActionGroup::ProctoringActions.contains(action));
    let student = match &resource.target {
        Target::Participant(participant) => Some(participant.id),
        Target::User(user) => Some(user.id.as_uuid()),
        _ => None,
    };
    let proctored = match exam {
        Some(exam) => {
            let found = proctored_exams(tx, &[exam], student).await?.remove(&exam);
            Some(found.unwrap_or_default())
        }
        None => None,
    };
    Ok(Environment {
        proctored,
        ..tenant_environment(state)
    })
}

/// Lingkungan keputusan tanpa ujian tertentu.
fn tenant_environment(state: TenantAuthzState) -> Environment {
    Environment {
        tenant_status: state.status,
        proctor_scope: state.proctor_scope,
        assignment_limits: state.assignment_limits,
        now: state.now,
        proctored: None,
    }
}

fn count(evaluation: &Evaluation) {
    let verdict = &evaluation.enforce;
    metrics::counter!(
        AUTHZ_DECISIONS_TOTAL,
        "decision" => if verdict.allowed { "allow" } else { "deny" },
        "policy_id" => verdict.policy_ids.first().cloned().unwrap_or_default()
    )
    .increment(1);
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> AppError {
    AppError::internal(error)
}

impl<C: GrantCache> CedarAuthorizer<C> {
    pub fn new(pool: PgPool, cache: C, library: Arc<PolicyLibrary>) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
            cache,
            library,
            engine: cedar_policy::Authorizer::new(),
            tenants: RwLock::new(HashMap::new()),
        }
    }

    /// Izin efektif dari cache bila masih berlaku pada epoch tenant dan epoch sesi `state` (Q-073);
    /// selain itu dari PostgreSQL.
    async fn permissions_in(
        &self,
        tx: &mut TenantTx<'_>,
        who: &Principal,
        state: &TenantAuthzState,
    ) -> Result<EffectivePermissions, AppError> {
        let now = OffsetDateTime::now_utc();
        if let Some(cached) = self.cache.get(who.tenant, who.session).await
            && cached.epoch == state.epoch
            && cached.session_epoch == state.session_epoch
            && cached.valid_until.is_none_or(|until| until > now)
        {
            return Ok(cached);
        }
        let permissions = if who.impersonating {
            load_support_permissions(tx, state).await
        } else {
            load_permissions(tx, who.user, who.session, state).await
        }
        .map_err(internal)?;
        self.cache.put(who.tenant, who.session, &permissions).await;
        Ok(permissions)
    }

    /// PolicySet tenant dari cache proses dengan kunci `(tenant, epoch)`; disusun ulang dari
    /// `authz_policies` bila epoch berubah.
    async fn policies_in(
        &self,
        tx: &mut TenantTx<'_>,
        tenant: TenantId,
        epoch: i64,
    ) -> Result<Arc<ComposedPolicies>, AppError> {
        {
            let tenants = self.tenants.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(cached) = tenants.get(&tenant).filter(|cached| cached.epoch == epoch) {
                return Ok(Arc::clone(&cached.policies));
            }
        }
        let modes = load_modes(tx).await.map_err(internal)?;
        let policies = Arc::new(self.library.compose(&modes).map_err(internal)?);
        let mut tenants = self.tenants.write().unwrap_or_else(PoisonError::into_inner);
        let stale = tenants
            .get(&tenant)
            .is_none_or(|cached| cached.epoch < epoch);
        if stale {
            tenants.insert(
                tenant,
                TenantPolicies {
                    epoch,
                    policies: Arc::clone(&policies),
                },
            );
        }
        Ok(policies)
    }

    async fn record(
        tx: &mut TenantTx<'_>,
        input: &DecisionInput<'_>,
        evaluation: &Evaluation,
    ) -> Result<(), AppError> {
        let action = input.action;
        let resource_type = input.resource.kind().entity_type();
        let allowed = evaluation.enforce.allowed;
        if !allowed || action.sensitivity != Sensitivity::Normal {
            insert_decision(
                tx,
                &DecisionRecord {
                    user: input.principal.user,
                    session: input.principal.session.as_uuid(),
                    roles: &input.permissions.roles,
                    action: action.key,
                    resource_type,
                    resource_id: input.resource.id(),
                    allowed,
                    rbac_granted: evaluation.rbac_granted,
                    policy_ids: &evaluation.enforce.policy_ids,
                    mode: PolicyMode::Enforce,
                },
            )
            .await
            .map_err(internal)?;
        }
        if let Some(shadow) = evaluation.divergence() {
            insert_divergence(
                tx,
                &DivergenceRecord {
                    user: input.principal.user,
                    session: input.principal.session.as_uuid(),
                    action: action.key,
                    resource_type,
                    resource_id: input.resource.id(),
                    enforce_allowed: allowed,
                    shadow_allowed: shadow.allowed,
                    policy_ids: &shadow.policy_ids,
                },
            )
            .await
            .map_err(internal)?;
            for policy in shadow
                .policy_ids
                .iter()
                .chain(&evaluation.enforce.policy_ids)
            {
                metrics::counter!(
                    AUTHZ_DIVERGENCES_TOTAL,
                    "policy_id" => policy.clone(),
                    "tenant" => input.principal.tenant.to_string()
                )
                .increment(1);
            }
        }
        Ok(())
    }
}

/// `forbidden` dengan izin dan kebijakan penentu, atau `tenant_suspended` bila ABAC-03 yang
/// menolak (Q-066).
fn denial(action: Action, policy_ids: &[String]) -> AppError {
    if policy_ids.iter().any(|id| id == TENANT_SUSPENDED_POLICY) {
        return AppError::Forbidden {
            reason: DenyReason::TenantSuspended,
            details: json!({}),
        };
    }
    let mut details = serde_json::Map::new();
    details.insert("permission".to_owned(), json!(action.key));
    if let Some(policy) = policy_ids.first() {
        details.insert("policy_id".to_owned(), json!(policy));
    }
    AppError::Forbidden {
        reason: DenyReason::Forbidden,
        details: Value::Object(details),
    }
}

impl<C: GrantCache> Authorizer for CedarAuthorizer<C> {
    async fn authorize(
        &self,
        who: &Principal,
        action: Action,
        resource: &Resource,
    ) -> Result<(), AppError> {
        let mut tx = self.uow.begin(who.tenant).await.map_err(internal)?;
        let state = tenant_state(&mut tx, who.session).await.map_err(internal)?;
        let permissions = self.permissions_in(&mut tx, who, &state).await?;
        let policies = self.policies_in(&mut tx, who.tenant, state.epoch).await?;
        let environment = environment(&mut tx, state, action, resource)
            .await
            .map_err(internal)?;
        let input = DecisionInput {
            principal: who,
            permissions: &permissions,
            action,
            resource,
            environment: &environment,
        };
        let evaluation = evaluate(&self.engine, &policies, &input);
        // Log gagal ditulis = request gagal, sehingga izin sensitif tidak pernah dipakai tanpa
        // tercatat.
        Self::record(&mut tx, &input, &evaluation).await?;
        tx.commit().await.map_err(internal)?;

        count(&evaluation);
        if evaluation.enforce.allowed {
            Ok(())
        } else {
            Err(denial(action, &evaluation.enforce.policy_ids))
        }
    }

    async fn exam_coverage(
        &self,
        who: &Principal,
        action: Action,
        exam: &ExamRef,
    ) -> Result<ExamCoverage, AppError> {
        let mut tx = self.uow.begin(who.tenant).await.map_err(internal)?;
        let state = tenant_state(&mut tx, who.session).await.map_err(internal)?;
        let permissions = self.permissions_in(&mut tx, who, &state).await?;
        let policies = self.policies_in(&mut tx, who.tenant, state.epoch).await?;
        let whole = Resource {
            tenant: who.tenant,
            target: Target::Exam(exam.clone()),
        };
        let environment = environment(&mut tx, state, action, &whole)
            .await
            .map_err(internal)?;
        let covered = cover(
            &self.engine,
            &policies,
            who,
            &permissions,
            action,
            exam,
            &environment,
        );
        let input = DecisionInput {
            principal: who,
            permissions: &permissions,
            action,
            resource: &covered.resource,
            environment: &environment,
        };
        // Sama dengan `authorize`: log gagal ditulis = request gagal.
        Self::record(&mut tx, &input, &covered.evaluation).await?;
        tx.commit().await.map_err(internal)?;
        count(&covered.evaluation);
        covered
            .coverage
            .ok_or_else(|| denial(action, &covered.evaluation.enforce.policy_ids))
    }

    async fn supervision(
        &self,
        who: &Principal,
        action: Action,
        exams: &[ExamRef],
    ) -> Result<Supervision, AppError> {
        let mut tx = self.uow.begin(who.tenant).await.map_err(internal)?;
        let state = tenant_state(&mut tx, who.session).await.map_err(internal)?;
        let permissions = self.permissions_in(&mut tx, who, &state).await?;
        let policies = self.policies_in(&mut tx, who.tenant, state.epoch).await?;
        let proctoring = ActionGroup::ProctoringActions.contains(action);
        let mut proctored = HashMap::new();
        if proctoring && !exams.is_empty() {
            let ids: Vec<_> = exams.iter().map(|exam| exam.id).collect();
            proctored = proctored_exams(&mut tx, &ids, None)
                .await
                .map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        let mut environment = tenant_environment(state);
        environment.proctored = proctoring.then(Default::default);
        let school = evaluate(
            &self.engine,
            &policies,
            &DecisionInput {
                principal: who,
                permissions: &permissions,
                action,
                resource: &Resource {
                    tenant: who.tenant,
                    target: Target::Exam(unassigned_exam()),
                },
                environment: &environment,
            },
        );
        let exams = exams
            .iter()
            .map(|exam| {
                environment.proctored =
                    proctoring.then(|| proctored.remove(&exam.id).unwrap_or_default());
                cover(
                    &self.engine,
                    &policies,
                    who,
                    &permissions,
                    action,
                    exam,
                    &environment,
                )
                .coverage
            })
            .collect();
        Ok(Supervision {
            school: school.enforce.allowed,
            exams,
        })
    }

    async fn effective_permissions(
        &self,
        who: &Principal,
    ) -> Result<EffectivePermissions, AppError> {
        let mut tx = self.uow.begin(who.tenant).await.map_err(internal)?;
        let state = tenant_state(&mut tx, who.session).await.map_err(internal)?;
        let permissions = self.permissions_in(&mut tx, who, &state).await?;
        tx.commit().await.map_err(internal)?;
        Ok(permissions)
    }
}

/// Ujian tanpa pemilik dan tanpa penugasan: diizinkan hanya bagi yang mengawasi seluruh sekolah
/// (ADR-0036). Izin pengawasan tidak berlaku atas sumber daya `Tenant`.
fn unassigned_exam() -> ExamRef {
    ExamRef {
        id: Uuid::nil(),
        owner: UserId::from_uuid(Uuid::nil()),
        status: String::new(),
        class_id: None,
        subject_id: None,
    }
}

impl<C: GrantCache> RouteGuard for CedarAuthorizer<C> {
    async fn permit_route(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        let mut tx = self.uow.begin(who.tenant).await.map_err(internal)?;
        let state = tenant_state(&mut tx, who.session).await.map_err(internal)?;
        let permissions = self.permissions_in(&mut tx, who, &state).await?;
        // Cakupan apa pun cukup di tingkat rute; cakupan dicocokkan use case setelah sumber daya
        // dimuat (Q-079).
        if permissions
            .grants
            .iter()
            .any(|grant| grant.permission == action.key)
        {
            tx.commit().await.map_err(internal)?;
            return Ok(());
        }
        // Log gagal ditulis = request gagal, sama dengan `authorize`.
        insert_decision(
            &mut tx,
            &DecisionRecord {
                user: who.user,
                session: who.session.as_uuid(),
                roles: &permissions.roles,
                action: action.key,
                resource_type: ResourceKind::Tenant.entity_type(),
                resource_id: None,
                allowed: false,
                rbac_granted: false,
                policy_ids: &[],
                mode: PolicyMode::Enforce,
            },
        )
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        // Hanya penolakan yang dihitung: izin yang lolos diputuskan dan dihitung lagi oleh use case.
        metrics::counter!(AUTHZ_DECISIONS_TOTAL, "decision" => "deny", "policy_id" => "")
            .increment(1);
        Err(denial(action, &[]))
    }
}
