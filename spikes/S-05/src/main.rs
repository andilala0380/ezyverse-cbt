//! S-05: skema dan kebijakan Cedar (BE §9.6), validasi, kebenaran, dan latensi (V-06).
//!
//! `s05probe validate` · `s05probe correctness` · `s05probe bench <actions> <roles> <threads> <iters>`
//! · `s05probe build <actions> <iters>`. Semua data sintetis.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;

use cedar_policy::{
    Authorizer, Context, Decision, Entities, Entity, EntityId, EntityTypeName, EntityUid, PolicyId,
    PolicySet, Request, RestrictedExpression, Schema, ValidationMode, Validator,
};
use hdrhistogram::Histogram;

type Res<T> = Result<T, Box<dyn Error + Send + Sync>>;

const SCHEMA: &str = include_str!("../policies/schema.cedarschema");
const ENFORCE: &[&str] = &[
    include_str!("../policies/base.cedar"),
    include_str!("../policies/abac/02-ownership.cedar"),
    include_str!("../policies/abac/03-suspended.cedar"),
    include_str!("../policies/abac/04-impersonation.cedar"),
    include_str!("../policies/abac/05-proctor-scope.cedar"),
];
/// Kebijakan yang (dalam skenario ini) berstatus `shadow` untuk tenant (BE §9.7).
const SHADOW: &[&str] = &[
    include_str!("../policies/abac/06-assignment-window.cedar"),
    include_str!("../policies/abac/07-conflict.cedar"),
];
/// Action izin bernama di skema (tanpa 3 grup); sisanya action sintetis.
const NAMED_ACTIONS: usize = 13;
/// 7 peran sistem BE §9.2 + 3 peran kustom sintetis = 10.
const ROLES: [&str; 10] = [
    "admin_sekolah",
    "operator",
    "proktor",
    "pengawas",
    "koordinator_kurikulum",
    "guru",
    "siswa",
    "kustom_1",
    "kustom_2",
    "kustom_3",
];

fn schema_text(actions: usize) -> String {
    let mut text = SCHEMA.to_owned();
    let synthetic = actions.saturating_sub(NAMED_ACTIONS);
    if synthetic > 0 {
        let names: Vec<String> = (0..synthetic).map(|i| format!("\"synth:a{i}\"")).collect();
        text.push_str(&format!(
            "\naction {}\n  appliesTo {{ principal: [User], resource: [Exam, Participant, QuestionPackage], context: Ctx }};\n",
            names.join(", ")
        ));
    }
    text
}

fn load_schema(actions: usize) -> Res<(Schema, usize)> {
    let (schema, warnings) = Schema::from_cedarschema_str(&schema_text(actions))?;
    Ok((schema, warnings.count()))
}

/// Kebijakan diberi ID dari anotasi `@id`, agar `diagnostics().reason()` menyebut ID PRD.
fn policy_set(texts: &[&str]) -> Res<PolicySet> {
    let mut set = PolicySet::new();
    for text in texts {
        for policy in PolicySet::from_str(text)?.policies() {
            let id = policy.annotation("id").ok_or("kebijakan tanpa @id")?;
            set.add(policy.new_id(PolicyId::new(id)))?;
        }
    }
    Ok(set)
}

fn uid(ty: &str, id: &str) -> EntityUid {
    EntityUid::from_type_name_and_id(
        EntityTypeName::from_str(ty).expect("nama tipe"),
        EntityId::new(id),
    )
}

fn action(name: &str) -> EntityUid {
    uid("Action", name)
}

/// Grup action untuk opsi B (tanpa skema per request): entitas action yang diminta beserta
/// induknya, dihitung sekali.
fn action_parents(name: &str) -> HashSet<EntityUid> {
    let group = match name {
        "answers:save" | "exams:submit" => Some("exam_runtime_writes"),
        "participants:warn" | "participants:extend_time" | "participants:force_submit"
        | "devices:decide" => Some("proctoring_actions"),
        "exams:update" | "questions:update" => Some("owned_content_writes"),
        _ => None,
    };
    group.map(action).into_iter().collect()
}

#[derive(Clone, Copy)]
enum Target {
    /// Ujian milik `owner`.
    Exam { owner: &'static str },
    Participant,
    Package {
        owner: &'static str,
        shared: &'static [&'static str],
    },
    User,
}

