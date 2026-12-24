//! Bank soal (PRD 6.4, 9: `/admin/question-packages`, `questions:*`). F1-05.1: paket soal
//! ([`packages`], QB-01, QB-02, QB-15, ABAC-02; Q-125). F1-05.2: soal enam tipe dalam paket
//! ([`questions`], QB-03, QB-07, QB-12; Q-126). F1-05.3: wacana multimedia milik paket
//! ([`passages`], QB-05; Q-127). F1-05.4: saringan Jenis Soal dan Tanpa Kunci beserta jumlahnya
//! (QB-11), dan kunci paket setelah ada peserta mulai (QB-12, LOGIC-007; Q-135).

use serde_json::json;
use shared::error::{AppError, ConflictCode};

pub mod import;
pub mod packages;
pub mod passages;
pub mod questions;

/// Mutasi soal atau wacana pada paket yang sudah dikerjakan peserta (QB-12, Q-135).
fn package_locked() -> AppError {
    AppError::Conflict {
        code: ConflictCode::PackageLocked,
        details: json!({}),
    }
}
