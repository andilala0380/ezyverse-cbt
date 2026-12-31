//! Skema dan kebijakan Cedar yang ditanam di biner, di-parse dan divalidasi `Strict` sekali saat
//! proses start (BE §9.6, §9.7; ADR-0009), lalu disusun per tenant sesuai mode.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::str::FromStr;

use application::ports::access::PolicyState;
use application::ports::review::RestrictingPolicy;
use cedar_policy::{
    ActionConstraint, Effect, EntityUid, Policy, PolicyId, PolicySet, Schema, ValidationMode,
    Validator,
};
use domain::authz::catalog::PermissionDef;
use domain::authz::policy::{ActionGroup, BASE_POLICY, PolicyMode, is_locked};

use serde_json::{Map, Value};

use super::CedarError;

/// Berkas kebijakan di `policies/`, dengan jalur relatif untuk pesan galat.
pub const POLICY_FILES: &[(&str, &str)] = &[
    (
        "base.cedar",
        include_str!("../../../../policies/base.cedar"),
    ),
    (
        "abac/02-ownership.cedar",
        include_str!("../../../../policies/abac/02-ownership.cedar"),
    ),
    (
        "abac/03-suspended.cedar",
        include_str!("../../../../policies/abac/03-suspended.cedar"),
    ),
    (
        "abac/04-impersonation.cedar",
        include_str!("../../../../policies/abac/04-impersonation.cedar"),
    ),
    (
        "abac/05-proctor-scope.cedar",
        include_str!("../../../../policies/abac/05-proctor-scope.cedar"),
    ),
    (
        "abac/06-assignment-window.cedar",
        include_str!("../../../../policies/abac/06-assignment-window.cedar"),
    ),
    (
        "abac/07-conflict-of-interest.cedar",
        include_str!("../../../../policies/abac/07-conflict-of-interest.cedar"),
    ),
];

/// `policies/schema.cedarschema`.
pub const SCHEMA_FILE: &str = include_str!("../../../../policies/schema.cedarschema");

/// `policies/defaults.toml`.
pub const DEFAULTS_FILE: &str = include_str!("../../../../policies/defaults.toml");

/// Kebijakan yang modenya diatur per tenant.
#[derive(Debug, Clone)]
struct ManagedPolicy {
    id: String,
    policy: Policy,
    default: PolicyMode,
}

impl ManagedPolicy {
    /// Mode di tenant: kebijakan terkunci selalu `enforce`; tanpa baris `overrides` memakai mode
    /// bawaan.
    fn mode(&self, overrides: &HashMap<String, PolicyMode>) -> PolicyMode {
        if is_locked(&self.id) {
            PolicyMode::Enforce
        } else {
            overrides.get(&self.id).copied().unwrap_or(self.default)
        }
    }
}

/// PolicySet satu tenant pada satu `authz_epoch`.
#[derive(Debug, Clone)]
pub struct ComposedPolicies {
    /// BASE + kebijakan berstatus `enforce`.
    pub enforce: PolicySet,
    /// `enforce` + kebijakan berstatus `shadow`; `None` bila tidak ada yang `shadow`.
    pub shadow: Option<PolicySet>,
}

/// Skema dan semua kebijakan yang sudah di-parse dan divalidasi.
#[derive(Debug)]
pub struct PolicyLibrary {
    schema: Schema,
    base: Vec<Policy>,
    managed: Vec<ManagedPolicy>,
}

impl PolicyLibrary {
    /// Skema dan kebijakan yang ditanam di biner.
    pub fn embedded() -> Result<Self, CedarError> {
        let texts: Vec<&str> = POLICY_FILES.iter().map(|(_, text)| *text).collect();
        Self::from_sources(SCHEMA_FILE, &texts, DEFAULTS_FILE)
    }