#[derive(Clone, Copy)]
struct Ctx {
    rbac: bool,
    scopes: &'static [&'static str],
    admin_branch: bool,
    curriculum_branch: bool,
    suspended: bool,
    assigned_only: bool,
    window_ok: bool,
    conflict: bool,
}

const CTX: Ctx = Ctx {
    rbac: true,
    scopes: &["tenant"],
    admin_branch: false,
    curriculum_branch: false,
    suspended: false,
    assigned_only: false,
    window_ok: true,
    conflict: false,
};

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    /// Tenant principal dan sumber daya (ABAC-01, di Rust).
    same_tenant: bool,
    impersonating: bool,
    action: &'static str,
    target: Target,
    ctx: Ctx,
    expect: Decision,
    /// ID kebijakan penentu yang diharapkan (enforce).
    reasons: &'static [&'static str],
    /// Keputusan bila kebijakan shadow ikut dievaluasi.
    expect_shadow: Decision,
}

const ME: &str = "u-actor";

fn cases() -> Vec<Case> {
    use Decision::{Allow, Deny};
    let base = Case {
        name: "",
        same_tenant: true,
        impersonating: false,
        action: "exams:view",
        target: Target::Exam { owner: "u-other" },
        ctx: CTX,
        expect: Allow,
        reasons: &["BASE"],
        expect_shadow: Allow,
    };
    vec![
        Case { name: "BASE allow: rbac_granted", ..base },
        Case {
            name: "BASE deny: rbac tidak granted",
            ctx: Ctx { rbac: false, ..CTX },
            expect: Deny,
            reasons: &[],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-01 deny: tenant berbeda (Rust, tanpa Cedar)",
            same_tenant: false,
            expect: Deny,
            reasons: &["ABAC-01"],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-02 allow: ujian milik sendiri",
            action: "exams:update",
            target: Target::Exam { owner: ME },
            ..base
        },
        Case {
            name: "ABAC-02 deny: ujian milik orang lain",
            action: "exams:update",
            target: Target::Exam { owner: "u-other" },
            expect: Deny,
            reasons: &["ABAC-02"],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-02 allow: paket dibagikan kepadanya",
            action: "questions:update",
            target: Target::Package { owner: "u-other", shared: &["u-x", ME] },
            ..base
        },
        Case {
            name: "ABAC-02 deny: paket tidak dibagikan",
            action: "questions:update",
            target: Target::Package { owner: "u-other", shared: &["u-x"] },
            expect: Deny,
            reasons: &["ABAC-02"],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-02 allow: cabang kurikulum",
            action: "exams:update",
            target: Target::Exam { owner: "u-other" },
            ctx: Ctx { curriculum_branch: true, ..CTX },
            ..base
        },
        Case {
            name: "ABAC-03 allow: ditangguhkan, simpan jawaban",
            action: "answers:save",
            target: Target::Participant,
            ctx: Ctx { suspended: true, ..CTX },
            ..base
        },
        Case {
            name: "ABAC-03 allow: ditangguhkan, submit ujian",
            action: "exams:submit",
            target: Target::Participant,
            ctx: Ctx { suspended: true, ..CTX },
            ..base
        },
        Case {
            name: "ABAC-03 deny: ditangguhkan, ubah ujian",
            action: "exams:update",
            target: Target::Exam { owner: ME },
            ctx: Ctx { suspended: true, ..CTX },
            expect: Deny,
            reasons: &["ABAC-03"],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-04 deny: impersonasi, buka password Kartu Login",
            impersonating: true,
            action: "credentials:decrypt",
            target: Target::Participant,
            expect: Deny,
            reasons: &["ABAC-04"],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-04 deny: impersonasi, ubah kontrol akses",
            impersonating: true,
            action: "access:manage",
            target: Target::User,
            expect: Deny,
            reasons: &["ABAC-04"],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-04 allow: impersonasi, lihat ujian",
            impersonating: true,
            ..base
        },
        Case {
            name: "ABAC-04 allow: tanpa impersonasi, buka password",
            action: "credentials:decrypt",
            target: Target::Participant,
            ..base
        },
        Case {
            name: "ABAC-05 deny: assigned_only tanpa cakupan ujian",
            action: "participants:force_submit",
            target: Target::Participant,
            ctx: Ctx { assigned_only: true, ..CTX },
            expect: Deny,
            reasons: &["ABAC-05"],
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "ABAC-05 allow: assigned_only dengan cakupan ruang",
            action: "participants:force_submit",
            target: Target::Participant,
            ctx: Ctx { assigned_only: true, scopes: &["exam_room"], ..CTX },
            ..base
        },
        Case {
            name: "ABAC-05 allow: assigned_only lewat cabang admin",
            action: "participants:force_submit",
            target: Target::Participant,
            ctx: Ctx { assigned_only: true, admin_branch: true, ..CTX },
            ..base
        },
        Case {
            name: "ABAC-05 allow: all_exams",
            action: "participants:warn",
            target: Target::Participant,
            ..base
        },
        Case {
            name: "shadow ABAC-06: di luar jendela tugas (enforce allow, shadow deny)",
            action: "participants:warn",
            target: Target::Participant,
            ctx: Ctx { scopes: &["exam_room"], window_ok: false, ..CTX },
            expect_shadow: Deny,
            ..base
        },
        Case {
            name: "shadow ABAC-07: konflik kepentingan (enforce allow, shadow deny)",
            action: "participants:extend_time",
            target: Target::Participant,
            ctx: Ctx { conflict: true, ..CTX },
            expect_shadow: Deny,
            ..base
        },
    ]
}

