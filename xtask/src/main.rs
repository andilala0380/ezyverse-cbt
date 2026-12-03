//! Perintah pemeriksaan proyek (BE §2.3). Jalankan dengan `cargo xtask <perintah>`.

mod isolation;
mod layers;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};

const USAGE: &str = "penggunaan: cargo xtask <perintah>

perintah:
  check-layers     periksa aturan dependensi antar-crate (BE §2.2)
  isolation-list   cetak tabel tenant yang belum masuk suite isolasi (BE §5.8; harus kosong)";

fn main() -> Result<ExitCode> {
    match std::env::args().nth(1).as_deref() {
        Some("check-layers") => check_layers(),
        Some("isolation-list") => isolation_list(),
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::from(2))
        }
    }
}

fn workspace_root() -> Result<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .context("xtask harus berada di dalam workspace")
}

fn check_layers() -> Result<ExitCode> {
    let manifest = workspace_root()?.join("Cargo.toml");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--manifest-path",
        ])
        .arg(&manifest)
        .output()
        .context("gagal menjalankan `cargo metadata`")?;
    if !output.status.success() {
        bail!(
            "`cargo metadata` gagal: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let packages = layers::parse_metadata(&output.stdout)?;
    let violations = layers::check(&packages);
    if violations.is_empty() {
        println!("check-layers: OK ({} paket)", packages.len());
        return Ok(ExitCode::SUCCESS);
    }
    for violation in &violations {
        eprintln!("pelanggaran: {violation}");
    }
    eprintln!("check-layers: {} pelanggaran", violations.len());
    Ok(ExitCode::FAILURE)
}

/// Nama file berekstensi `ext` di `dir`, urut nama.
fn files_with_extension(dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in
        std::fs::read_dir(dir).with_context(|| format!("gagal membaca {}", dir.display()))?
    {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn isolation_list() -> Result<ExitCode> {
    let root = workspace_root()?;
    let mut migrations = Vec::new();
    for path in files_with_extension(&root.join("migrations"), "sql")? {
        migrations.push(
            std::fs::read_to_string(&path)
                .with_context(|| format!("gagal membaca {}", path.display()))?,
        );
    }
    let tenant_tables = isolation::tenant_tables(migrations.iter().map(String::as_str));

    let suite = root.join("tests").join("isolation");
    let platform_file = suite.join("platform-tables.txt");
    let platform = isolation::parse_table_list(
        &std::fs::read_to_string(&platform_file)
            .with_context(|| format!("gagal membaca {}", platform_file.display()))?,
    );
    let covered: std::collections::BTreeSet<String> =
        files_with_extension(&suite.join("fixtures"), "sql")?
            .iter()
            .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
            .collect();

    let uncovered: Vec<&String> = tenant_tables
        .iter()
        .filter(|t| !platform.contains(*t) && !covered.contains(*t))
        .collect();
    if uncovered.is_empty() {
        println!(
            "isolation-list: OK ({} tabel tenant tercakup)",
            tenant_tables
                .iter()
                .filter(|t| !platform.contains(*t))
                .count()
        );
        return Ok(ExitCode::SUCCESS);
    }
    for table in &uncovered {
        println!("{table}");
    }
    eprintln!(
        "isolation-list: {} tabel tenant belum masuk suite isolasi; tambahkan tests/isolation/fixtures/<tabel>.sql",
        uncovered.len()
    );
    Ok(ExitCode::FAILURE)
}