    /// Mem-parse skema, kebijakan, dan mode bawaan, lalu memvalidasi semuanya:
    /// - setiap kebijakan punya `@id` unik dan lolos validasi `Strict` tanpa peringatan;
    /// - setiap kebijakan selain BASE punya mode bawaan, dan sebaliknya;
    /// - kebijakan terkunci (BE §9.7) bermode bawaan `enforce`.
    pub fn from_sources(
        schema_text: &str,
        policy_texts: &[&str],
        defaults_text: &str,
    ) -> Result<Self, CedarError> {
        let (schema, _warnings) = Schema::from_cedarschema_str(schema_text)
            .map_err(|error| CedarError::load(format!("skema: {error}")))?;
        let mut all = PolicySet::new();
        let mut parsed = Vec::new();
        for text in policy_texts {
            let set = PolicySet::from_str(text)
                .map_err(|error| CedarError::load(format!("kebijakan: {error}")))?;
            for policy in set.policies() {
                let id = policy
                    .annotation("id")
                    .ok_or_else(|| CedarError::load("kebijakan tanpa @id"))?
                    .to_owned();
                let policy = policy.new_id(PolicyId::new(&id));
                all.add(policy.clone())
                    .map_err(|_| CedarError::load(format!("@id {id} ganda")))?;
                parsed.push((id, policy));
            }
        }
        validate(&schema, &all)?;

        let mut defaults = parse_defaults(defaults_text)?;
        let mut base = Vec::new();
        let mut managed = Vec::new();
        for (id, policy) in parsed {
            if id == BASE_POLICY {
                base.push(policy);
                continue;
            }
            let default = defaults
                .remove(&id)
                .ok_or_else(|| CedarError::load(format!("{id} tanpa mode bawaan")))?;
            if is_locked(&id) && default != PolicyMode::Enforce {
                return Err(CedarError::load(format!("{id} terkunci enforce")));
            }
            managed.push(ManagedPolicy {
                id,
                policy,
                default,
            });
        }
        if base.is_empty() {
            return Err(CedarError::load("kebijakan BASE tidak ada"));
        }
        if let Some(id) = defaults.keys().next() {
            return Err(CedarError::load(format!(
                "mode bawaan {id} tanpa kebijakan"
            )));
        }
        Ok(Self {
            schema,
            base,
            managed,
        })
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// `policy_id` adalah kebijakan yang modenya dapat diatur per tenant.
    pub fn knows(&self, policy_id: &str) -> bool {
        self.managed.iter().any(|policy| policy.id == policy_id)
    }

    /// Menyusun PolicySet tenant dari mode di `authz_policies` (`overrides`). Kebijakan terkunci
    /// selalu `enforce`; kebijakan tanpa baris memakai mode bawaan; baris untuk kebijakan yang
    /// tidak dimuat diabaikan.
    pub fn compose(
        &self,
        overrides: &HashMap<String, PolicyMode>,
    ) -> Result<ComposedPolicies, CedarError> {
        let mut enforce = PolicySet::new();
        for policy in &self.base {
            add(&mut enforce, policy)?;
        }
        let mut shadow_only = Vec::new();
        for policy in &self.managed {
            match policy.mode(overrides) {
                PolicyMode::Enforce => add(&mut enforce, &policy.policy)?,
                PolicyMode::Shadow => shadow_only.push(&policy.policy),
                PolicyMode::Off => {}
            }
        }
        let shadow = if shadow_only.is_empty() {
            None
        } else {
            let mut shadow = enforce.clone();
            for policy in shadow_only {
                add(&mut shadow, policy)?;
            }
            Some(shadow)
        };
        Ok(ComposedPolicies { enforce, shadow })
    }

    /// Kebijakan `forbid` yang scope action-nya mencakup `action`, langsung atau lewat grup
    /// action, dengan mode tenant seperti [`Self::compose`]; urut ID (BE §9.10, Q-080). ABAC-01
    /// ditegakkan di Rust untuk semua action, jadi tidak termasuk.
    pub fn restricting(
        &self,
        action: &PermissionDef,
        overrides: &HashMap<String, PolicyMode>,
    ) -> Vec<RestrictingPolicy> {
        let names: Vec<&str> = std::iter::once(action.key)
            .chain(ActionGroup::of(action).map(ActionGroup::name))
            .collect();
        let covers = |uid: &EntityUid| names.contains(&uid.id().unescaped());
        let mut found: Vec<RestrictingPolicy> = self
            .managed
            .iter()
            .filter(|managed| managed.policy.effect() == Effect::Forbid)
            .filter(|managed| match managed.policy.action_constraint() {
                ActionConstraint::Any => true,
                ActionConstraint::Eq(uid) => covers(&uid),
                ActionConstraint::In(uids) => uids.iter().any(covers),
            })
            .map(|managed| RestrictingPolicy {
                id: managed.id.clone(),
                mode: managed.mode(overrides),
            })
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Semua kebijakan yang dimuat beserta mode tenant seperti [`Self::compose`], urut ID
    /// (Q-098). BASE selalu `enforce` dan terkunci. `params` per ID dari `authz_policies`;
    /// objek kosong bila tidak ada.
    pub fn states(
        &self,
        overrides: &HashMap<String, PolicyMode>,
        params: &mut BTreeMap<String, Map<String, Value>>,
    ) -> Vec<PolicyState> {
        let mut states: Vec<PolicyState> = self
            .managed
            .iter()
            .map(|managed| PolicyState {
                id: managed.id.clone(),
                mode: managed.mode(overrides),
                default_mode: managed.default,
                locked: is_locked(&managed.id),
                params: params.remove(&managed.id).unwrap_or_default(),
            })
            .collect();
        states.push(PolicyState {
            id: BASE_POLICY.to_owned(),
            mode: PolicyMode::Enforce,
            default_mode: PolicyMode::Enforce,
            locked: true,
            params: params.remove(BASE_POLICY).unwrap_or_default(),
        });
        states.sort_by(|a, b| a.id.cmp(&b.id));
        states
    }
}

/// Memeriksa berkas di direktori `policies/` (untuk `cargo xtask check-cedar`):
/// - `schema.cedarschema` sama dengan skema yang dihasilkan dari katalog;
/// - berkas `.cedar` di direktori sama dengan yang ditanam di biner ([`POLICY_FILES`]);
/// - skema, kebijakan, dan `defaults.toml` di disk lolos [`PolicyLibrary::from_sources`].
///
/// Mengembalikan jumlah kebijakan yang diperiksa.
pub fn check_directory(dir: &Path) -> Result<usize, CedarError> {
    let read = |path: &Path| {
        std::fs::read_to_string(path)
            .map_err(|error| CedarError::load(format!("{}: {error}", path.display())))
    };
    let schema_text = read(&dir.join("schema.cedarschema"))?;
    if schema_text != super::schema::schema_text() {
        return Err(CedarError::load(
            "schema.cedarschema berbeda dari katalog; jalankan `cargo xtask gen-cedar-schema`",
        ));
    }
    let mut files = Vec::new();
    collect_cedar_files(dir, dir, &mut files)?;
    files.sort();
    let mut embedded: Vec<String> = POLICY_FILES
        .iter()
        .map(|(path, _)| (*path).to_owned())
        .collect();
    embedded.sort();
    let on_disk: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
    if on_disk != embedded {
        return Err(CedarError::load(format!(
            "berkas kebijakan {on_disk:?} tidak sama dengan yang ditanam di infrastructure::cedar::library {embedded:?}"
        )));
    }
    let texts: Vec<&str> = files.iter().map(|(_, text)| text.as_str()).collect();
    let defaults = read(&dir.join("defaults.toml"))?;
    PolicyLibrary::from_sources(&schema_text, &texts, &defaults)?;
    Ok(texts.len())
}

fn collect_cedar_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, String)>,
) -> Result<(), CedarError> {
    let io = |error: std::io::Error| CedarError::load(format!("{}: {error}", dir.display()));
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let path = entry.map_err(io)?.path();
        if path.is_dir() {
            collect_cedar_files(root, &path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("cedar") {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| CedarError::load(error.to_string()))?
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let text = std::fs::read_to_string(&path).map_err(io)?;
            out.push((relative, text));
        }
    }
    Ok(())
}