/// Bahan satu request, dibangun ulang setiap kali seperti di `CedarAuthorizer` (BE §9.6 langkah 3).
struct Built {
    request: Request,
    entities: Entities,
}

fn context(ctx: &Ctx) -> Res<Context> {
    let scopes = ctx
        .scopes
        .iter()
        .map(|s| RestrictedExpression::new_string((*s).to_owned()));
    Ok(Context::from_pairs([
        ("rbac_granted".to_owned(), RestrictedExpression::new_bool(ctx.rbac)),
        ("grant_scope_kinds".to_owned(), RestrictedExpression::new_set(scopes)),
        (
            "granted_via_admin_branch".to_owned(),
            RestrictedExpression::new_bool(ctx.admin_branch),
        ),
        (
            "granted_via_curriculum_branch".to_owned(),
            RestrictedExpression::new_bool(ctx.curriculum_branch),
        ),
        (
            "tenant_status".to_owned(),
            RestrictedExpression::new_string(if ctx.suspended { "suspended" } else { "active" }.to_owned()),
        ),
        (
            "proctor_scope".to_owned(),
            RestrictedExpression::new_string(
                if ctx.assigned_only { "assigned_only" } else { "all_exams" }.to_owned(),
            ),
        ),
        (
            "assignment_window_ok".to_owned(),
            RestrictedExpression::new_bool(ctx.window_ok),
        ),
        ("mfa_age_secs".to_owned(), RestrictedExpression::new_long(120)),
        ("client_ip".to_owned(), RestrictedExpression::new_ip("10.20.30.40")),
        (
            "conflict_of_interest".to_owned(),
            RestrictedExpression::new_bool(ctx.conflict),
        ),
    ])?)
}

fn user(id: &str, impersonating: bool, parents: HashSet<EntityUid>) -> Res<Entity> {
    let attrs = HashMap::from([(
        "impersonating".to_owned(),
        RestrictedExpression::new_bool(impersonating),
    )]);
    Ok(Entity::new(uid("User", id), attrs, parents)?)
}

