//! Perintah pemeriksaan proyek (BE §2.3). Jalankan dengan `cargo xtask <perintah>`.

mod layers;

use std::path::Path;
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};

const USAGE: &str = "penggunaan: cargo xtask <perintah>

perintah:
  check-layers   periksa aturan dependensi antar-crate (BE §2.2)";

fn main() -> Result<ExitCode> {
    match std::env::args().nth(1).as_deref() {
        Some("check-layers") => check_layers(),
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::from(2))
        }
    }
}

fn check_layers() -> Result<ExitCode> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("xtask harus berada di dalam workspace")?
        .join("Cargo.toml");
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
