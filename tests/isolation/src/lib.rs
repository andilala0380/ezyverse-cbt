//! Suite uji isolasi tenant (BE §5.8). Library ini hanya membaca daftar tabel; pengujiannya ada
//! di `tests/isolation.rs`.
//!
//! - Tabel tenant: tabel di skema `public` yang punya kolom `tenant_id`, kecuali tabel platform
//!   di [`platform_tables`] (BE §5.5).
//! - Tabel tercakup suite bila punya `fixtures/<tabel>.sql` yang mengisi baris tenant A dan B
//!   ([`TENANT_A`], [`TENANT_B`], dibuat oleh `tenants.sql`).
//! - `cargo xtask isolation-list` memakai aturan yang sama dari file migrasi.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Tenant A di `tenants.sql`.
pub const TENANT_A: &str = "0193a000-0000-7000-8000-0000000150a1";
/// Tenant B di `tenants.sql`.
pub const TENANT_B: &str = "0193a000-0000-7000-8000-0000000150b1";

/// SQL pembuat tenant A dan B.
pub const TENANTS_SQL: &str = include_str!("../tenants.sql");

const PLATFORM_TABLES: &str = include_str!("../platform-tables.txt");

/// Tabel platform (BE §5.5) dari `platform-tables.txt`.
pub fn platform_tables() -> BTreeSet<&'static str> {
    PLATFORM_TABLES
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

/// Nama tabel yang punya fixture, beserta isi SQL-nya, urut nama.
pub fn fixtures() -> std::io::Result<Vec<(String, String)>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(fixtures_dir())? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("sql") {
            continue;
        }
        if let Some(table) = path.file_stem().and_then(|s| s.to_str()) {
            found.push((table.to_owned(), std::fs::read_to_string(&path)?));
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daftar_platform_sesuai_be_5_5() {
        let tables = platform_tables();
        assert_eq!(tables.len(), 11);
        assert!(tables.contains("tenant_domains"));
        assert!(!tables.contains("tenant_settings"));
    }

    #[test]
    fn fixture_terbaca() {
        let names: Vec<String> = fixtures()
            .expect("fixtures")
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert!(names.contains(&"tenant_settings".to_owned()));
    }
}