/// `schema = Some` → opsi A (entitas, action, dan context divalidasi skema setiap request);
/// `None` → opsi B (hanya entitas action yang diminta ditambahkan, tanpa validasi skema).
fn build(case: &Case, roles: usize, schema: Option<&Schema>) -> Res<Built> {
    let role_uids: Vec<EntityUid> = ROLES[..roles].iter().map(|r| uid("Role", r)).collect();
    let mut entities: Vec<Entity> = role_uids
        .iter()
        .map(|r| Entity::new_no_attrs(r.clone(), HashSet::new()))
        .collect();
    entities.push(user(
        ME,
        case.impersonating,
        role_uids.iter().cloned().collect(),
    )?);

    let resource = match case.target {
        Target::Exam { owner } => {
            let exam = uid("Exam", "e-1");
            let attrs = HashMap::from([
                ("owner".to_owned(), RestrictedExpression::new_entity_uid(uid("User", owner))),
                ("status".to_owned(), RestrictedExpression::new_string("active".to_owned())),
            ]);
            entities.push(Entity::new(exam.clone(), attrs, HashSet::new())?);
            exam
        }
        Target::Participant => {
            let exam = uid("Exam", "e-1");
            let exam_attrs = HashMap::from([
                ("owner".to_owned(), RestrictedExpression::new_entity_uid(uid("User", "u-other"))),
                ("status".to_owned(), RestrictedExpression::new_string("active".to_owned())),
            ]);
            entities.push(Entity::new(exam.clone(), exam_attrs, HashSet::new())?);
            let participant = uid("Participant", "p-1");
            let attrs = HashMap::from([(
                "exam".to_owned(),
                RestrictedExpression::new_entity_uid(exam),
            )]);
            entities.push(Entity::new(participant.clone(), attrs, HashSet::new())?);
            participant
        }
        Target::Package { owner, shared } => {
            let package = uid("QuestionPackage", "q-1");
            let shared = shared
                .iter()
                .map(|u| RestrictedExpression::new_entity_uid(uid("User", u)));
            let attrs = HashMap::from([
                ("owner".to_owned(), RestrictedExpression::new_entity_uid(uid("User", owner))),
                ("shared_with".to_owned(), RestrictedExpression::new_set(shared)),
            ]);
            entities.push(Entity::new(package.clone(), attrs, HashSet::new())?);
            package
        }
        Target::User => {
            entities.push(user("u-target", false, HashSet::new())?);
            uid("User", "u-target")
        }
    };

    let act = action(case.action);
    if schema.is_none() {
        entities.push(Entity::new_no_attrs(act.clone(), action_parents(case.action)));
    }
    let entities = Entities::from_entities(entities, schema)?;
    let request = Request::new(uid("User", ME), act, resource, context(&case.ctx)?, schema)?;
    Ok(Built { request, entities })
}

/// ABAC-01 di Rust sebelum Cedar (BE §9.6), lalu Cedar. Mengembalikan keputusan dan ID penentu.
fn decide(
    authorizer: &Authorizer,
    case: &Case,
    built: &Built,
    policies: &PolicySet,
) -> (Decision, Vec<String>) {
    if !case.same_tenant {
        return (Decision::Deny, vec!["ABAC-01".to_owned()]);
    }
    let response = authorizer.is_authorized(&built.request, policies, &built.entities);
    let errors: Vec<String> = response.diagnostics().errors().map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "galat evaluasi: {errors:?}");
    let mut reasons: Vec<String> = response.diagnostics().reason().map(|id| id.to_string()).collect();
    reasons.sort();
    (response.decision(), reasons)
}

fn validate() -> Res<bool> {
    let mut ok = true;
    for actions in [100, 300] {
        let (schema, warnings) = load_schema(actions)?;
        let validator = Validator::new(schema);
        let all: Vec<&str> = ENFORCE.iter().chain(SHADOW).copied().collect();
        let set = policy_set(&all)?;
        let result = validator.validate(&set, ValidationMode::Strict);
        let errors: Vec<String> = result.validation_errors().map(|e| e.to_string()).collect();
        let policy_warnings: Vec<String> =
            result.validation_warnings().map(|e| e.to_string()).collect();
        println!(
            "validate actions={actions} policies={} schema_warnings={warnings} errors={} warnings={}",
            set.policies().count(),
            errors.len(),
            policy_warnings.len()
        );
        for e in errors.iter().chain(&policy_warnings) {
            println!("  {e}");
        }
        ok &= result.validation_passed() && errors.is_empty() && policy_warnings.is_empty();

        // Kontrol negatif: atribut yang tidak ada harus ditolak validator.
        let negative = policy_set(&[
            "@id(\"NEG\") permit (principal, action, resource) when { context.no_such_attr };",
        ])?;
        let rejected = !validator.validate(&negative, ValidationMode::Strict).validation_passed();
        println!("validate negative_control_rejected={rejected}");
        ok &= rejected;
    }
    Ok(ok)
}

