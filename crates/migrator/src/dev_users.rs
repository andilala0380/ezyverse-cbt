//! `ezcbt-migrator dev-password-hash` (F0-24): hash argon2id untuk akun sintetis E2E di DB dev
//! (`dev/e2e/users.sql`). Password diambil dari `DEV_USER_PASSWORD` yang dibuat acak oleh
//! `dev/up.sh`, sehingga tidak ada password di repositori. Hanya untuk `EZCBT_ENV=development`.

use infrastructure::password::{PasswordError, PasswordHasher};
use shared::config::{Environment, PasswordHashConfig};

#[derive(Debug, thiserror::Error)]
pub enum DevUsersError {
    #[error("dev-password-hash hanya boleh dijalankan dengan EZCBT_ENV=development")]
    NotDevelopment,
    #[error("DEV_USER_PASSWORD wajib diisi (jalankan make dev-up)")]
    MissingPassword,
    #[error(transparent)]
    Hash(#[from] PasswordError),
}

/// Hash PHC argon2id untuk `password` dengan parameter `config`.
pub async fn dev_password_hash(
    env: Environment,
    password: Option<String>,
    config: &PasswordHashConfig,
) -> Result<String, DevUsersError> {
    if env != Environment::Development {
        return Err(DevUsersError::NotDevelopment);
    }
    let password = password
        .filter(|p| !p.is_empty())
        .ok_or(DevUsersError::MissingPassword)?;
    Ok(PasswordHasher::new(config).await?.hash(password).await?)
}
