//! Daftar field yang wajib diredaksi (BE §16), dipakai log JSON dan ekspor OTLP.
//! Field sensitif baru ditambahkan di sini (aturan keamanan dan privasi).

pub(crate) const REDACTED: &str = "[REDACTED]";

const SENSITIVE_FIELDS: [&str; 8] = [
    "password",
    "token",
    "secret",
    "authorization",
    "cookie",
    "card_password",
    "api_key",
    // isi jawaban siswa
    "value",
];

/// Nama field dicocokkan utuh, tanpa membedakan huruf besar-kecil.
pub(crate) fn is_sensitive(field: &str) -> bool {
    SENSITIVE_FIELDS
        .iter()
        .any(|sensitive| sensitive.eq_ignore_ascii_case(field))
}

#[cfg(test)]
mod tests {
    use super::is_sensitive;

    #[test]
    fn matches_whole_name_case_insensitively() {
        assert!(is_sensitive("password"));
        assert!(is_sensitive("Authorization"));
        assert!(is_sensitive("API_KEY"));
        assert!(!is_sensitive("username"));
        assert!(!is_sensitive("password_changed_at"));
    }
}