fn correctness() -> Res<bool> {
    let (schema, _) = load_schema(100)?;
    let enforce = policy_set(ENFORCE)?;
    let all: Vec<&str> = ENFORCE.iter().chain(SHADOW).copied().collect();
    let shadow = policy_set(&all)?;
    let authorizer = Authorizer::new();
    let mut ok = true;
    for case in cases() {
        for roles in [1, 10] {
            for (option, schema) in [("A", Some(&schema)), ("B", None)] {
                let built = build(&case, roles, schema)?;
                let (decision, reasons) = decide(&authorizer, &case, &built, &enforce);
                let (shadow_decision, _) = decide(&authorizer, &case, &built, &shadow);
                let pass = decision == case.expect
                    && reasons == case.reasons
                    && shadow_decision == case.expect_shadow;
                ok &= pass;
                if !pass || roles == 10 && option == "B" {
                    println!(
                        "{} | {} | roles={roles} opsi={option} | {decision:?} {reasons:?} shadow={shadow_decision:?}",
                        if pass { "PASS" } else { "FAIL" },
                        case.name,
                    );
                }
            }
        }
    }

    // Kontrol: tipe resource yang salah untuk action (exams:update atas Participant) ditolak
    // opsi A saat membangun request; opsi B tidak memeriksanya.
    let wrong = Case {
        action: "exams:update",
        target: Target::Participant,
        ..cases()[0]
    };
    let a_rejects = build(&wrong, 1, Some(&schema)).is_err();
    let b_accepts = build(&wrong, 1, None).is_ok();
    println!("control wrong_resource_type: opsi_A_menolak={a_rejects} opsi_B_menerima={b_accepts}");
    ok &= a_rejects && b_accepts;
    Ok(ok)
}

#[derive(Clone, Copy, PartialEq)]
enum Variant {
    /// Hanya `is_authorized`, request dan entitas sudah dibangun.
    Eval,
    /// Bangun entitas + context + request tanpa skema (opsi B), lalu evaluasi.
    E2eB,
    /// Sama, dengan validasi skema per request (opsi A).
    E2eA,
    /// Opsi B + evaluasi enforce dan enforce+shadow, lalu bandingkan (BE §9.6 langkah 5).
    ShadowB,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Variant::Eval => "eval",
            Variant::E2eB => "e2e_b",
            Variant::E2eA => "e2e_a",
            Variant::ShadowB => "shadow_b",
        }
    }
}

fn histogram() -> Histogram<u64> {
    Histogram::new_with_bounds(1, 60_000_000_000, 3).expect("histogram")
}

struct Shared {
    schema: Schema,
    enforce: PolicySet,
    shadow: PolicySet,
    cases: Vec<Case>,
    prebuilt: Vec<Built>,
}

fn run_one(shared: &Shared, variant: Variant, roles: usize, i: usize, auth: &Authorizer) -> Decision {
    let k = i % shared.cases.len();
    let case = &shared.cases[k];
    match variant {
        Variant::Eval => decide(auth, case, &shared.prebuilt[k], &shared.enforce).0,
        Variant::E2eB => {
            let built = build(case, roles, None).expect("build");
            decide(auth, case, &built, &shared.enforce).0
        }
        Variant::E2eA => {
            let built = build(case, roles, Some(&shared.schema)).expect("build");
            decide(auth, case, &built, &shared.enforce).0
        }
        Variant::ShadowB => {
            let built = build(case, roles, None).expect("build");
            let enforce = decide(auth, case, &built, &shared.enforce).0;
            let shadow = decide(auth, case, &built, &shared.shadow).0;
            std::hint::black_box(enforce != shadow);
            enforce
        }
    }
}

