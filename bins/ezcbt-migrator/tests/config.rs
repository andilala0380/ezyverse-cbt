//! Binary berhenti dengan pesan jelas bila DATABASE_MIGRATOR_URL kosong (BE §4).

use std::process::Command;

#[test]
fn tanpa_url_berhenti_dengan_pesan() {
    for value in [None, Some("")] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ezcbt-migrator"));
        match value {
            None => cmd.env_remove("DATABASE_MIGRATOR_URL"),
            Some(v) => cmd.env("DATABASE_MIGRATOR_URL", v),
        };
        let out = cmd.output().expect("jalankan binary");
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("DATABASE_MIGRATOR_URL wajib diisi"),
            "{stderr}"
        );
    }
}

#[test]
fn perintah_tidak_dikenal_ditolak() {
    let out = Command::new(env!("CARGO_BIN_EXE_ezcbt-migrator"))
        .arg("hapus-semua")
        .output()
        .expect("jalankan binary");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("perintah tidak dikenal: hapus-semua"),
        "{stderr}"
    );
}
