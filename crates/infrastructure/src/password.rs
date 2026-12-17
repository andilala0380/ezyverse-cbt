//! Hash password (BE §8.2): argon2id, dan verifikasi bcrypt asal v1.6.
//!
//! Setiap hash/verifikasi berjalan di `spawn_blocking` di bawah semaphore per proses
//! (`PASSWORD_HASH_MAX_CONCURRENT`), agar lonjakan login (PRD 10.1) tidak menahan runtime async dan
//! memori argon2 tidak melebihi `memori × batas`.

use std::sync::Arc;

use application::ports::platform::{Passwords, PlatformPortError};
use argon2::{Algorithm, Argon2, Params, PasswordHasher as _, PasswordVerifier as _, Version};
use shared::config::PasswordHashConfig;
use tokio::sync::Semaphore;

#[derive(Debug, thiserror::Error)]
pub enum PasswordError {
    #[error("parameter argon2 tidak valid: {0}")]
    Params(argon2::Error),
    #[error("hash password gagal: {0}")]
    Hash(argon2::password_hash::Error),
    #[error("tugas hash password berhenti: {0}")]
    Task(#[from] tokio::task::JoinError),
    #[error("semaphore hash password ditutup")]
    Closed,
}

/// Hasil verifikasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
    Mismatch,
    Match,
    /// Cocok dengan hash bcrypt; simpan hash argon2id pengganti ini.
    MatchRehashed(String),
}

#[derive(Clone)]
pub struct PasswordHasher {
    argon2: Argon2<'static>,
    permits: Arc<Semaphore>,
    /// Hash pembanding untuk username yang tidak ada, agar waktu respons tidak membedakannya.
    decoy: Arc<str>,
}

impl PasswordHasher {
    /// Membuat hash pembanding sekali saat startup.
    pub async fn new(config: &PasswordHashConfig) -> Result<Self, PasswordError> {
        let params = Params::new(
            config.memory_kib,
            config.iterations,
            config.parallelism,
            None,
        )
        .map_err(PasswordError::Params)?;
        let mut hasher = Self {
            argon2: Argon2::new(Algorithm::Argon2id, Version::V0x13, params),
            permits: Arc::new(Semaphore::new(config.max_concurrent)),
            decoy: Arc::from(""),
        };
        let decoy = hasher.hash(uuid::Uuid::new_v4().to_string()).await?;
        hasher.decoy = Arc::from(decoy);
        Ok(hasher)
    }

    /// Hash argon2id baru (string PHC).
    pub async fn hash(&self, password: String) -> Result<String, PasswordError> {
        let argon2 = self.argon2.clone();
        self.blocking(move || {
            argon2
                .hash_password(password.as_bytes())
                .map(|hash| hash.to_string())
                .map_err(PasswordError::Hash)
        })
        .await?
    }

    /// Mencocokkan `password` dengan `stored`. `None` (akun tidak ada atau tanpa password) tetap
    /// menjalankan satu verifikasi argon2id lalu menjawab [`Verification::Mismatch`].
    pub async fn verify(
        &self,
        password: String,
        stored: Option<String>,
    ) -> Result<Verification, PasswordError> {
        let argon2 = self.argon2.clone();
        let decoy = Arc::clone(&self.decoy);
        self.blocking(move || {
            let Some(stored) = stored else {
                let _ = argon2.verify_password(password.as_bytes(), &*decoy);
                return Ok(Verification::Mismatch);
            };
            if is_bcrypt(&stored) {
                if !bcrypt::verify(password.as_bytes(), &stored).unwrap_or(false) {
                    return Ok(Verification::Mismatch);
                }
                let rehashed = argon2
                    .hash_password(password.as_bytes())
                    .map_err(PasswordError::Hash)?;
                return Ok(Verification::MatchRehashed(rehashed.to_string()));
            }
            Ok(
                match argon2.verify_password(password.as_bytes(), stored.as_str()) {
                    Ok(()) => Verification::Match,
                    Err(_) => Verification::Mismatch,
                },
            )
        })
        .await?
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, PasswordError> {
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| PasswordError::Closed)?;
        Ok(tokio::task::spawn_blocking(work).await?)
    }
}