fn bench(actions: usize, roles: usize, threads: usize, iters: usize) -> Res<()> {
    let (schema, _) = load_schema(actions)?;
    let all: Vec<&str> = ENFORCE.iter().chain(SHADOW).copied().collect();
    // ABAC-01 tidak sampai ke Cedar; kasus itu dikeluarkan dari pengukuran.
    let cases: Vec<Case> = cases().into_iter().filter(|c| c.same_tenant).collect();
    let prebuilt = cases
        .iter()
        .map(|c| build(c, roles, None))
        .collect::<Res<Vec<_>>>()?;
    let shared = Arc::new(Shared {
        schema,
        enforce: policy_set(ENFORCE)?,
        shadow: policy_set(&all)?,
        cases,
        prebuilt,
    });
    for variant in [Variant::Eval, Variant::E2eB, Variant::E2eA, Variant::ShadowB] {
        let per_thread = iters / threads;
        let results: Vec<(Histogram<u64>, Histogram<u64>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads)
                .map(|t| {
                    let shared = Arc::clone(&shared);
                    scope.spawn(move || {
                        let auth = Authorizer::new();
                        for i in 0..10_000 {
                            std::hint::black_box(run_one(&shared, variant, roles, i + t, &auth));
                        }
                        let (mut allow, mut deny) = (histogram(), histogram());
                        for i in 0..per_thread {
                            let start = Instant::now();
                            let decision = run_one(&shared, variant, roles, i + t, &auth);
                            let ns = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
                            match decision {
                                Decision::Allow => allow.record(ns.max(1)).expect("record"),
                                Decision::Deny => deny.record(ns.max(1)).expect("record"),
                            }
                        }
                        (allow, deny)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().expect("thread")).collect()
        });
        let (mut allow, mut deny, mut all) = (histogram(), histogram(), histogram());
        for (a, d) in &results {
            allow.add(a)?;
            deny.add(d)?;
            all.add(a)?;
            all.add(d)?;
        }
        for (label, h) in [("all", &all), ("allow", &allow), ("deny", &deny)] {
            println!(
                "bench variant={} actions={actions} roles={roles} threads={threads} decision={label} n={} p50_us={:.2} p95_us={:.2} p99_us={:.2} p999_us={:.2} max_us={:.2}",
                variant.name(),
                h.len(),
                us(h.value_at_quantile(0.50)),
                us(h.value_at_quantile(0.95)),
                us(h.value_at_quantile(0.99)),
                us(h.value_at_quantile(0.999)),
                us(h.max()),
            );
        }
    }
    Ok(())
}

fn us(ns: u64) -> f64 {
    ns as f64 / 1000.0
}

/// Membangun ulang PolicySet tenant (parse + validasi ketat), seperti saat `version` berubah (§9.7).
fn build_cost(actions: usize, iters: usize) -> Res<()> {
    let (schema, _) = load_schema(actions)?;
    let validator = Validator::new(schema);
    let all: Vec<&str> = ENFORCE.iter().chain(SHADOW).copied().collect();
    let mut h = histogram();
    for _ in 0..iters {
        let start = Instant::now();
        let set = policy_set(&all)?;
        let passed = validator.validate(&set, ValidationMode::Strict).validation_passed();
        assert!(passed);
        h.record(u64::try_from(start.elapsed().as_nanos())?.max(1))?;
    }
    let mut schema_h = histogram();
    for _ in 0..iters.min(200) {
        let start = Instant::now();
        std::hint::black_box(load_schema(actions)?);
        schema_h.record(u64::try_from(start.elapsed().as_nanos())?.max(1))?;
    }
    for (label, h) in [("policyset_parse_validate", &h), ("schema_parse", &schema_h)] {
        println!(
            "build what={label} actions={actions} n={} p50_us={:.1} p99_us={:.1} max_us={:.1}",
            h.len(),
            us(h.value_at_quantile(0.50)),
            us(h.value_at_quantile(0.99)),
            us(h.max()),
        );
    }
    Ok(())
}

fn arg(args: &[String], i: usize) -> Res<usize> {
    Ok(args.get(i).ok_or("argumen kurang")?.parse()?)
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("validate") => {
            if !validate()? {
                return Err("validasi gagal".into());
            }
        }
        Some("correctness") => {
            if !correctness()? {
                return Err("ada kasus yang gagal".into());
            }
            println!("correctness: semua kasus lulus");
        }
        Some("bench") => bench(arg(&args, 2)?, arg(&args, 3)?, arg(&args, 4)?, arg(&args, 5)?)?,
        Some("build") => build_cost(arg(&args, 2)?, arg(&args, 3)?)?,
        _ => return Err("perintah: validate | correctness | bench A R T N | build A N".into()),
    }
    Ok(())
}
