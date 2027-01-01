//! Pembangun request Cedar bertipe dan evaluasi satu keputusan (BE §9.6 langkah 2–5, ADR-0009
//! opsi B). Murni, tanpa I/O: [`super::CedarAuthorizer`] memuat data, fungsi ini memutuskan.
//!
//! Request dibangun tanpa validasi skema; tes kebijakan memanggil [`build`] dengan skema (opsi A),
//! sehingga ketidaksesuaian tipe antara kode ini dan skema tertangkap di tes.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::IpAddr;
use std::str::FromStr;
use std::sync::LazyLock;

use application::ports::authz::{
    Action, EffectivePermissions, ExamPartRef, ExamRef, Grant, Principal, Resource, Target,
};
use cedar_policy::{
    AuthorizationError, Authorizer, Context, Decision, Entities, Entity, EntityId, EntityTypeName,
    EntityUid, PolicySet, Request, RestrictedExpression, Schema,
};
use domain::authz::assignment_window::{AssignmentLimits, SessionWindow};
use domain::authz::constraints::AssignmentScope;
use domain::authz::exam_coverage::ExamCoverage;
use domain::authz::policy::{ActionGroup, TENANT_MATCH_POLICY};
use domain::authz::{ResourceKind, RoleId};
use domain::identity::UserId;
use time::OffsetDateTime;
use uuid::Uuid;

use super::CedarError;
use super::library::ComposedPolicies;

/// Atribut lingkungan request (BE §9.6 context, PRD 3.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    /// `tenants.status`.
    pub tenant_status: String,
    /// `tenant_settings.proctor_scope`.
    pub proctor_scope: String,
    pub assignment_limits: AssignmentLimits,
    pub now: OffsetDateTime,
    /// Ujian yang diawasi; hanya diisi untuk aksi pengawasan atas sebuah ujian.
    pub proctored: Option<ProctoredExam>,
}

/// Jadwal dan pemilik paket soal ujian yang diawasi (ABAC-06, ABAC-07; ADR-0035).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProctoredExam {
    pub windows: Vec<SessionWindow>,
    pub package_owner: Option<UserId>,
}

impl Environment {
    /// Salah satu `grants` berlaku pada jam ini (ABAC-06). Operator ke atas dan, selama
    /// `all_exams`, penugasan sekolah tidak dibatasi waktu. Tanpa penugasan ujian, sesi, atau ruang
    /// tidak ada yang dibatasi di sini; itu urusan ABAC-05.
    fn assignment_window_ok(&self, grants: &[&Grant], action: Action, resource: &Resource) -> bool {
        let Some(exam) = &self.proctored else {
            return true;
        };
        let unlimited = |grant: &&Grant| {
            grant.via_admin_branch
                || (grant.scope == AssignmentScope::Tenant && self.proctor_scope == "all_exams")
        };
        if grants.iter().any(unlimited) {
            return true;
        }
        let student_slot = resource.scope_refs().session_slot_id;
        let mut scoped = grants
            .iter()
            .filter(|grant| grant.scope != AssignmentScope::Tenant)
            .peekable();
        scoped.peek().is_none()
            || scoped.any(|grant| {
                let assigned_slot = match grant.scope {
                    AssignmentScope::ExamSession {
                        session_slot_id, ..
                    } => Some(session_slot_id),
                    _ => None,
                };
                self.assignment_limits.is_open(
                    action.key,
                    &exam.windows,
                    student_slot.or(assigned_slot),
                    self.now,
                )
            })
    }

    /// Pelaku memiliki paket soal ujian yang diawasi (ABAC-07).
    fn conflict_of_interest(&self, who: &Principal) -> bool {
        self.proctored
            .as_ref()
            .is_some_and(|exam| exam.package_owner == Some(who.user))
    }
}

/// Masukan satu keputusan.
#[derive(Debug, Clone, Copy)]
pub struct DecisionInput<'a> {
    pub principal: &'a Principal,
    pub permissions: &'a EffectivePermissions,
    pub action: Action,
    pub resource: &'a Resource,
    pub environment: &'a Environment,
}

/// Hasil evaluasi satu PolicySet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub allowed: bool,
    /// `@id` kebijakan penentu, terurut. Kosong bila ditolak karena tidak ada `permit` yang
    /// berlaku (RBAC tidak memberi izin).
    pub policy_ids: Vec<String>,
}

/// Hasil [`evaluate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub rbac_granted: bool,
    /// Keputusan PolicySet `enforce`, yang ditegakkan.
    pub enforce: Verdict,
    /// Keputusan `enforce` + `shadow` bila tenant punya kebijakan `shadow`.
    pub shadow: Option<Verdict>,
}

impl Evaluation {
    /// Keputusan shadow yang berbeda dari keputusan enforce (divergensi, PRD 3.8).
    pub fn divergence(&self) -> Option<&Verdict> {
        self.shadow
            .as_ref()
            .filter(|shadow| shadow.allowed != self.enforce.allowed)
    }
}

struct Names {
    user: EntityTypeName,
    role: EntityTypeName,
    action: EntityTypeName,
    tenant: EntityTypeName,
    exam: EntityTypeName,
    participant: EntityTypeName,
    package: EntityTypeName,
}

/// Nama tipe entitas; teks tetap yang sudah diuji, sehingga parse tidak pernah gagal.
static NAMES: LazyLock<Option<Names>> = LazyLock::new(|| {
    let name = |text: &str| EntityTypeName::from_str(text).ok();
    Some(Names {
        user: name("User")?,
        role: name("Role")?,
        action: name("Action")?,
        tenant: name(ResourceKind::Tenant.entity_type())?,
        exam: name(ResourceKind::Exam.entity_type())?,
        participant: name(ResourceKind::Participant.entity_type())?,
        package: name(ResourceKind::QuestionPackage.entity_type())?,
    })
});

fn names() -> Result<&'static Names, CedarError> {
    NAMES
        .as_ref()
        .ok_or_else(|| CedarError::request("nama tipe entitas"))
}

