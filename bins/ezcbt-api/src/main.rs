//! REST /api/v1 dan gateway WebSocket /ws. Main tipis: hanya merakit dependensi (BE §2.1).

use std::process::ExitCode;

use shared::config::ApiConfig;

fn main() -> ExitCode {
    // Konfigurasi dibaca paling awal: nilai wajib yang kosong menghentikan proses (BE §4).
    let _config = match ApiConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    ExitCode::SUCCESS
}