fn add(set: &mut PolicySet, policy: &Policy) -> Result<(), CedarError> {
    set.add(policy.clone())
        .map_err(|error| CedarError::load(format!("PolicySet: {error}")))
}

fn validate(schema: &Schema, policies: &PolicySet) -> Result<(), CedarError> {
    let result = Validator::new(schema.clone()).validate(policies, ValidationMode::Strict);
    let problems: Vec<String> = result
        .validation_errors()
        .map(ToString::to_string)
        .chain(result.validation_warnings().map(ToString::to_string))
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(CedarError::load(format!(
            "validasi Strict: {}",
            problems.join("; ")
        )))
    }
}

/// Mem-parse `policies/defaults.toml`. Hanya subset yang dipakai berkas itu: baris kosong,
/// komentar `#`, dan `"ID" = "mode"`; selain itu ditolak.
pub fn parse_defaults(text: &str) -> Result<BTreeMap<String, PolicyMode>, CedarError> {
    let mut defaults = BTreeMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let invalid = || CedarError::load(format!("defaults.toml baris {}: {line}", index + 1));
        let (key, value) = line.split_once('=').ok_or_else(invalid)?;
        let key = quoted(key).ok_or_else(invalid)?;
        let mode = quoted(value)
            .and_then(|value| PolicyMode::parse(value).ok())
            .ok_or_else(invalid)?;
        if defaults.insert(key.to_owned(), mode).is_some() {
            return Err(invalid());
        }
    }
    Ok(defaults)
}

