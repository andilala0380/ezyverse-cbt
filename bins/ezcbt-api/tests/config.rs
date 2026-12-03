//! Binary berhenti dengan pesan yang menyebut semua variabel wajib yang kosong (BE §4, F0-09).

use std::process::Command;

#[test]
fn konfigurasi_kosong_berhenti_dengan_pesan() {
    let out = Command::new(env!("CARGO_BIN_EXE_ezcbt-api"))
        .env_clear()
        .output()
        .expect("jalankan binary");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    for name in [
        "EZCBT_ENV",
        "DATABASE_URL",
        "DATABASE_PLATFORM_URL",
        "DRAGONFLY_URL",
        "S3_ENDPOINT",
        "JWT_ACCESS_SECRET",
        "EZCBT_KEK_CURRENT",
        "EZCBT_KEK_CURRENT_VERSION",
        "MEDIA_URL_SECRET",
    ] {
        assert!(
            stderr.contains(&format!("{name} wajib diisi")),
            "{name}: {stderr}"
        );
    }
}
