//! Identitas pengguna sekolah dan aturan login (PRD AUTH-01, AUTH-02, BE §8).

use std::time::Duration;

id_type!(
    /// ID pengguna (`users.id`), klaim `sub` token.
    UserId
);
id_type!(
    /// ID sesi login (`sessions.id`), klaim `sid` token.
    SessionId
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IdentityError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

text_enum!(IdentityError;
    /// Peran akun (`users.role`, Q-037): kode peran sistem PRD 3.1.
    UserRole, "role", {
        AdminSekolah => "admin_sekolah",
        Operator => "operator",
        KoordinatorKurikulum => "koordinator_kurikulum",
        Guru => "guru",
        Proktor => "proktor",
        Pengawas => "pengawas",
        Siswa => "siswa",
    }
);

text_enum!(IdentityError;
    /// Status akun (`users.status`, Q-029).
    UserStatus, "status", {
        Active => "active",
        Inactive => "inactive",
        BlockedViolation => "blocked_violation",
    }
);

/// Kegagalan login per username sebelum akun terkunci (PRD AUTH-02, Q-038).
pub const LOGIN_MAX_FAILURES: u32 = 5;
/// Jendela hitung kegagalan, sejak kegagalan pertama (Q-038).
pub const LOGIN_FAILURE_WINDOW: Duration = Duration::from_secs(15 * 60);
/// Lama akun terkunci, sejak kegagalan ke-[`LOGIN_MAX_FAILURES`] (PRD AUTH-02, Q-038).
pub const LOGIN_LOCK: Duration = Duration::from_secs(15 * 60);
/// Umur kunci presence perangkat siswa; diperbarui heartbeat (BE §8.4, PRD 7.4).
pub const PRESENCE_TTL: Duration = Duration::from_secs(45);

/// Jarak antar pemeriksaan *Sudah Masuk* (BE §11.7, §12).
pub const PRESENCE_SWEEP_INTERVAL: Duration = Duration::from_secs(10);

/// Input berbentuk hash bcrypt atau argon2 ditolak sebagai password (BE §8.2, SEC-009), agar hash
/// yang bocor tidak dapat dipakai untuk login.
pub fn looks_like_password_hash(input: &str) -> bool {
    is_bcrypt(input) || is_argon2(input)
}

/// `$2a$`/`$2b$`/`$2x$`/`$2y$`, biaya 2 digit, lalu 53 karakter alfabet bcrypt.
fn is_bcrypt(input: &str) -> bool {
    let b = input.as_bytes();
    b.len() == 60
        && b[0] == b'$'
        && b[1] == b'2'
        && matches!(b[2], b'a' | b'b' | b'x' | b'y')
        && b[3] == b'$'
        && b[4].is_ascii_digit()
        && b[5].is_ascii_digit()
        && b[6] == b'$'
        && b[7..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'/'))
}

/// String PHC argon2: `$argon2id$`, `$argon2i$`, atau `$argon2d$` diikuti segmen lain.
fn is_argon2(input: &str) -> bool {
    ["$argon2id$", "$argon2i$", "$argon2d$"]
        .iter()
        .any(|prefix| {
            input
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.contains('$'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_dikenali_password_biasa_tidak() {
        for hash in [
            "$2y$10$abcdefghijklmnopqrstuuABCDEFGHIJKLMNOPQRSTUVWXYZ01234",
            "$2b$12$R9h/cIPz0gi.URNNX3kh2OPST9/PgBkqquzi.Ss7KIUgO2t0jWMUW",
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA",
            "$argon2i$v=19$m=4096,t=3,p=1$c2FsdA$aGFzaA",
        ] {
            assert!(looks_like_password_hash(hash), "{hash}");
        }
        for password in [
            "rahasia123",
            "$2y$10$pendek",
            "$argon2id$",
            "$argon2id",
            "",
            "$2b$12$R9h/cIPz0gi.URNNX3kh2OPST9/PgBkqquzi.Ss7KIUgO2t0jWMU!",
        ] {
            assert!(!looks_like_password_hash(password), "{password}");
        }
    }

    #[test]
    fn peran_dan_status_bolak_balik() {
        for role in ["admin_sekolah", "koordinator_kurikulum", "siswa"] {
            assert_eq!(UserRole::parse(role).map(|r| r.as_str()), Ok(role));
        }
        assert_eq!(
            UserStatus::parse("blocked_violation"),
            Ok(UserStatus::BlockedViolation)
        );
        assert!(UserRole::parse("admin").is_err());
    }
}