fn quoted(text: &str) -> Option<&str> {
    let inner = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!inner.is_empty() && !inner.contains(['"', '\\'])).then_some(inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cedar::schema::schema_text;

    fn texts() -> Vec<&'static str> {
        POLICY_FILES.iter().map(|(_, text)| *text).collect()
    }

    #[test]
    fn kebijakan_tertanam_lolos_validasi_strict() {
        let library = PolicyLibrary::embedded().unwrap();
        for id in ["ABAC-02", "ABAC-03", "ABAC-04"] {
            assert!(library.knows(id), "{id}");
        }
        assert!(!library.knows("BASE"));
        assert!(!library.knows("ABAC-01"));
    }

    #[test]
    fn status_kebijakan_urut_id_termasuk_base_terkunci() {
        let mut policies = texts();
        policies.push(
            "@id(\"UJI-01\") forbid (principal, action == Action::\"master:manage\", resource) when { principal.impersonating };",
        );
        let defaults = format!("{DEFAULTS_FILE}\"UJI-01\" = \"off\"\n");
        let library = PolicyLibrary::from_sources(SCHEMA_FILE, &policies, &defaults).unwrap();
        let overrides = HashMap::from([
            ("UJI-01".to_owned(), PolicyMode::Shadow),
            ("ABAC-03".to_owned(), PolicyMode::Off),
        ]);
        let mut params = BTreeMap::from([(
            "UJI-01".to_owned(),
            Map::from_iter([("batas".to_owned(), Value::from(3))]),
        )]);
        let states = library.states(&overrides, &mut params);
        let summary: Vec<(&str, PolicyMode, PolicyMode, bool, usize)> = states
            .iter()
            .map(|s| {
                (
                    s.id.as_str(),
                    s.mode,
                    s.default_mode,
                    s.locked,
                    s.params.len(),
                )
            })
            .collect();
        use PolicyMode::{Enforce, Off, Shadow};
        assert_eq!(
            summary,
            vec![
                ("ABAC-02", Enforce, Enforce, true, 0),
                ("ABAC-03", Enforce, Enforce, true, 0),
                ("ABAC-04", Enforce, Enforce, true, 0),
                ("ABAC-05", Shadow, Shadow, false, 0),
                ("ABAC-06", Shadow, Shadow, false, 0),
                ("ABAC-07", Off, Off, false, 0),
                ("BASE", Enforce, Enforce, true, 0),
                ("UJI-01", Shadow, Off, false, 1),
            ]
        );
    }

    #[test]
    fn berkas_skema_sama_dengan_katalog() {
        assert_eq!(SCHEMA_FILE, schema_text());
    }

    #[test]
    fn kontrol_negatif_atribut_tidak_ada_ditolak() {
        let mut policies = texts();
        policies.push(
            "@id(\"NEG\") permit (principal, action, resource) when { context.no_such_attr };",
        );
        let err = PolicyLibrary::from_sources(SCHEMA_FILE, &policies, DEFAULTS_FILE).unwrap_err();
        assert!(err.to_string().contains("Strict"), "{err}");
    }

    #[test]
    fn action_tidak_ada_di_katalog_ditolak() {
        let mut policies = texts();
        policies
            .push("@id(\"NEG\") forbid (principal, action == Action::\"data:delete\", resource);");
        let defaults = format!("{DEFAULTS_FILE}\"NEG\" = \"off\"\n");
        assert!(PolicyLibrary::from_sources(SCHEMA_FILE, &policies, &defaults).is_err());
    }

    #[test]
    fn mode_bawaan_wajib_lengkap_dan_terkunci_enforce() {
        let missing = "\"ABAC-02\" = \"enforce\"\n\"ABAC-03\" = \"enforce\"\n";
        assert!(PolicyLibrary::from_sources(SCHEMA_FILE, &texts(), missing).is_err());
        let extra = format!("{DEFAULTS_FILE}\"ABAC-09\" = \"off\"\n");
        assert!(PolicyLibrary::from_sources(SCHEMA_FILE, &texts(), &extra).is_err());
        let unlocked = DEFAULTS_FILE.replace("\"ABAC-04\" = \"enforce\"", "\"ABAC-04\" = \"off\"");
        assert!(PolicyLibrary::from_sources(SCHEMA_FILE, &texts(), &unlocked).is_err());
    }

    #[test]
    fn parser_defaults_hanya_subset_yang_dipakai() {
        let parsed =
            parse_defaults("# komentar\n\n\"A-1\" = \"shadow\"\n  \"B\"=\"off\"  \n").unwrap();
        assert_eq!(parsed["A-1"], PolicyMode::Shadow);
        assert_eq!(parsed["B"], PolicyMode::Off);
        for bad in [
            "A = \"off\"",
            "\"A\" = off",
            "\"A\" = \"audit\"",
            "\"A\" = \"off\" # komentar",
            "[modes]",
            "\"A\" = \"off\"\n\"A\" = \"enforce\"",
        ] {
            assert!(parse_defaults(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn penyusunan_mengikuti_mode_dan_kunci() {
        let shadow_policy = "@id(\"TEST-SHADOW\") forbid (principal, action, resource) when { context.rbac_granted };";
        let mut policies = texts();
        policies.push(shadow_policy);
        let defaults = format!("{DEFAULTS_FILE}\"TEST-SHADOW\" = \"off\"\n");
        let library = PolicyLibrary::from_sources(SCHEMA_FILE, &policies, &defaults).unwrap();
        let ids = |set: &PolicySet| {
            let mut ids: Vec<String> = set.policies().map(|p| p.id().to_string()).collect();
            ids.sort();
            ids
        };

        let bawaan = library.compose(&HashMap::new()).unwrap();
        assert_eq!(
            ids(&bawaan.enforce),
            ["ABAC-02", "ABAC-03", "ABAC-04", "BASE"]
        );
        assert_eq!(
            bawaan.shadow.as_ref().map(ids),
            Some(
                [
                    "ABAC-02", "ABAC-03", "ABAC-04", "ABAC-05", "ABAC-06", "BASE"
                ]
                .map(String::from)
                .into()
            )
        );
        let off = ["ABAC-05", "ABAC-06"].map(|id| (id.to_owned(), PolicyMode::Off));
        let off = HashMap::from(off);
        assert!(library.compose(&off).unwrap().shadow.is_none());

        let overrides = HashMap::from([
            ("TEST-SHADOW".to_owned(), PolicyMode::Shadow),
            // Kebijakan terkunci tidak dapat dimatikan lewat authz_policies.
            ("ABAC-03".to_owned(), PolicyMode::Off),
        ]);
        let composed = library.compose(&overrides).unwrap();
        assert_eq!(ids(&composed.enforce).len(), 4);
        let shadow = composed.shadow.unwrap();
        assert!(ids(&shadow).contains(&"TEST-SHADOW".to_owned()));
        assert!(ids(&shadow).contains(&"ABAC-03".to_owned()));
    }

    #[test]
    fn kebijakan_pembatas_mengikuti_scope_action_dan_mode() {
        let mut policies = texts();
        policies.push(
            "@id(\"TEST-ANY\") forbid (principal, action, resource) when { context.rbac_granted };",
        );
        policies.push(
            "@id(\"TEST-PERMIT\") permit (principal, action == Action::\"exams:view\", resource);",
        );
        let defaults = format!(
            "{DEFAULTS_FILE}\"TEST-ANY\" = \"off\"
\"TEST-PERMIT\" = \"enforce\"
"
        );
        let library = PolicyLibrary::from_sources(SCHEMA_FILE, &policies, &defaults).unwrap();
        let of = |key: &str, overrides: &HashMap<String, PolicyMode>| {
            let action = domain::authz::catalog::permission(key).unwrap();
            library
                .restricting(action, overrides)
                .into_iter()
                .map(|policy| (policy.id, policy.mode))
                .collect::<Vec<_>>()
        };
        let id = |id: &str, mode| (id.to_owned(), mode);
        let bawaan = HashMap::new();
        assert_eq!(
            of("exams:update", &bawaan),
            [
                id("ABAC-02", PolicyMode::Enforce),
                id("ABAC-03", PolicyMode::Enforce),
                id("TEST-ANY", PolicyMode::Off),
            ]
        );
        assert_eq!(
            of("access:manage", &bawaan),
            [
                id("ABAC-03", PolicyMode::Enforce),
                id("ABAC-04", PolicyMode::Enforce),
                id("TEST-ANY", PolicyMode::Off),
            ]
        );
        // `permit` tidak membatasi; `exams:view` tidak termasuk grup tulis mana pun.
        assert_eq!(of("exams:view", &bawaan), [id("TEST-ANY", PolicyMode::Off)]);

        let overrides = HashMap::from([
            ("TEST-ANY".to_owned(), PolicyMode::Shadow),
            ("ABAC-03".to_owned(), PolicyMode::Off),
        ]);
        assert_eq!(
            of("exams:create", &overrides),
            [
                id("ABAC-03", PolicyMode::Enforce),
                id("TEST-ANY", PolicyMode::Shadow),
            ]
        );
    }
}
