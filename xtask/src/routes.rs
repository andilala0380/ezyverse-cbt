//! `cargo xtask check-routes` (BE §9.9, §18; Q-078): rute hanya boleh didaftarkan lewat registri
//! `api::routing`.
//!
//! Registri memaksa deklarasi akses (`.public()`, `.authenticated()`, `.perm(x)`) saat kompilasi:
//! builder tanpa deklarasi tidak punya `handler`. Yang bisa lolos hanya rute yang dipasang langsung
//! ke `axum::Router`, jadi pemeriksaan ini menolak pemanggilan pemasang rute Axum di kode produksi
//! (`crates/*/src`, `bins/*/src`) selain di berkas registri. Modul uji (`#[cfg(test)] mod …`)
//! dilewati.

/// Berkas registri, relatif terhadap akar workspace.
pub const REGISTRY: &str = "crates/api/src/routing.rs";

/// Pemasang rute `axum::Router` yang melewati registri.
const FORBIDDEN: &[&str] = &[
    ".route(",
    ".route_service(",
    ".nest(",
    ".nest_service(",
    ".fallback(",
    ".fallback_service(",
    ".method_not_allowed_fallback(",
];

/// Satu pemanggilan terlarang: nomor baris (mulai 1) dan pemanggilannya.
#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub line: usize,
    pub call: &'static str,
}

/// Pemanggilan terlarang di `source`, tanpa komentar baris dan modul uji.
pub fn violations(source: &str) -> Vec<Violation> {
    let mut found = Vec::new();
    let mut cfg_test = false;
    for (index, line) in source.lines().enumerate() {
        let code = line.trim_start();
        if code.is_empty() || code.starts_with("//") {
            continue;
        }
        if cfg_test && (code.starts_with("mod ") || code.starts_with("pub mod ")) {
            break;
        }
        cfg_test = code.starts_with("#[cfg(test)]");
        found.extend(
            FORBIDDEN
                .iter()
                .filter(|call| code.contains(*call))
                .map(|call| Violation {
                    line: index + 1,
                    call,
                }),
        );
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registri_bersih() {
        let source = "pub fn routes() -> RouteTable {\n    RouteTable::new()\n        \
                      .add(get(\"/a\").public().handler(a))\n}\n";
        assert!(violations(source).is_empty());
    }

    #[test]
    fn pemasangan_langsung_ditolak() {
        let source = "fn app() -> Router {\n    Router::new()\n        .route(\"/a\", get(a))\n        \
                      .nest(\"/b\", other())\n        .fallback(missing)\n}\n";
        assert_eq!(
            violations(source),
            vec![
                Violation {
                    line: 3,
                    call: ".route(",
                },
                Violation {
                    line: 4,
                    call: ".nest(",
                },
                Violation {
                    line: 5,
                    call: ".fallback(",
                },
            ]
        );
    }

    #[test]
    fn route_service_tidak_terhitung_ganda() {
        let source = "let r = Router::new().route_service(\"/a\", svc);\n";
        assert_eq!(
            violations(source),
            vec![Violation {
                line: 1,
                call: ".route_service(",
            }]
        );
    }

    #[test]
    fn komentar_dan_modul_uji_dilewati() {
        let source = "/// Contoh: `Router::new().route(\"/a\", get(a))`.\n\
                      fn a() {}\n\n#[cfg(test)]\nmod tests {\n    fn app() {\n        \
                      Router::new().route(\"/a\", get(a));\n    }\n}\n";
        assert!(violations(source).is_empty());
    }

    #[test]
    fn fungsi_cfg_test_tetap_diperiksa() {
        let source =
            "#[cfg(test)]\nfn app() -> Router {\n    Router::new().route(\"/a\", get(a))\n}\n";
        assert_eq!(
            violations(source),
            vec![Violation {
                line: 3,
                call: ".route(",
            }]
        );
    }
}
