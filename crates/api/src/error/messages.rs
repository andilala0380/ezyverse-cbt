//! Katalog pesan galat `id`/`en` (BE §7.1; teks disetujui pemilik produk, Q-010).
//! `match` lengkap: kode baru tidak akan terkompilasi sebelum punya pesan di kedua bahasa.

use shared::error::ErrorCode;

use super::Lang;

pub(super) fn message(code: ErrorCode, lang: Lang) -> &'static str {
    let (id, en) = texts(code);
    match lang {
        Lang::Id => id,
        Lang::En => en,
    }
}

fn texts(code: ErrorCode) -> (&'static str, &'static str) {
    use ErrorCode as C;
    match code {
        C::ValidationFailed => (
            "Data yang dikirim tidak valid. Periksa kembali isian Anda.",
            "The submitted data is invalid. Please check your input.",
        ),
        C::NotFound => ("Data tidak ditemukan.", "The requested data was not found."),
        C::Forbidden => (
            "Anda tidak memiliki izin untuk melakukan tindakan ini.",
            "You do not have permission to perform this action.",
        ),
        C::ConstraintViolation => (
            "Perubahan ini melanggar aturan pembatasan peran.",
            "This change violates a role constraint.",
        ),
        C::TenantMismatch => (
            "Sesi tidak berlaku untuk sekolah ini. Silakan masuk kembali.",
            "Your session is not valid for this school. Please sign in again.",
        ),
        C::TokenExpired => (
            "Sesi Anda telah berakhir. Silakan masuk kembali.",
            "Your session has expired. Please sign in again.",
        ),
        C::SessionRevoked => (
            "Sesi Anda telah diakhiri. Silakan masuk kembali.",
            "Your session has been ended. Please sign in again.",
        ),
        C::TenantSuspended => (
            "Akun sekolah sedang ditangguhkan. Hubungi admin sekolah.",
            "This school's account is suspended. Please contact your school administrator.",
        ),
        C::InvalidCredentials => (
            "Username atau password salah.",
            "Incorrect username or password.",
        ),
        C::AccountLocked => (
            "Akun terkunci sementara karena terlalu banyak percobaan password yang salah. Coba lagi nanti.",
            "Your account is temporarily locked after too many failed password attempts. Please try again later.",
        ),
        C::AccountBlockedViolation => (
            "Akun diblokir karena pelanggaran ujian. Hubungi pengawas.",
            "Your account is blocked due to an exam violation. Please contact your proctor.",
        ),
        C::AccountInUse => (
            "Akun ini sedang aktif di perangkat lain.",
            "This account is active on another device.",
        ),
        C::DeviceApprovalPending => (
            "Menunggu izin pengawas untuk pindah perangkat.",
            "Waiting for proctor approval to switch devices.",
        ),
        C::LoginResetPending => (
            "Permintaan reset login sedang menunggu persetujuan pengawas.",
            "Your login reset request is awaiting proctor approval.",
        ),
        C::LoginResetUnavailable => (
            "Tidak ada ujian hari ini. Hubungi pengawas.",
            "You have no exam today. Please contact your proctor.",
        ),
        C::DeviceRequestRejected => (
            "Permintaan pindah perangkat ditolak pengawas.",
            "Your device change request was rejected by the proctor.",
        ),
        C::TokenInvalid => ("Token ujian salah.", "The exam token is incorrect."),
        C::TokenRateLimited => (
            "Terlalu banyak percobaan token yang salah. Coba lagi nanti.",
            "Too many incorrect token attempts. Please try again later.",
        ),
        C::ExamNotOpen => (
            "Ujian belum dibuka atau sudah ditutup.",
            "The exam is not open at this time.",
        ),
        C::TimeOver => ("Waktu ujian sudah habis.", "Exam time is over."),
        C::InvalidTransition => (
            "Perubahan status peserta tidak sah.",
            "This participant status change is not allowed.",
        ),
        C::NoTimeLeft => (
            "Tambahan waktu tidak cukup untuk membuka kembali ujian.",
            "Not enough additional time to reopen the exam.",
        ),
        C::PackageLocked => (
            "Paket soal sudah dikerjakan peserta dan tidak dapat diubah.",
            "This question package has already been taken and cannot be changed.",
        ),
        C::Duplicates => (
            "Terdapat soal duplikat dalam data yang diimpor.",
            "The import contains duplicate questions.",
        ),
        C::MissingAnswerKey => (
            "Ada soal yang belum memiliki kunci jawaban.",
            "Some questions have no answer key.",
        ),
        C::DuplicateOptions => (
            "Ada soal dengan pilihan jawaban yang sama.",
            "Some questions have duplicate answer options.",
        ),
        C::QuotaExceeded => (
            "Kuota paket sekolah telah terlampaui.",
            "The school's plan quota has been exceeded.",
        ),
        C::MfaRequired => (
            "Tindakan ini memerlukan verifikasi dua langkah.",
            "This action requires two-step verification.",
        ),
        C::IdempotencyConflict => (
            "Permintaan ini sudah pernah dikirim dengan isi berbeda.",
            "This request was already sent with different content.",
        ),
        C::StaleWrite => (
            "Jawaban versi lama diabaikan.",
            "An older version of the answer was ignored.",
        ),
        C::InternalError => (
            "Terjadi kesalahan pada server. Silakan coba lagi.",
            "Something went wrong on the server. Please try again.",
        ),
        C::TenantTerminated => (
            "Layanan untuk sekolah ini sudah tidak tersedia.",
            "This school's service is no longer available.",
        ),
        C::WsTicketInvalid => (
            "Koneksi realtime gagal dibuka. Silakan coba lagi.",
            "The realtime connection could not be opened. Please try again.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use shared::error::ErrorCode;

    use super::{Lang, message};

    #[test]
    fn every_code_has_a_message_in_both_languages() {
        for &code in ErrorCode::ALL {
            let id = message(code, Lang::Id);
            let en = message(code, Lang::En);
            assert!(!id.trim().is_empty(), "{} tanpa pesan id", code.as_str());
            assert!(!en.trim().is_empty(), "{} tanpa pesan en", code.as_str());
            assert_ne!(id, en, "{}: pesan id dan en identik", code.as_str());
        }
    }
}

/// `frontend/src/shared/i18n/<lang>/errors.json` (FE §14: `errors.<code>` untuk setiap kode BE §7.2)
/// dibentuk dari katalog ini. Tes gagal bila berkas frontend berbeda; jalankan dengan
/// `EZCBT_UPDATE_FE_I18N=1` untuk menulis ulang.
#[cfg(test)]
mod frontend_catalog {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use shared::error::ErrorCode;

    use super::{Lang, message};

    fn catalog(lang: Lang) -> String {
        let map: BTreeMap<&str, &str> = ErrorCode::ALL
            .iter()
            .map(|&code| (code.as_str(), message(code, lang)))
            .collect();
        let mut text = serde_json::to_string_pretty(&map).expect("json");
        text.push('\n');
        text
    }

    #[test]
    fn errors_json_frontend_sama_dengan_katalog() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../frontend/src/shared/i18n");
        let update = std::env::var_os("EZCBT_UPDATE_FE_I18N").is_some();
        for (lang, dir) in [(Lang::Id, "id"), (Lang::En, "en")] {
            let path = root.join(dir).join("errors.json");
            let expected = catalog(lang);
            if update {
                std::fs::write(&path, &expected).expect("tulis errors.json");
                continue;
            }
            let actual = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                actual == expected,
                "{} tidak sama dengan katalog BE; jalankan tes dengan EZCBT_UPDATE_FE_I18N=1",
                path.display()
            );
        }
    }
}
