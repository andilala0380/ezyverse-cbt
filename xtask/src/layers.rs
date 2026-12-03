//! Aturan dependensi antar-crate (BE §2.2):
//!
//! ```text
//! shared  <-  domain  <-  application  <-  infrastructure  <-  api | worker | migrator  <-  bins
//! ```
//!
//! Sebuah paket hanya boleh bergantung pada paket internal di lapisan yang lebih rendah.
//! `api`, `worker`, dan `migrator` berada di lapisan yang sama sehingga tidak boleh saling
//! bergantung. `xtask` berdiri sendiri. Paket uji di `tests/` (BE §2.1) boleh memakai crate internal
//! mana pun, tetapi tidak boleh dipakai paket lain. Dependensi `dev` tidak diperiksa.

use anyhow::{Context, Result};
use serde_json::Value;

/// Crate yang disebut eksplisit di BE §2.2 sebagai terlarang untuk `domain`.
const DOMAIN_FORBIDDEN: [&str; 4] = ["sqlx", "axum", "tokio", "fred"];

#[derive(Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    /// Nama paket dependensi non-`dev`.
    pub deps: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Ranked(u8),
    Xtask,
    /// Paket uji di `tests/` (BE §2.1).
    Tests,
}

fn layer_of(name: &str) -> Option<Layer> {
    let layer = match name {
        "shared" => Layer::Ranked(0),
        "domain" => Layer::Ranked(1),
        "application" => Layer::Ranked(2),
        "infrastructure" => Layer::Ranked(3),
        "api" | "worker" | "migrator" => Layer::Ranked(4),
        "ezcbt-api" | "ezcbt-worker" | "ezcbt-migrator" => Layer::Ranked(5),
        "xtask" => Layer::Xtask,
        "isolation" => Layer::Tests,
        _ => return None,
    };
    Some(layer)
}

/// Membaca keluaran `cargo metadata --format-version 1 --no-deps`.
pub fn parse_metadata(json: &[u8]) -> Result<Vec<Package>> {
    let root: Value = serde_json::from_slice(json).context("keluaran cargo metadata bukan JSON")?;
    let packages = root["packages"]
        .as_array()
        .context("cargo metadata tanpa field `packages`")?;
    packages
        .iter()
        .map(|pkg| {
            let name = pkg["name"].as_str().context("paket tanpa nama")?.to_owned();
            let deps = pkg["dependencies"]
                .as_array()
                .with_context(|| format!("paket `{name}` tanpa field `dependencies`"))?
                .iter()
                .filter(|dep| dep["kind"].as_str() != Some("dev"))
                .filter_map(|dep| dep["name"].as_str().map(str::to_owned))
                .collect();
            Ok(Package { name, deps })
        })
        .collect()
}

/// Mengembalikan daftar pelanggaran; kosong berarti lulus.
pub fn check(packages: &[Package]) -> Vec<String> {
    let mut violations = Vec::new();
    let is_internal = |name: &str| packages.iter().any(|p| p.name == name);

    for pkg in packages {
        let Some(from) = layer_of(&pkg.name) else {
            violations.push(format!(
                "paket `{}` belum dipetakan ke lapisan BE §2.2; tambahkan di xtask/src/layers.rs",
                pkg.name
            ));
            continue;
        };
        for dep in &pkg.deps {
            if is_internal(dep) {
                let allowed = match (from, layer_of(dep)) {
                    (Layer::Ranked(f), Some(Layer::Ranked(t))) => t < f,
                    (Layer::Tests, Some(Layer::Ranked(_))) => true,
                    _ => false,
                };
                if !allowed {
                    violations.push(format!(
                        "`{}` tidak boleh bergantung pada `{dep}`",
                        pkg.name
                    ));
                }
            } else if pkg.name == "domain" && DOMAIN_FORBIDDEN.contains(&dep.as_str()) {
                violations.push(format!(
                    "`domain` tidak boleh bergantung pada `{dep}` (tanpa I/O, BE §2.2)"
                ));
            }
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, deps: &[&str]) -> Package {
        Package {
            name: name.to_owned(),
            deps: deps.iter().map(|d| (*d).to_owned()).collect(),
        }
    }

    fn valid_workspace() -> Vec<Package> {
        vec![
            pkg("shared", &[]),
            pkg("domain", &["shared"]),
            pkg("application", &["domain", "shared"]),
            pkg("infrastructure", &["application", "domain", "shared"]),
            pkg("api", &["infrastructure", "application"]),
            pkg("worker", &["infrastructure", "application"]),
            pkg("migrator", &["infrastructure", "application"]),
            pkg("ezcbt-api", &["api"]),
            pkg("ezcbt-worker", &["worker"]),
            pkg("ezcbt-migrator", &["migrator"]),
            pkg("xtask", &["anyhow", "serde_json"]),
            pkg("isolation", &["infrastructure", "migrator", "domain"]),
        ]
    }

    fn with(mut packages: Vec<Package>, name: &str, extra_dep: &str) -> Vec<Package> {
        if let Some(p) = packages.iter_mut().find(|p| p.name == name) {
            p.deps.push(extra_dep.to_owned());
        }
        packages
    }

    #[test]
    fn valid_workspace_passes() {
        assert!(check(&valid_workspace()).is_empty());
    }

    #[test]
    fn upward_dependency_is_rejected() {
        let v = check(&with(valid_workspace(), "domain", "application"));
        assert_eq!(v, ["`domain` tidak boleh bergantung pada `application`"]);
    }

    #[test]
    fn application_on_infrastructure_is_rejected() {
        let v = check(&with(valid_workspace(), "application", "infrastructure"));
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn sibling_delivery_crates_are_rejected() {
        let v = check(&with(valid_workspace(), "api", "worker"));
        assert_eq!(v, ["`api` tidak boleh bergantung pada `worker`"]);
    }

    #[test]
    fn domain_io_crates_are_rejected() {
        for forbidden in DOMAIN_FORBIDDEN {
            let v = check(&with(valid_workspace(), "domain", forbidden));
            assert_eq!(v.len(), 1, "{forbidden} harus ditolak");
        }
    }

    #[test]
    fn xtask_is_isolated() {
        assert_eq!(check(&with(valid_workspace(), "xtask", "shared")).len(), 1);
        assert_eq!(
            check(&with(valid_workspace(), "ezcbt-api", "xtask")).len(),
            1
        );
    }

    #[test]
    fn test_package_cannot_be_depended_on() {
        assert_eq!(check(&with(valid_workspace(), "api", "isolation")).len(), 1);
        assert_eq!(
            check(&with(valid_workspace(), "isolation", "xtask")).len(),
            1
        );
    }

    #[test]
    fn unmapped_package_is_rejected() {
        let mut packages = valid_workspace();
        packages.push(pkg("reporting", &[]));
        assert_eq!(check(&packages).len(), 1);
    }

    #[test]
    fn parse_metadata_skips_dev_dependencies() {
        let json = br#"{"packages":[{"name":"domain","dependencies":[
            {"name":"shared","kind":null},
            {"name":"tokio","kind":"dev"},
            {"name":"cc","kind":"build"}]}]}"#;
        let packages = parse_metadata(json).expect("JSON tes valid");
        assert_eq!(packages, [pkg("domain", &["shared", "cc"])]);
    }
}