fn uid(ty: &EntityTypeName, id: impl ToString) -> EntityUid {
    EntityUid::from_type_name_and_id(ty.clone(), EntityId::new(id.to_string()))
}

fn user_uid(names: &Names, user: UserId) -> EntityUid {
    uid(&names.user, user)
}

fn entity(
    id: EntityUid,
    attrs: impl IntoIterator<Item = (&'static str, RestrictedExpression)>,
    parents: HashSet<EntityUid>,
) -> Result<Entity, CedarError> {
    let attrs: HashMap<String, RestrictedExpression> = attrs
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    Entity::new(id, attrs, parents).map_err(|error| CedarError::request(error.to_string()))
}

/// Entitas sumber daya (beserta entitas yang dirujuknya) dan UID-nya.
fn resource_entities(
    names: &Names,
    principal: &Principal,
    resource: &Resource,
    out: &mut Vec<Entity>,
) -> Result<EntityUid, CedarError> {
    let exam_entity = |exam: &application::ports::authz::ExamRef| {
        entity(
            uid(&names.exam, exam.id),
            [
                (
                    "owner",
                    RestrictedExpression::new_entity_uid(user_uid(names, exam.owner)),
                ),
                (
                    "status",
                    RestrictedExpression::new_string(exam.status.clone()),
                ),
            ],
            HashSet::new(),
        )
    };
    Ok(match &resource.target {
        Target::Tenant => {
            let id = uid(&names.tenant, resource.tenant);
            out.push(Entity::new_no_attrs(id.clone(), HashSet::new()));
            id
        }
        Target::Exam(exam) | Target::ExamPart(ExamPartRef { exam, .. }) => {
            let id = uid(&names.exam, exam.id);
            out.push(exam_entity(exam)?);
            id
        }
        Target::Participant(participant) => {
            let id = uid(&names.participant, participant.id);
            out.push(exam_entity(&participant.exam)?);
            out.push(entity(
                id.clone(),
                [(
                    "exam",
                    RestrictedExpression::new_entity_uid(uid(&names.exam, participant.exam.id)),
                )],
                HashSet::new(),
            )?);
            id
        }
        Target::QuestionPackage(package) => {
            let id = uid(&names.package, package.id);
            let shared = package
                .shared_with
                .iter()
                .map(|user| RestrictedExpression::new_entity_uid(user_uid(names, *user)));
            out.push(entity(
                id.clone(),
                [
                    (
                        "owner",
                        RestrictedExpression::new_entity_uid(user_uid(names, package.owner)),
                    ),
                    ("shared_with", RestrictedExpression::new_set(shared)),
                ],
                HashSet::new(),
            )?);
            id
        }
        Target::User(user) => {
            let id = user_uid(names, user.id);
            // Akun sendiri: entitas principal sudah ada.
            if user.id != principal.user {
                out.push(entity(
                    id.clone(),
                    [("impersonating", RestrictedExpression::new_bool(false))],
                    HashSet::new(),
                )?);
            }
            id
        }
    })
}

/// Membangun request Cedar dan entitasnya. `schema` = `None` di jalur produksi (opsi B); tes
/// memberi skema (opsi A), dan Cedar lalu menambahkan sendiri entitas action dari skema.
pub fn build(
    input: &DecisionInput<'_>,
    schema: Option<&Schema>,
) -> Result<(Request, Entities, bool), CedarError> {
    let names = names()?;
    let DecisionInput {
        principal,
        permissions,
        action,
        resource,
        environment,
    } = *input;

    let grants: Vec<_> = permissions.matching(action.key, resource).collect();
    let rbac_granted = !grants.is_empty();
    let scope_kinds: BTreeSet<&str> = grants
        .iter()
        .map(|grant| grant.scope.scope_type().as_str())
        .collect();

    let mut entities = Vec::new();
    let roles: HashSet<EntityUid> = permissions
        .roles
        .iter()
        .map(|role: &RoleId| uid(&names.role, role))
        .collect();
    entities.extend(
        roles
            .iter()
            .map(|role| Entity::new_no_attrs(role.clone(), HashSet::new())),
    );
    let principal_uid = user_uid(names, principal.user);
    entities.push(entity(
        principal_uid.clone(),
        [(
            "impersonating",
            RestrictedExpression::new_bool(principal.impersonating),
        )],
        roles,
    )?);
    let resource_uid = resource_entities(names, principal, resource, &mut entities)?;
    let action_uid = uid(&names.action, action.key);
    if schema.is_none() {
        let groups = ActionGroup::of(action)
            .map(|group| uid(&names.action, group.name()))
            .collect();
        entities.push(Entity::new_no_attrs(action_uid.clone(), groups));
    }

    let context = Context::from_pairs([
        (
            "rbac_granted".to_owned(),
            RestrictedExpression::new_bool(rbac_granted),
        ),
        (
            "grant_scope_kinds".to_owned(),
            RestrictedExpression::new_set(
                scope_kinds
                    .iter()
                    .map(|kind| RestrictedExpression::new_string((*kind).to_owned())),
            ),
        ),
        (
            "granted_via_admin_branch".to_owned(),
            RestrictedExpression::new_bool(grants.iter().any(|grant| grant.via_admin_branch)),
        ),
        (
            "granted_via_curriculum_branch".to_owned(),
            RestrictedExpression::new_bool(grants.iter().any(|grant| grant.via_curriculum_branch)),
        ),
        (
            "tenant_status".to_owned(),
            RestrictedExpression::new_string(environment.tenant_status.clone()),
        ),
        (
            "proctor_scope".to_owned(),
            RestrictedExpression::new_string(environment.proctor_scope.clone()),
        ),
        (
            "assignment_window_ok".to_owned(),
            RestrictedExpression::new_bool(
                environment.assignment_window_ok(&grants, action, resource),
            ),
        ),
        (
            "conflict_of_interest".to_owned(),
            RestrictedExpression::new_bool(environment.conflict_of_interest(principal)),
        ),
        ("client_ip".to_owned(), ip(principal.client_ip)),
    ])
    .map_err(|error| CedarError::request(error.to_string()))?;

    let entities = Entities::from_entities(entities, schema)
        .map_err(|error| CedarError::request(error.to_string()))?;
    let request = Request::new(principal_uid, action_uid, resource_uid, context, schema)
        .map_err(|error| CedarError::request(error.to_string()))?;
    Ok((request, entities, rbac_granted))
}

fn ip(addr: IpAddr) -> RestrictedExpression {
    RestrictedExpression::new_ip(addr.to_string())
}

/// Mengevaluasi satu PolicySet. Galat evaluasi kebijakan mana pun menjadi penolakan (gagal
/// tertutup, BE §9.8), dengan ID kebijakan yang galat sebagai penentu.
fn decide(
    engine: &Authorizer,
    request: &Request,
    policies: &PolicySet,
    entities: &Entities,
) -> Verdict {
    let response = engine.is_authorized(request, policies, entities);
    let diagnostics = response.diagnostics();
    let mut errored: Vec<String> = diagnostics
        .errors()
        .map(|error| match error {
            AuthorizationError::PolicyEvaluationError(error) => error.policy_id().to_string(),
        })
        .collect();
    if !errored.is_empty() {
        tracing::error!(policies = ?errored, "galat evaluasi kebijakan Cedar; aksi ditolak");
        errored.sort();
        errored.dedup();
        return Verdict {
            allowed: false,
            policy_ids: errored,
        };
    }
    let mut policy_ids: Vec<String> = diagnostics.reason().map(ToString::to_string).collect();
    policy_ids.sort();
    Verdict {
        allowed: response.decision() == Decision::Allow,
        policy_ids,
    }
}

/// Hasil [`cover`]: cakupannya (`None` bila ditolak) dan keputusan penentunya untuk log.
pub struct Covered {
    pub coverage: Option<ExamCoverage>,
    pub resource: Resource,
    pub evaluation: Evaluation,
}

/// Bagian `exam` yang dicakup `action` (ADR-0036). Ujian utuh diputuskan lebih dulu; bila ditolak,
/// setiap sesi dan ruang yang ditugaskan kepada pelaku diputuskan dengan kebijakan yang sama.
///
/// Penentunya adalah keputusan yang hasilnya dipakai. Di antara beberapa bagian, yang divergensinya
/// ada didahulukan agar kebijakan `shadow` tetap terlihat.
pub fn cover(
    engine: &Authorizer,
    policies: &ComposedPolicies,
    principal: &Principal,
    permissions: &EffectivePermissions,
    action: Action,
    exam: &ExamRef,
    environment: &Environment,
) -> Covered {
    let decide = |target: Target| {
        let resource = Resource {
            tenant: principal.tenant,
            target,
        };
        let evaluation = evaluate(
            engine,
            policies,
            &DecisionInput {
                principal,
                permissions,
                action,
                resource: &resource,
                environment,
            },
        );
        (resource, evaluation)
    };
    let (resource, evaluation) = decide(Target::Exam(exam.clone()));
    if evaluation.enforce.allowed {
        return Covered {
            coverage: Some(ExamCoverage::Whole),
            resource,
            evaluation,
        };
    }
    let assigned: BTreeSet<(Option<Uuid>, Option<Uuid>)> = permissions
        .grants
        .iter()
        .filter(|grant| grant.permission == action.key && grant.scope.exam_id() == Some(exam.id))
        .map(|grant| (grant.scope.session_slot_id(), grant.scope.room_id()))
        .filter(|part| *part != (None, None))
        .collect();
    let mut session_slots = BTreeSet::new();
    let mut rooms = BTreeSet::new();
    // Tanpa penugasan sekolah atau ujian, alasan penolakannya ada di bagiannya.
    let mut undecided = !evaluation.rbac_granted;
    let mut deciding = (resource, evaluation);
    for (session_slot_id, room_id) in assigned {
        let (resource, evaluation) = decide(Target::ExamPart(ExamPartRef {
            exam: exam.clone(),
            session_slot_id,
            room_id,
        }));
        let allowed = evaluation.enforce.allowed;
        if allowed {
            session_slots.extend(session_slot_id);
            rooms.extend(room_id);
        }
        let current = &deciding.1;
        if undecided
            || (allowed
                && (!current.enforce.allowed
                    || (current.divergence().is_none() && evaluation.divergence().is_some())))
        {
            deciding = (resource, evaluation);
            undecided = false;
        }
    }
    let (resource, evaluation) = deciding;
    Covered {
        coverage: (!session_slots.is_empty() || !rooms.is_empty()).then_some(ExamCoverage::Parts {
            session_slots,
            rooms,
        }),
        resource,
        evaluation,
    }
}

fn denied_by(policy: &str) -> Verdict {
    Verdict {
        allowed: false,
        policy_ids: vec![policy.to_owned()],
    }
}

/// ABAC-01 di Rust, lalu PolicySet `enforce` (dan `shadow` bila ada) Cedar (BE §9.6). Tidak pernah
/// galat: masukan yang tidak dapat dibangun menjadi penolakan.
pub fn evaluate(
    engine: &Authorizer,
    policies: &ComposedPolicies,
    input: &DecisionInput<'_>,
) -> Evaluation {
    let rbac_granted = input
        .permissions
        .matching(input.action.key, input.resource)
        .next()
        .is_some();
    if input.principal.tenant != input.resource.tenant {
        return Evaluation {
            rbac_granted,
            enforce: denied_by(TENANT_MATCH_POLICY),
            shadow: None,
        };
    }
    if !input.action.resources.contains(&input.resource.kind()) {
        tracing::error!(
            action = input.action.key,
            resource = input.resource.kind().entity_type(),
            "jenis sumber daya tidak sesuai action; aksi ditolak"
        );
        return Evaluation {
            rbac_granted,
            enforce: Verdict {
                allowed: false,
                policy_ids: Vec::new(),
            },
            shadow: None,
        };
    }
    let (request, entities, rbac_granted) = match build(input, None) {
        Ok(built) => built,
        Err(error) => {
            tracing::error!(%error, "request Cedar gagal dibangun; aksi ditolak");
            return Evaluation {
                rbac_granted,
                enforce: Verdict {
                    allowed: false,
                    policy_ids: Vec::new(),
                },
                shadow: None,
            };
        }
    };
    let enforce = decide(engine, &request, &policies.enforce, &entities);
    let shadow = policies
        .shadow
        .as_ref()
        .map(|shadow| decide(engine, &request, shadow, &entities));
    Evaluation {
        rbac_granted,
        enforce,
        shadow,
    }
}

#[cfg(test)]
mod tests {
    //! Tes kebijakan (BE §9.6, ADR-0009 opsi A): setiap kasus diputuskan dua kali, lewat
    //! [`evaluate`] (jalur produksi, tanpa skema) dan lewat [`build`] dengan skema, dan keduanya
    //! harus sama. Request atau entitas yang tidak sesuai skema membuat tes gagal.

    use std::net::Ipv4Addr;

    use application::ports::authz::{
        ExamRef, Grant, ParticipantRef, QuestionPackageRef, UserExamRef, UserRef,
    };
    use domain::authz::catalog::permission;
    use domain::authz::policy::PolicyMode;
    use domain::identity::SessionId;
    use domain::tenant::TenantId;
    use time::Duration;
    use uuid::Uuid;

    use super::*;
    use crate::cedar::PolicyLibrary;
    use crate::cedar::library::{DEFAULTS_FILE, POLICY_FILES, SCHEMA_FILE};

    const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0xa1));
    const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0xb1));
    const ME: UserId = UserId::from_uuid(Uuid::from_u128(0x11));
    const OTHER: UserId = UserId::from_uuid(Uuid::from_u128(0x12));
    const ROLE: RoleId = RoleId::from_uuid(Uuid::from_u128(0x21));
    const EXAM: Uuid = Uuid::from_u128(0x31);

    fn principal(impersonating: bool) -> Principal {
        Principal {
            tenant: A,
            user: ME,
            session: SessionId::from_uuid(Uuid::from_u128(0x41)),
            impersonating,
            client_ip: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
        }
    }

    fn action(key: &str) -> Action {
        permission(key).unwrap()
    }

    /// Grant cakupan tenant untuk `keys`; `curriculum` = lewat cabang kurikulum.
    fn grants(keys: &[&str], curriculum: bool) -> EffectivePermissions {
        EffectivePermissions {
            epoch: 1,
            session_epoch: 0,
            roles: vec![ROLE],
            grants: keys
                .iter()
                .map(|key| Grant {
                    permission: (*key).to_owned(),
                    role: ROLE,
                    scope: AssignmentScope::Tenant,
                    via_admin_branch: false,
                    via_curriculum_branch: curriculum,
                })
                .collect(),
            valid_until: None,
        }
    }

    fn exam(owner: UserId) -> ExamRef {
        ExamRef {
            id: EXAM,
            owner,
            status: "uji".to_owned(),
            class_id: None,
            subject_id: None,
        }
    }

    fn on(target: Target) -> Resource {
        Resource { tenant: A, target }
    }

    fn env(status: &str) -> Environment {
        Environment {
            tenant_status: status.to_owned(),
            proctor_scope: "all_exams".to_owned(),
            assignment_limits: AssignmentLimits {
                before: Duration::minutes(30),
                after: Duration::minutes(60),
            },
            now: OffsetDateTime::UNIX_EPOCH,
            proctored: None,
        }
    }

    fn library() -> PolicyLibrary {
        PolicyLibrary::embedded().unwrap()
    }

    /// Keputusan enforce lewat [`evaluate`], setelah dipastikan sama dengan evaluasi bertipe skema.
    fn decide_both(
        library: &PolicyLibrary,
        modes: &HashMap<String, PolicyMode>,
        input: &DecisionInput<'_>,
    ) -> Evaluation {
        let engine = Authorizer::new();
        let policies = library.compose(modes).unwrap();
        let evaluation = evaluate(&engine, &policies, input);
        if input.principal.tenant == input.resource.tenant
            && input.action.resources.contains(&input.resource.kind())
        {
            let (request, entities, rbac) = build(input, Some(library.schema())).unwrap();
            let typed = |policies| decide(&engine, &request, policies, &entities);
            assert_eq!(
                (
                    typed(&policies.enforce),
                    policies.shadow.as_ref().map(typed)
                ),
                (evaluation.enforce.clone(), evaluation.shadow.clone()),
                "opsi A dan B berbeda"
            );
            assert_eq!(rbac, evaluation.rbac_granted);
        }
        evaluation
    }

    struct Case<'a> {
        who: Principal,
        permissions: EffectivePermissions,
        action: &'a str,
        resource: Resource,
        status: &'a str,
        proctor_scope: &'a str,
        proctored: Option<ProctoredExam>,
        modes: HashMap<String, PolicyMode>,
    }

    impl Case<'_> {
        fn new<'a>(
            action: &'a str,
            permissions: EffectivePermissions,
            resource: Resource,
        ) -> Case<'a> {
            Case {
                who: principal(false),
                permissions,
                action,
                resource,
                status: "active",
                proctor_scope: "all_exams",
                proctored: None,
                modes: HashMap::new(),
            }
        }

        fn evaluation(&self) -> Evaluation {
            let environment = Environment {
                proctor_scope: self.proctor_scope.to_owned(),
                proctored: self.proctored.clone(),
                ..env(self.status)
            };
            let input = DecisionInput {
                principal: &self.who,
                permissions: &self.permissions,
                action: action(self.action),
                resource: &self.resource,
                environment: &environment,
            };
            decide_both(&library(), &self.modes, &input)
        }

        fn verdict(&self) -> Verdict {
            self.evaluation().enforce
        }
    }

    fn allowed(policy_ids: &[&str]) -> Verdict {
        Verdict {
            allowed: true,
            policy_ids: policy_ids.iter().map(|id| (*id).to_owned()).collect(),
        }
    }

    fn denied(policy_ids: &[&str]) -> Verdict {
        Verdict {
            allowed: false,
            ..allowed(policy_ids)
        }
    }

    #[test]
    fn base_hanya_mengizinkan_yang_diberi_rbac() {
        let tenant = || on(Target::Tenant);
        assert_eq!(
            Case::new("users:view", grants(&["users:view"], false), tenant()).verdict(),
            allowed(&["BASE"])
        );
        assert_eq!(
            Case::new("users:manage", grants(&["users:view"], false), tenant()).verdict(),
            denied(&[])
        );
    }

    #[test]
    fn abac_01_tenant_berbeda_ditolak_walau_diberi_rbac() {
        let mut case = Case::new(
            "users:view",
            grants(&["users:view"], false),
            on(Target::Tenant),
        );
        case.resource.tenant = B;
        assert_eq!(case.verdict(), denied(&["ABAC-01"]));
    }

    #[test]
    fn abac_02_konten_milik_sendiri_atau_dibagikan() {
        let package = |owner, shared_with| {
            on(Target::QuestionPackage(QuestionPackageRef {
                id: Uuid::from_u128(0x51),
                owner,
                shared_with,
                subject_id: None,
            }))
        };
        let guru = || grants(&["questions:update", "exams:update"], false);
        let case = |resource| Case::new("questions:update", guru(), resource).verdict();
        assert_eq!(case(package(ME, vec![])), allowed(&["BASE"]));
        assert_eq!(case(package(OTHER, vec![ME])), allowed(&["BASE"]));
        assert_eq!(case(package(OTHER, vec![])), denied(&["ABAC-02"]));
        assert_eq!(
            Case::new("exams:update", guru(), on(Target::Exam(exam(OTHER)))).verdict(),
            denied(&["ABAC-02"])
        );
        assert_eq!(
            Case::new("exams:update", guru(), on(Target::Exam(exam(ME)))).verdict(),
            allowed(&["BASE"])
        );
        // Cabang kurikulum tidak dibatasi kepemilikan.
        assert_eq!(
            Case::new(
                "questions:update",
                grants(&["questions:update"], true),
                package(OTHER, vec![])
            )
            .verdict(),
            allowed(&["BASE"])
        );
    }

    #[test]
    fn abac_03_tenant_ditangguhkan_hanya_baca_dan_ujian_berjalan() {
        let participant = || {
            on(Target::Participant(ParticipantRef {
                id: Uuid::from_u128(0x61),
                exam: exam(OTHER),
                session_slot_id: None,
                room_id: None,
                class_id: None,
            }))
        };
        let suspended = |action, resource| {
            let mut case = Case::new(action, grants(&[action], true), resource);
            case.status = "suspended";
            case.verdict()
        };
        assert_eq!(
            suspended("exams:update", on(Target::Exam(exam(ME)))),
            denied(&["ABAC-03"])
        );
        assert_eq!(
            suspended("users:manage", on(Target::Tenant)),
            denied(&["ABAC-03"])
        );
        for read in ["exams:view", "exams:monitor"] {
            assert_eq!(
                suspended(read, on(Target::Exam(exam(ME)))),
                allowed(&["BASE"])
            );
        }
        assert_eq!(
            suspended("access:review", on(Target::Tenant)),
            allowed(&["BASE"])
        );
        assert_eq!(suspended("answers:save", participant()), allowed(&["BASE"]));
        assert_eq!(suspended("exams:submit", participant()), allowed(&["BASE"]));
    }

    #[test]
    fn abac_04_impersonasi_menolak_aksi_terlarang() {
        let impersonated = |action, resource| {
            let mut case = Case::new(action, grants(&[action], true), resource);
            case.who.impersonating = true;
            case.verdict()
        };
        let other = || {
            on(Target::User(UserRef {
                id: OTHER,
                class_id: None,
                exam: None,
            }))
        };
        let own_exam = || on(Target::Exam(exam(ME)));
        assert_eq!(
            impersonated("exports:create", own_exam()),
            denied(&["ABAC-04"])
        );
        assert_eq!(
            impersonated("credentials:decrypt", other()),
            denied(&["ABAC-04"])
        );
        assert_eq!(
            impersonated("access:manage", on(Target::Tenant)),
            denied(&["ABAC-04"])
        );
        assert_eq!(
            impersonated("exams:delete", own_exam()),
            denied(&["ABAC-04"])
        );
        assert_eq!(impersonated("exams:view", own_exam()), allowed(&["BASE"]));
        assert_eq!(impersonated("accounts:unlock", other()), allowed(&["BASE"]));
    }

    const SLOT: Uuid = Uuid::from_u128(0x71);
    const ROOM: Uuid = Uuid::from_u128(0x72);

    fn scoped(key: &str, scope: AssignmentScope) -> EffectivePermissions {
        let mut permissions = grants(&[key], false);
        permissions.grants[0].scope = scope;
        permissions
    }

    /// Sumber daya `action` pengawasan: siswa di sesi [`SLOT`] dan ruang [`ROOM`] ujian [`EXAM`].
    fn proctored(def: Action) -> Resource {
        on(match def.resources[0] {
            ResourceKind::Exam => Target::Exam(exam(OTHER)),
            ResourceKind::Participant => Target::Participant(ParticipantRef {
                id: Uuid::from_u128(0x61),
                exam: exam(OTHER),
                session_slot_id: Some(SLOT),
                room_id: Some(ROOM),
                class_id: None,
            }),
            _ => Target::User(UserRef {
                id: OTHER,
                class_id: None,
                exam: Some(UserExamRef {
                    id: EXAM,
                    session_slot_id: Some(SLOT),
                    room_id: Some(ROOM),
                }),
            }),
        })
    }

    /// Hasil bila ABAC-05 ditegakkan; mode bawaannya `shadow`, jadi keputusannya sendiri tetap izin.
    fn assigned_only(mut case: Case<'_>) -> Verdict {
        case.proctor_scope = "assigned_only";
        let evaluation = case.evaluation();
        assert_eq!(evaluation.enforce, allowed(&["BASE"]), "{}", case.action);
        evaluation.shadow.unwrap()
    }

    #[test]
    fn abac_05_aksi_pengawasan_butuh_penugasan_saat_assigned_only() {
        for def in ActionGroup::ProctoringActions.members() {
            let key = def.key;
            let tenant_wide = || Case::new(key, grants(&[key], false), proctored(def));
            assert_eq!(assigned_only(tenant_wide()), denied(&["ABAC-05"]), "{key}");
            let bawaan = tenant_wide().evaluation();
            assert_eq!(bawaan.divergence(), None, "{key}");
            assert_eq!(bawaan.enforce, allowed(&["BASE"]), "{key}");

            let assigned = |scope| Case::new(key, scoped(key, scope), proctored(def));
            let in_exam = AssignmentScope::Exam { exam_id: EXAM };
            assert_eq!(
                assigned_only(assigned(in_exam)),
                allowed(&["BASE"]),
                "{key}"
            );
            // Penugasan sesi atau ruang tidak mencakup sebuah ujian utuh (F2-09.3).
            if def.resources[0] == ResourceKind::Exam {
                continue;
            }
            for scope in [
                AssignmentScope::ExamSession {
                    exam_id: EXAM,
                    session_slot_id: SLOT,
                },
                AssignmentScope::ExamRoom {
                    exam_id: EXAM,
                    room_id: ROOM,
                },
            ] {
                assert_eq!(assigned_only(assigned(scope)), allowed(&["BASE"]), "{key}");
            }
            for scope in [
                AssignmentScope::Exam { exam_id: SLOT },
                AssignmentScope::ExamSession {
                    exam_id: EXAM,
                    session_slot_id: ROOM,
                },
                AssignmentScope::ExamRoom {
                    exam_id: EXAM,
                    room_id: SLOT,
                },
            ] {
                assert_eq!(assigned(scope).verdict(), denied(&[]), "{key}");
            }
        }
    }

    #[test]
    fn abac_05_tidak_membatasi_operator_impersonasi_dan_laporan_pembuat_ujian() {
        for def in ActionGroup::ProctoringActions.members() {
            let mut operator = Case::new(def.key, grants(&[def.key], true), proctored(def));
            operator.permissions.grants[0].via_admin_branch = true;
            assert_eq!(assigned_only(operator), allowed(&["BASE"]), "{}", def.key);
        }
        let mut support = Case::new(
            "exams:monitor",
            grants(&["exams:monitor"], false),
            on(Target::Exam(exam(OTHER))),
        );
        support.who.impersonating = true;
        assert_eq!(assigned_only(support), allowed(&["BASE"]));

        let of = |key, curriculum, owner| {
            assigned_only(Case::new(
                key,
                grants(&[key], curriculum),
                on(Target::Exam(exam(owner))),
            ))
        };
        assert_eq!(of("violations:view", true, OTHER), allowed(&["BASE"]));
        assert_eq!(of("violations:view", false, ME), allowed(&["BASE"]));
        assert_eq!(of("violations:view", false, OTHER), denied(&["ABAC-05"]));
        // Hanya laporannya: membuat ujian bukan berarti boleh mengawasinya.
        assert_eq!(of("exams:monitor", false, ME), denied(&["ABAC-05"]));
        assert_eq!(of("exams:monitor", true, OTHER), denied(&["ABAC-05"]));
        // Aksi di luar pengawasan tidak tersentuh.
        assert_eq!(of("exams:view", false, OTHER), allowed(&["BASE"]));
    }

    /// Ujian dengan sesi [`SLOT`] yang mulai dan selesai sekian menit dari jam keputusan.
    fn window(slot: Uuid, starts_in: i64, ends_in: i64) -> SessionWindow {
        let now = env("active").now;
        SessionWindow {
            session_slot_id: slot,
            starts_at: now + Duration::minutes(starts_in),
            ends_at: now + Duration::minutes(ends_in),
        }
    }

    /// Hasil bila ABAC-06 ditegakkan; mode bawaannya `shadow`.
    fn in_window(mut case: Case<'_>, window: SessionWindow) -> Verdict {
        case.proctored = Some(ProctoredExam {
            windows: vec![window],
            package_owner: None,
        });
        let evaluation = case.evaluation();
        assert_eq!(evaluation.enforce, allowed(&["BASE"]), "{}", case.action);
        evaluation.shadow.unwrap()
    }

    #[test]
    fn abac_06_penugasan_hanya_berlaku_di_sekitar_jendela() {
        let soon = window(SLOT, 30, 120);
        let too_early = window(SLOT, 31, 120);
        let just_ended = window(SLOT, -120, -59);
        let over = window(SLOT, -120, -60);
        for def in ActionGroup::ProctoringActions.members() {
            let key = def.key;
            let in_exam = AssignmentScope::Exam { exam_id: EXAM };
            let assigned = || Case::new(key, scoped(key, in_exam), proctored(def));
            assert_eq!(in_window(assigned(), soon), allowed(&["BASE"]), "{key}");
            assert_eq!(
                in_window(assigned(), just_ended),
                allowed(&["BASE"]),
                "{key}"
            );
            let denied = denied(&["ABAC-06"]);
            assert_eq!(in_window(assigned(), too_early), denied, "{key}");
            let record = key == "violations:view" || key.starts_with("administration:");
            let expected = if record {
                allowed(&["BASE"])
            } else {
                denied.clone()
            };
            assert_eq!(in_window(assigned(), over), expected, "{key}");

            // Penugasan sekolah tidak dibatasi waktu, kecuali saat `assigned_only`: ia tidak
            // memperpanjang penugasan ujian yang sudah berakhir.
            let both = || {
                let mut case = assigned();
                case.permissions.grants.extend(grants(&[key], false).grants);
                case
            };
            assert_eq!(in_window(both(), too_early), allowed(&["BASE"]), "{key}");
            let mut assigned_only = both();
            assigned_only.proctor_scope = "assigned_only";
            assert_eq!(in_window(assigned_only, too_early), denied, "{key}");

            let mut operator = assigned();
            operator.permissions.grants[0].via_admin_branch = true;
            assert_eq!(in_window(operator, too_early), allowed(&["BASE"]), "{key}");
        }
    }

    #[test]
    fn abac_06_tanpa_penugasan_urusan_abac_05_dan_laporan_pembuat_tetap_terbuka() {
        let too_early = window(SLOT, 31, 120);
        let mut unassigned = Case::new(
            "exams:monitor",
            grants(&["exams:monitor"], false),
            on(Target::Exam(exam(OTHER))),
        );
        unassigned.proctor_scope = "assigned_only";
        assert_eq!(in_window(unassigned, too_early), denied(&["ABAC-05"]));

        let of = |key, curriculum, owner| {
            let mut permissions = scoped(key, AssignmentScope::Exam { exam_id: EXAM });
            permissions.grants[0].via_curriculum_branch = curriculum;
            let case = Case::new(key, permissions, on(Target::Exam(exam(owner))));
            in_window(case, too_early)
        };
        assert_eq!(of("violations:view", true, OTHER), allowed(&["BASE"]));
        assert_eq!(of("violations:view", false, ME), allowed(&["BASE"]));
        assert_eq!(of("exams:monitor", true, ME), denied(&["ABAC-06"]));
    }

    #[test]
    fn abac_06_memakai_sesi_siswa_lalu_sesi_penugasan() {
        let environment = Environment {
            proctored: Some(ProctoredExam {
                windows: vec![window(SLOT, -120, -61), window(ROOM, 0, 90)],
                package_owner: None,
            }),
            ..env("active")
        };
        let key = "participants:extend_time";
        let ok = |scope, resource: &Resource| {
            let permissions = scoped(key, scope);
            let grants: Vec<&Grant> = permissions.grants.iter().collect();
            environment.assignment_window_ok(&grants, action(key), resource)
        };
        let in_exam = AssignmentScope::Exam { exam_id: EXAM };
        let in_slot = |session_slot_id| AssignmentScope::ExamSession {
            exam_id: EXAM,
            session_slot_id,
        };
        // Sesi siswa sudah lewat walau ujiannya masih berjalan.
        let student = proctored(action("participants:warn"));
        assert!(!ok(in_exam, &student));
        let whole = on(Target::Exam(exam(OTHER)));
        assert!(ok(in_exam, &whole));
        assert!(!ok(in_slot(SLOT), &whole));
        assert!(ok(in_slot(ROOM), &whole));
    }

    #[test]
    fn abac_07_bawaan_mati_lalu_melarang_pemilik_paket() {
        let verdict = |mut case: Case<'_>, owner| {
            case.proctored = Some(ProctoredExam {
                windows: vec![window(SLOT, 0, 90)],
                package_owner: Some(owner),
            });
            let bawaan = case.evaluation();
            assert_eq!(bawaan.enforce, allowed(&["BASE"]), "{}", case.action);
            assert_eq!(bawaan.divergence(), None, "{}", case.action);
            case.modes = HashMap::from([("ABAC-07".to_owned(), PolicyMode::Enforce)]);
            case.verdict()
        };
        for def in ActionGroup::ProctoringActions.members() {
            let key = def.key;
            for scope in [
                AssignmentScope::Tenant,
                AssignmentScope::Exam { exam_id: EXAM },
            ] {
                let case = || Case::new(key, scoped(key, scope), proctored(def));
                assert_eq!(verdict(case(), ME), denied(&["ABAC-07"]), "{key}");
                assert_eq!(verdict(case(), OTHER), allowed(&["BASE"]), "{key}");
                let mut operator = case();
                operator.permissions.grants[0].via_admin_branch = true;
                assert_eq!(verdict(operator, ME), allowed(&["BASE"]), "{key}");
            }
        }
        let of = |key, curriculum, owner| {
            let resource = on(Target::Exam(exam(owner)));
            verdict(Case::new(key, grants(&[key], curriculum), resource), ME)
        };
        assert_eq!(of("violations:view", true, OTHER), allowed(&["BASE"]));
        assert_eq!(of("violations:view", false, ME), allowed(&["BASE"]));
        assert_eq!(of("exams:monitor", true, ME), denied(&["ABAC-07"]));
    }

    /// Cakupan `exams:monitor` di [`EXAM`]; kebijakan `enforced` ditegakkan, yang lain bawaan.
    fn covered(
        scopes: &[AssignmentScope],
        enforced: &[&str],
        proctor_scope: &str,
        windows: &[SessionWindow],
    ) -> Covered {
        let key = "exams:monitor";
        let mut permissions = grants(&[], false);
        for scope in scopes {
            permissions.grants.extend(scoped(key, *scope).grants);
        }
        let modes = enforced
            .iter()
            .map(|id| ((*id).to_owned(), PolicyMode::Enforce))
            .collect();
        let environment = Environment {
            proctor_scope: proctor_scope.to_owned(),
            proctored: Some(ProctoredExam {
                windows: windows.to_vec(),
                package_owner: None,
            }),
            ..env("active")
        };
        cover(
            &Authorizer::new(),
            &library().compose(&modes).unwrap(),
            &principal(false),
            &permissions,
            action(key),
            &exam(OTHER),
            &environment,
        )
    }

    fn parts(session_slots: &[Uuid], rooms: &[Uuid]) -> Option<ExamCoverage> {
        Some(ExamCoverage::Parts {
            session_slots: session_slots.iter().copied().collect(),
            rooms: rooms.iter().copied().collect(),
        })
    }

    const IN_SLOT: AssignmentScope = AssignmentScope::ExamSession {
        exam_id: EXAM,
        session_slot_id: SLOT,
    };
    const IN_ROOM: AssignmentScope = AssignmentScope::ExamRoom {
        exam_id: EXAM,
        room_id: ROOM,
    };

    #[test]
    fn cakupan_ujian_mengikuti_penugasan() {
        let now = [window(SLOT, 0, 90)];
        let elsewhere = AssignmentScope::ExamRoom {
            exam_id: Uuid::from_u128(0x99),
            room_id: Uuid::from_u128(0x73),
        };
        let found = covered(&[IN_SLOT, IN_ROOM, elsewhere], &[], "all_exams", &now);
        assert_eq!(found.coverage, parts(&[SLOT], &[ROOM]));
        let none = covered(&[elsewhere], &[], "all_exams", &now);
        assert_eq!(none.coverage, None);
        assert!(none.evaluation.enforce.policy_ids.is_empty());

        // Penugasan sekolah mencakup semuanya sampai ABAC-05 ditegakkan.
        let both = [AssignmentScope::Tenant, IN_ROOM];
        let whole = covered(&both, &[], "assigned_only", &now);
        assert_eq!(whole.coverage, Some(ExamCoverage::Whole));
        assert_eq!(whole.evaluation.divergence(), Some(&denied(&["ABAC-05"])));
        let only = covered(&both, &["ABAC-05"], "assigned_only", &now);
        assert_eq!(only.coverage, parts(&[], &[ROOM]));
        assert!(only.evaluation.enforce.allowed, "dicatat sebagai diizinkan");
        let refused = covered(&both[..1], &["ABAC-05"], "assigned_only", &now);
        assert_eq!(refused.coverage, None);
        assert_eq!(refused.evaluation.enforce, denied(&["ABAC-05"]));

        let in_exam = AssignmentScope::Exam { exam_id: EXAM };
        let full = covered(&[in_exam, IN_ROOM], &["ABAC-05"], "assigned_only", &now);
        assert_eq!(full.coverage, Some(ExamCoverage::Whole));
    }

    #[test]
    fn cakupan_ujian_melepas_penugasan_yang_berakhir() {
        let later = Uuid::from_u128(0x74);
        let in_later = AssignmentScope::ExamSession {
            exam_id: EXAM,
            session_slot_id: later,
        };
        let windows = [window(SLOT, -180, -61), window(later, 0, 90)];
        let scopes = [IN_SLOT, in_later];
        let shadow = covered(&scopes, &[], "all_exams", &windows);
        assert_eq!(shadow.coverage, parts(&[SLOT, later], &[]));
        assert_eq!(
            shadow.evaluation.divergence(),
            Some(&denied(&["ABAC-06"])),
            "yang divergen dicatat"
        );
        let enforced = covered(&scopes, &["ABAC-06"], "all_exams", &windows);
        assert_eq!(enforced.coverage, parts(&[later], &[]));
        assert!(enforced.evaluation.enforce.allowed);
        let ended = covered(&[IN_SLOT], &["ABAC-06"], "all_exams", &windows);
        assert_eq!(ended.coverage, None);
        assert_eq!(ended.evaluation.enforce, denied(&["ABAC-06"]));
    }

    #[test]
    fn sumber_daya_principal_sendiri_tidak_digandakan() {
        let own = on(Target::User(UserRef {
            id: ME,
            class_id: None,
            exam: None,
        }));
        assert_eq!(
            Case::new("accounts:unlock", grants(&["accounts:unlock"], false), own).verdict(),
            allowed(&["BASE"])
        );
    }

    #[test]
    fn jenis_sumber_daya_tidak_sesuai_ditolak() {
        // exams:update bersumber daya Exam, bukan Tenant.
        assert_eq!(
            Case::new(
                "exams:update",
                grants(&["exams:update"], true),
                on(Target::Tenant)
            )
            .verdict(),
            denied(&[])
        );
    }

    #[test]
    fn cakupan_grant_dipakai_untuk_rbac_granted() {
        let mut permissions = grants(&["exams:monitor"], false);
        permissions.grants[0].scope = AssignmentScope::Exam {
            exam_id: Uuid::from_u128(0x99),
        };
        let resource = || on(Target::Exam(exam(OTHER)));
        assert_eq!(
            Case::new("exams:monitor", permissions.clone(), resource()).verdict(),
            denied(&[])
        );
        permissions.grants[0].scope = AssignmentScope::Exam { exam_id: EXAM };
        assert_eq!(
            Case::new("exams:monitor", permissions, resource()).verdict(),
            allowed(&["BASE"])
        );
    }

    #[test]
    fn shadow_menghasilkan_divergensi_dan_galat_evaluasi_menolak() {
        let texts: Vec<&str> = POLICY_FILES
            .iter()
            .map(|(_, text)| *text)
            .chain(["@id(\"TEST-SHADOW\") forbid (principal, action, resource) when { context.rbac_granted };"])
            .collect();
        let defaults = format!("{DEFAULTS_FILE}\"TEST-SHADOW\" = \"shadow\"\n");
        let library = PolicyLibrary::from_sources(SCHEMA_FILE, &texts, &defaults).unwrap();
        let policies = library.compose(&HashMap::new()).unwrap();
        let who = principal(false);
        let permissions = grants(&["users:view"], false);
        let resource = on(Target::Tenant);
        let environment = env("active");
        let input = DecisionInput {
            principal: &who,
            permissions: &permissions,
            action: action("users:view"),
            resource: &resource,
            environment: &environment,
        };
        let evaluation = evaluate(&Authorizer::new(), &policies, &input);
        assert_eq!(evaluation.enforce, allowed(&["BASE"]));
        assert_eq!(evaluation.divergence(), Some(&denied(&["TEST-SHADOW"])));

        // Galat evaluasi (atribut tidak ada) = tolak, dengan kebijakan yang galat sebagai penentu.
        let mut broken = policies.enforce.clone();
        broken
            .add(
                cedar_policy::Policy::parse(
                    Some(cedar_policy::PolicyId::new("TEST-ERROR")),
                    "permit (principal, action, resource) when { principal.missing };",
                )
                .unwrap(),
            )
            .unwrap();
        let (request, entities, _) = build(&input, None).unwrap();
        assert_eq!(
            decide(&Authorizer::new(), &request, &broken, &entities),
            denied(&["TEST-ERROR"])
        );
    }
}
