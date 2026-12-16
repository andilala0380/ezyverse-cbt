//! Perintah pemeriksaan proyek (BE §2.3). Jalankan dengan `cargo xtask <perintah>`.

mod isolation;
mod layers;
mod routes;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};

const USAGE: &str = "penggunaan: cargo xtask <perintah>

perintah:
  check-layers     periksa aturan dependensi antar-crate (BE §2.2)
  isolation-list   cetak tabel tenant yang belum masuk suite isolasi (BE §5.8; harus kosong)
  gen-openapi      tulis openapi.json dari anotasi utoipa (BE §2.3); `--check` gagal bila berbeda
  gen-cedar-schema tulis policies/schema.cedarschema dari katalog izin (BE §9.6, Q-065)
  check-cedar      validasi Strict policies/*.cedar terhadap skema, mode bawaan, dan katalog (BE §9.6)
  check-routes     tolak rute yang dipasang di luar registri api::routing (BE §9.9, Q-078)";

fn main() -> Result<ExitCode> {
    match std::env::args().nth(1).as_deref() {
        Some("check-layers") => check_layers(),
        Some("isolation-list") => isolation_list(),
        Some("gen-openapi") => gen_openapi(std::env::args().nth(2).as_deref() == Some("--check")),
        Some("gen-cedar-schema") => gen_cedar_schema(),
        Some("check-cedar") => check_cedar(),
        Some("check-routes") => check_routes(),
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

/// `openapi.json` di akar repositori, dihasilkan `ezcbt-api openapi` (xtask tidak boleh bergantung
/// pada crate internal, BE §2.2). Dengan `check`, berkas tidak ditulis; beda → gagal.
fn gen_openapi(check: bool) -> Result<ExitCode> {
    let root = workspace_root()?;
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args([
            "run",
            "--quiet",
            "--locked",
            "-p",
            "ezcbt-api",
            "--",
            "openapi",
        ])
        .current_dir(&root)
        .output()
        .context("gagal menjalankan `ezcbt-api openapi`")?;
    if !output.status.success() {
        bail!(
            "`ezcbt-api openapi` gagal: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let generated = String::from_utf8(output.stdout).context("keluaran bukan UTF-8")?;
    let path = root.join("openapi.json");
    if check {
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        if committed == generated {
            println!("gen-openapi: openapi.json mutakhir");
            return Ok(ExitCode::SUCCESS);
        }
        eprintln!(
            "gen-openapi: openapi.json berbeda dari anotasi; jalankan `cargo xtask gen-openapi`"
        );
        return Ok(ExitCode::FAILURE);
    }
    std::fs::write(&path, generated)
        .with_context(|| format!("gagal menulis {}", path.display()))?;
    println!("gen-openapi: {} ditulis", path.display());
    Ok(ExitCode::SUCCESS)
}

/// Menjalankan `ezcbt-migrator <args>` dan mengembalikan stdout-nya. Skema dan validasi Cedar ada di
/// `infrastructure::cedar`; xtask tidak boleh bergantung pada crate internal (BE §2.2).
fn run_migrator(args: &[&str]) -> Result<std::process::Output> {
    let root = workspace_root()?;
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    Command::new(cargo)
        .args(["run", "--quiet", "--locked", "-p", "ezcbt-migrator", "--"])
        .args(args)
        .current_dir(&root)
        .output()
        .context("gagal menjalankan `ezcbt-migrator`")
}

fn gen_cedar_schema() -> Result<ExitCode> {
    let output = run_migrator(&["cedar-schema"])?;
    if !output.status.success() {
        bail!(
            "`ezcbt-migrator cedar-schema` gagal: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let path = workspace_root()?
        .join("policies")
        .join("schema.cedarschema");
    std::fs::write(&path, &output.stdout)
        .with_context(|| format!("gagal menulis {}", path.display()))?;
    println!("gen-cedar-schema: {} ditulis", path.display());
    Ok(ExitCode::SUCCESS)
}

fn check_cedar() -> Result<ExitCode> {
    let output = run_migrator(&["check-policies", "policies"])?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    if output.status.success() {
        return Ok(ExitCode::SUCCESS);
    }
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    eprintln!("check-cedar: gagal");
    Ok(ExitCode::FAILURE)
}

fn check_routes() -> Result<ExitCode> {
    let root = workspace_root()?;
    if !root.join(routes::REGISTRY).is_file() {
        bail!("registri rute {} tidak ditemukan", routes::REGISTRY);
    }
    let mut files = Vec::new();
    for group in ["crates", "bins"] {
        let dir = root.join(group);
        for entry in
            std::fs::read_dir(&dir).with_context(|| format!("membaca {}", dir.display()))?
        {
            let src = entry?.path().join("src");
            if src.is_dir() {
                rust_files(&src, &mut files)?;
            }
        }
    }
    files.sort();
    let mut count = 0;
    for file in &files {
        let relative = file
            .strip_prefix(&root)
            .context("berkas di luar workspace")?
            .to_string_lossy()
            .replace('\\', "/");
        if relative == routes::REGISTRY {
            continue;
        }
        let source =
            std::fs::read_to_string(file).with_context(|| format!("membaca {relative}"))?;
        for violation in routes::violations(&source) {
            eprintln!(
                "{relative}:{}: `{}` memasang rute di luar registri; daftarkan lewat api::routing dengan .public(), .authenticated(), atau .perm(x)",
                violation.line, violation.call
            );
            count += 1;
        }
    }
    if count == 0 {
        println!("check-routes: OK ({} berkas)", files.len());
        return Ok(ExitCode::SUCCESS);
    }
    eprintln!("check-routes: {count} pelanggaran");
    Ok(ExitCode::FAILURE)
}

/// Semua berkas `.rs` di bawah `dir`, rekursif.
fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("membaca {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, files)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    Ok(())
}
