//! Binary berhenti dengan pesan yang menyebut variabel wajib yang kosong (BE §4).

use std::process::Command;

#[test]
fn konfigurasi_kosong_berhenti_dengan_pesan() {
    let out = Command::new(env!("CARGO_BIN_EXE_ezcbt-worker"))
        .env_clear()
        .output()
        .expect("jalankan binary");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    for name in ["EZCBT_ENV", "DATABASE_WORKER_QUEUE_URL"] {
        assert!(
            stderr.contains(&format!("{name} wajib diisi")),
            "{name}: {stderr}"
        );
    }
}
