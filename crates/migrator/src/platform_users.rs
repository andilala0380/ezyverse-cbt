//! `ezcbt-migrator platform-user` (Q-103): mengelola pengguna platform lewat role
//! `ezcbt_platform`. Password pengguna baru dibaca dari stdin, tidak pernah dari argumen atau
//! variabel lingkungan. Setiap perubahan dicatat di `platform_audit_logs` dengan aktor sistem.

use application::platform::PlatformUsers;
use application::ports::platform::ChangeUserOutcome;
use domain::platform::PlatformRole;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::PgPlatformUsers;
use shared::error::AppError;
use sqlx::PgPool;

pub const USAGE: &str = "penggunaan: ezcbt-migrator platform-user add <username> <peran> \
     | set-role <username> <peran> | deactivate <username> \
     (peran: super_admin_platform, support_platform; password add dibaca dari stdin)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Add {
        username: String,
        role: PlatformRole,
    },
    SetRole {
        username: String,
        role: PlatformRole,
    },
    Deactivate {
        username: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum PlatformUserError {
    #[error("{USAGE}")]
    Usage,
    #[error("peran tidak dikenal: {0} (pilihan: super_admin_platform, support_platform)")]
    UnknownRole(String),
    #[error("password tidak boleh kosong (dibaca dari stdin)")]
    MissingPassword,
    #[error("ditolak: {0}")]
    Rejected(String),
    #[error("galat internal")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Argumen setelah `platform-user`.
pub fn parse(args: &[String]) -> Result<Command, PlatformUserError> {
    let role = |value: &str| {
        PlatformRole::parse(value).map_err(|_| PlatformUserError::UnknownRole(value.to_owned()))
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["add", username, peran] => Ok(Command::Add {
            username: (*username).to_owned(),
            role: role(peran)?,
        }),
        ["set-role", username, peran] => Ok(Command::SetRole {
            username: (*username).to_owned(),
            role: role(peran)?,
        }),
        ["deactivate", username] => Ok(Command::Deactivate {
            username: (*username).to_owned(),
        }),
        _ => Err(PlatformUserError::Usage),
    }
}

/// Password dari isi stdin: hanya akhir baris terakhir yang dibuang.
pub fn password_from_stdin(input: &str) -> Result<String, PlatformUserError> {
    let password = input.strip_suffix('\n').unwrap_or(input);
    let password = password.strip_suffix('\r').unwrap_or(password);
    if password.is_empty() {
        return Err(PlatformUserError::MissingPassword);
    }
    Ok(password.to_owned())
}

/// Menjalankan `command`; `password` hanya dibaca untuk `add`. Mengembalikan ringkasan untuk
/// stdout (tanpa password).
pub async fn run(
    pool: PgPool,
    hasher: PasswordHasher,
    command: Command,
    password: impl FnOnce() -> Result<String, PlatformUserError>,
) -> Result<String, PlatformUserError> {
    let users = PlatformUsers::new(PgPlatformUsers::new(pool), hasher);
    match command {
        Command::Add { username, role } => {
            let id = users
                .add(&username, password()?, role)
                .await
                .map_err(rejected)?;
            Ok(format!(
                "pengguna platform {} ditambah: {id} ({})",
                username.trim(),
                role.as_str()
            ))
        }
        Command::SetRole { username, role } => {
            let outcome = users.set_role(&username, role).await.map_err(rejected)?;
            Ok(summary(
                &username,
                outcome,
                &format!("peran {}", role.as_str()),
            ))
        }
        Command::Deactivate { username } => {
            let outcome = users.deactivate(&username).await.map_err(rejected)?;
            Ok(summary(&username, outcome, "nonaktif, sesi dicabut"))
        }
    }
}

fn summary(username: &str, outcome: ChangeUserOutcome, change: &str) -> String {
    match outcome {
        ChangeUserOutcome::Unchanged => format!("pengguna platform {username}: sudah {change}"),
        _ => format!("pengguna platform {username}: {change}"),
    }
}

fn rejected(error: AppError) -> PlatformUserError {
    match error {
        AppError::Validation { fields, .. } => PlatformUserError::Rejected(
            fields
                .iter()
                .map(|field| format!("{} {}", field.field, field.code))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        AppError::NotFound { .. } => {
            PlatformUserError::Rejected("pengguna platform tidak ditemukan".to_owned())
        }
        AppError::Conflict { code, details } => {
            PlatformUserError::Rejected(format!("{} {details}", code.code().as_str()))
        }
        AppError::Internal(source) => PlatformUserError::Internal(source),
        other => PlatformUserError::Rejected(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn argumen_dikenali() {
        assert_eq!(
            parse(&args(&["add", "ops1", "super_admin_platform"])).expect("add"),
            Command::Add {
                username: "ops1".to_owned(),
                role: PlatformRole::SuperAdmin
            }
        );
        assert_eq!(
            parse(&args(&["set-role", "ops1", "support_platform"])).expect("set-role"),
            Command::SetRole {
                username: "ops1".to_owned(),
                role: PlatformRole::Support
            }
        );
        assert_eq!(
            parse(&args(&["deactivate", "ops1"])).expect("deactivate"),
            Command::Deactivate {
                username: "ops1".to_owned()
            }
        );
        assert!(matches!(
            parse(&args(&["add", "ops1", "admin"])),
            Err(PlatformUserError::UnknownRole(_))
        ));
        for bad in [&["add", "ops1"][..], &["hapus", "ops1"], &[]] {
            assert!(matches!(parse(&args(bad)), Err(PlatformUserError::Usage)));
        }
    }

    #[test]
    fn password_stdin_tanpa_akhir_baris() {
        assert_eq!(password_from_stdin("rahasia\r\n").expect("crlf"), "rahasia");
        assert_eq!(password_from_stdin("rahasia\n").expect("lf"), "rahasia");
        assert_eq!(password_from_stdin(" spasi ").expect("utuh"), " spasi ");
        assert!(matches!(
            password_from_stdin("\n"),
            Err(PlatformUserError::MissingPassword)
        ));
    }
}