/// Huruf password acak: tanpa karakter yang mudah tertukar (`0`/`O`, `1`/`l`/`I`).
const GENERATED_ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Panjang password acak: ±115 bit dari 56 huruf.
const GENERATED_LEN: usize = 20;

impl Passwords for PasswordHasher {
    /// Password admin pertama tenant baru (Q-102), dari sumber acak sistem operasi.
    fn generate(&self) -> String {
        let alphabet_len = GENERATED_ALPHABET.len();
        // Penolakan nilai di atas kelipatan terbesar agar setiap huruf sama peluangnya.
        let limit = 256 - 256 % alphabet_len;
        let mut out = String::with_capacity(GENERATED_LEN);
        while out.len() < GENERATED_LEN {
            let byte = usize::from(rand::random::<u8>());
            if byte < limit
                && let Some(&letter) = GENERATED_ALPHABET.get(byte % alphabet_len)
            {
                out.push(char::from(letter));
            }
        }
        out
    }

    async fn hash(&self, password: String) -> Result<String, PlatformPortError> {
        PasswordHasher::hash(self, password)
            .await
            .map_err(PlatformPortError::new)
    }
}

/// Hash bcrypt v1.6: `$2a$`, `$2b$`, atau `$2y$`.
fn is_bcrypt(stored: &str) -> bool {
    ["$2a$", "$2b$", "$2y$"]
        .iter()
        .any(|prefix| stored.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parameter kecil agar tes cepat; nilai produksi dari konfigurasi.
    async fn hasher() -> PasswordHasher {
        PasswordHasher::new(&PasswordHashConfig {
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
            max_concurrent: 2,
        })
        .await
        .expect("hasher")
    }

    #[tokio::test]
    async fn argon2id_cocok_dan_tidak_cocok() {
        let hasher = hasher().await;
        let stored = hasher.hash("rahasia-uji".into()).await.expect("hash");
        assert!(
            stored.starts_with("$argon2id$v=19$m=64,t=1,p=1$"),
            "{stored}"
        );
        assert_eq!(
            hasher
                .verify("rahasia-uji".into(), Some(stored.clone()))
                .await
                .expect("verify"),
            Verification::Match
        );
        assert_eq!(
            hasher
                .verify("salah".into(), Some(stored))
                .await
                .expect("verify"),
            Verification::Mismatch
        );
    }

    #[tokio::test]
    async fn bcrypt_v16_cocok_lalu_dihash_ulang_ke_argon2id() {
        let hasher = hasher().await;
        // Hash bcrypt sintetis berbiaya rendah, berawalan $2y$ seperti keluaran PHP v1.6.
        let bcrypt = bcrypt::hash_with_salt("rahasia-uji", 4, *b"garam-sintetis-1")
            .expect("bcrypt")
            .format_for_version(bcrypt::Version::TwoY);
        let Verification::MatchRehashed(new) = hasher
            .verify("rahasia-uji".into(), Some(bcrypt.clone()))
            .await
            .expect("verify")
        else {
            panic!("bcrypt yang cocok harus dihash ulang");
        };
        assert!(new.starts_with("$argon2id$"));
        assert_eq!(
            hasher
                .verify("rahasia-uji".into(), Some(new))
                .await
                .expect("verify"),
            Verification::Match
        );
        assert_eq!(
            hasher
                .verify("salah".into(), Some(bcrypt))
                .await
                .expect("verify"),
            Verification::Mismatch
        );
    }

    #[tokio::test]
    async fn akun_tanpa_hash_atau_hash_rusak_tidak_cocok() {
        let hasher = hasher().await;
        for stored in [None, Some("bukan-hash".to_owned())] {
            assert_eq!(
                hasher
                    .verify("apa-saja".into(), stored)
                    .await
                    .expect("verify"),
                Verification::Mismatch
            );
        }
    }
}
