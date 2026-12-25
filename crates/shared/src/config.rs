//! Konfigurasi proses dari variabel lingkungan (BE §4).
//!
//! Setiap proses membaca bagiannya sendiri (`ApiConfig`, `WorkerConfig`, `MigratorConfig`). Semua masalah
//! dikumpulkan dalam satu [`ConfigError`] sehingga operator melihat seluruh variabel yang perlu
//! diperbaiki sekaligus. Pesan galat hanya menyebut nama variabel, tidak pernah nilainya.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

/// Nilai rahasia. `Debug` tidak pernah mencetak isinya (AGENT.md §8.4).
#[derive(Clone, PartialEq, Eq)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// Satu-satunya jalan membaca isi rahasia; jangan diteruskan ke log.
    pub fn expose(&self) -> &T {
        &self.0
    }
}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[disembunyikan]")
    }
}

/// Semua masalah konfigurasi yang ditemukan, satu per baris.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct ConfigError {
    pub problems: Vec<String>,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("konfigurasi tidak valid:")?;
        for problem in &self.problems {
            write!(f, "\n- {problem}")?;
        }
        Ok(())
    }
}

/// `EZCBT_ENV`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Development,
    Staging,
    Production,
}

impl FromStr for Environment {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "development" => Ok(Self::Development),
            "staging" => Ok(Self::Staging),
            "production" => Ok(Self::Production),
            _ => Err(()),
        }
    }
}

/// Bagian yang dipakai setiap proses yang menjalankan observability.
#[derive(Debug, Clone)]
pub struct CommonConfig {
    pub env: Environment,
    /// `RUST_LOG`, bawaan `info` (Q-014).
    pub log_filter: String,
    /// `OTEL_EXPORTER_OTLP_ENDPOINT`; `None` = trace tidak diekspor.
    pub otlp_endpoint: Option<String>,
    /// `METRICS_LISTEN_ADDR`, bawaan `127.0.0.1:9464` (Q-012).
    pub metrics_listen_addr: SocketAddr,
}

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    /// `DATABASE_URL`: role `ezcbt_app` lewat PgBouncer.
    pub url: Secret<String>,
    /// `DATABASE_PLATFORM_URL`: role `ezcbt_platform`.
    pub platform_url: Secret<String>,
    pub max_connections: u32,
    pub min_connections: u32,
}

#[derive(Debug, Clone)]
pub struct S3Config {
    pub endpoint: String,
    pub bucket: String,
    pub access_key: Secret<String>,
    pub secret_key: Secret<String>,
    pub region: String,
}

impl S3Config {
    fn read(r: &mut Reader) -> Self {
        Self {
            endpoint: r.required("S3_ENDPOINT"),
            bucket: r.required("S3_BUCKET"),
            access_key: r.secret("S3_ACCESS_KEY"),
            secret_key: r.secret("S3_SECRET_KEY"),
            region: r.required("S3_REGION"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct JwtConfig {
    pub access_secret: Secret<String>,
    pub refresh_secret: Secret<String>,
    pub access_ttl_secs: u64,
    pub refresh_ttl_secs: u64,
}

/// Parameter argon2id dan batas verifikasi bersamaan (BE §8.2, Q-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordHashConfig {
    /// `PASSWORD_HASH_MEMORY_KIB`, bawaan `19456` (baseline OWASP).
    pub memory_kib: u32,
    /// `PASSWORD_HASH_ITERATIONS`, bawaan `2`.
    pub iterations: u32,
    /// `PASSWORD_HASH_PARALLELISM`, bawaan `1`.
    pub parallelism: u32,
    /// `PASSWORD_HASH_MAX_CONCURRENT`, bawaan jumlah CPU.
    pub max_concurrent: usize,
}

impl PasswordHashConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(std::env::vars())
    }

    pub fn from_vars(
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut r = Reader::new(vars);
        let config = Self::read(&mut r);
        r.finish(config)
    }

    fn read(r: &mut Reader) -> Self {
        let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        Self {
            memory_kib: r.positive("PASSWORD_HASH_MEMORY_KIB", 19_456),
            iterations: r.positive("PASSWORD_HASH_ITERATIONS", 2),
            parallelism: r.positive("PASSWORD_HASH_PARALLELISM", 1),
            max_concurrent: r.positive("PASSWORD_HASH_MAX_CONCURRENT", cpus),
        }
    }
}

/// Kunci induk enkripsi (BE §8.6, Q-024). Versi 0 khusus DEK tiruan (Q-023).
#[derive(Debug, Clone)]
pub struct KekConfig {
    /// `EZCBT_KEK_CURRENT_VERSION`, ≥ 1.
    pub current_version: u32,
    /// `EZCBT_KEK_CURRENT`.
    pub current: Secret<[u8; 32]>,
    /// `EZCBT_KEK_<versi>`: versi lama, hanya untuk membuka DEK yang belum dibungkus ulang.
    pub previous: BTreeMap<u32, Secret<[u8; 32]>>,
}

#[derive(Debug, Clone)]
pub struct PlatformConfig {
    pub base_domains: Vec<String>,
    pub primary_domain: String,
    /// `PLATFORM_CONSOLE_HOST`, wajib sejak F0-18 (Q-002, Q-026).
    pub console_host: String,
}

/// Kunci kuota AI platform (PRD 4.5); semuanya opsional.
#[derive(Debug, Clone, Default)]
pub struct AiPlatformKeys {
    pub gemini: Option<Secret<String>>,
    pub openai: Option<Secret<String>>,
    pub anthropic: Option<Secret<String>>,
}

/// Konfigurasi `ezcbt-api`.
#[derive(Debug, Clone)]
pub struct ApiConfig {
    pub common: CommonConfig,
    /// `API_LISTEN_ADDR`: REST dan WebSocket, bawaan `127.0.0.1:8080` (Q-034).
    pub listen_addr: SocketAddr,
    pub database: DatabaseConfig,
    /// `DRAGONFLY_URL`; bisa memuat password.
    pub dragonfly_url: Secret<String>,
    /// `DRAGONFLY_COMMAND_TIMEOUT_MS`: batas tunggu setiap perintah Dragonfly, bawaan `500`; lewat
    /// batas dianggap gagal dan request jatuh ke PostgreSQL (Q-035).
    pub dragonfly_command_timeout_ms: u64,
    pub s3: S3Config,
    pub jwt: JwtConfig,
    pub password_hash: PasswordHashConfig,
    pub kek: KekConfig,
    /// `MEDIA_URL_SECRET`: kunci HMAC URL media (BE §14).
    pub media_url_secret: Secret<String>,
    pub platform: PlatformConfig,
    pub ai_platform_keys: AiPlatformKeys,
    pub ws_outbound_queue: usize,
    pub tenant_host_cache_ttl_secs: u64,
}

/// Konfigurasi `ezcbt-migrator`.
#[derive(Debug, Clone)]
pub struct MigratorConfig {
    pub env: Environment,
    /// `DATABASE_MIGRATOR_URL`: role `ezcbt_migrator`, langsung tanpa PgBouncer (BE §5.6).
    pub database_url: Secret<String>,
    /// `DATABASE_URL`: role `ezcbt_app`, hanya untuk `seed-system-roles` (Q-057).
    pub app_database_url: Option<Secret<String>>,
}

/// Konfigurasi `ezcbt-migrator platform-user` (Q-103): koneksi `ezcbt_platform` dan parameter hash.
#[derive(Debug, Clone)]
pub struct PlatformUserConfig {
    /// `DATABASE_PLATFORM_URL`: role `ezcbt_platform`.
    pub database_url: Secret<String>,
    pub password_hash: PasswordHashConfig,
}

/// Konfigurasi `ezcbt-worker`. Hanya variabel yang dipakai job saat ini.
#[derive(Debug, Clone)]
pub struct WorkerConfig {
    pub common: CommonConfig,
    /// `DATABASE_WORKER_QUEUE_URL`: role `ezcbt_worker` lewat PgBouncer (BE §5.1).
    pub queue_url: Secret<String>,
    /// `DATABASE_URL`: role `ezcbt_app` untuk pekerjaan tenant (`assignment_expiry`, BE §5.1).
    pub app_url: Secret<String>,
    /// `DRAGONFLY_URL`: penerbitan `authz_changed` (BE §9.8).
    pub dragonfly_url: Secret<String>,
    /// `DRAGONFLY_COMMAND_TIMEOUT_MS`, bawaan `500` (Q-035).
    pub dragonfly_command_timeout_ms: u64,
    pub max_connections: u32,
    pub min_connections: u32,
    /// `WORKER_POLL_INTERVAL_MS`, bawaan `1000` (Q-048).
    pub poll_interval_ms: u64,
    /// `WORKER_BATCH_SIZE`: job yang berjalan bersamaan per proses, bawaan `10` (Q-048).
    pub batch_size: u32,
    /// `WORKER_LEASE_SECS`, bawaan `300` (Q-048).
    pub lease_secs: u64,
    /// Berkas import yang diunggah API (Q-115).
    pub s3: S3Config,
    /// Hash password akun siswa dan staf hasil import.
    pub password_hash: PasswordHashConfig,
    /// Enkripsi password Kartu Login dengan DEK tenant (BE §8.6).
    pub kek: KekConfig,
    /// `PHOTO_MAX_BYTES`: ukuran foto siswa terbesar setelah dekompresi, bawaan 2 MB (Q-121);
    /// paling besar 100 MB, batas `media_assets`.
    pub photo_max_bytes: u64,
    /// `JWT_ACCESS_TTL_SECS`, nilainya sama dengan `ezcbt-api`: lama penanda sesi yang dicabut saat
    /// import mengganti password (Q-143).
    pub access_ttl_secs: u64,
}

/// Bawaan `PHOTO_MAX_BYTES` (Q-121): 2 × 1024 × 1024 byte.
pub const DEFAULT_PHOTO_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Ukuran berkas media terbesar (PRD QB-06), juga batas atas `PHOTO_MAX_BYTES`.
const MAX_MEDIA_BYTES: u64 = 100 * 1024 * 1024;

impl ApiConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(std::env::vars())
    }

    pub fn from_vars(
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut r = Reader::new(vars);
        let common = CommonConfig::read(&mut r);
        let listen_addr = r
            .parse_raw("API_LISTEN_ADDR")
            .unwrap_or(SocketAddr::from(([127, 0, 0, 1], 8080)));
        let database = DatabaseConfig::read(&mut r);
        let dragonfly_url = r.secret("DRAGONFLY_URL");
        let dragonfly_command_timeout_ms = r.positive("DRAGONFLY_COMMAND_TIMEOUT_MS", 500);
        let s3 = S3Config::read(&mut r);
        let jwt = JwtConfig::read(&mut r);
        let password_hash = PasswordHashConfig::read(&mut r);
        let kek = KekConfig::read(&mut r);
        let media_url_secret = r.secret("MEDIA_URL_SECRET");
        if r.is_set("MEDIA_URL_SECRET") && media_url_secret.expose().len() < 32 {
            r.problem("MEDIA_URL_SECRET minimal 32 byte");
        }
        let platform = PlatformConfig::read(&mut r);
        let ai_platform_keys = AiPlatformKeys {
            gemini: r.optional("AI_PLATFORM_GEMINI_KEY").map(Secret),
            openai: r.optional("AI_PLATFORM_OPENAI_KEY").map(Secret),
            anthropic: r.optional("AI_PLATFORM_ANTHROPIC_KEY").map(Secret),
        };
        let ws_outbound_queue = r.positive("WS_OUTBOUND_QUEUE", 256);
        let tenant_host_cache_ttl_secs = r.positive("TENANT_HOST_CACHE_TTL_SECS", 300);
        r.finish(Self {
            common,
            listen_addr,
            database,
            dragonfly_url,
            dragonfly_command_timeout_ms,
            s3,
            jwt,
            password_hash,
            kek,
            media_url_secret,
            platform,
            ai_platform_keys,
            ws_outbound_queue,
            tenant_host_cache_ttl_secs,
        })
    }
}

impl MigratorConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(std::env::vars())
    }

    pub fn from_vars(
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut r = Reader::new(vars);
        let env = r.environment();
        let database_url = r.secret("DATABASE_MIGRATOR_URL");
        let app_database_url = r.optional("DATABASE_URL").map(Secret);
        r.finish(Self {
            env,
            database_url,
            app_database_url,
        })
    }
}

impl PlatformUserConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(std::env::vars())
    }

    pub fn from_vars(
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut r = Reader::new(vars);
        let database_url = r.secret("DATABASE_PLATFORM_URL");
        let password_hash = PasswordHashConfig::read(&mut r);
        r.finish(Self {
            database_url,
            password_hash,
        })
    }
}

impl WorkerConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(std::env::vars())
    }

    pub fn from_vars(
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut r = Reader::new(vars);
        let common = CommonConfig::read(&mut r);
        let queue_url = r.secret("DATABASE_WORKER_QUEUE_URL");
        let app_url = r.secret("DATABASE_URL");
        let dragonfly_url = r.secret("DRAGONFLY_URL");
        let dragonfly_command_timeout_ms = r.positive("DRAGONFLY_COMMAND_TIMEOUT_MS", 500);
        let max_connections = r.positive("DB_MAX_CONNECTIONS", 50);
        let min_connections = r.parse_raw("DB_MIN_CONNECTIONS").unwrap_or(5);
        if min_connections > max_connections {
            r.problem("DB_MIN_CONNECTIONS tidak boleh lebih besar dari DB_MAX_CONNECTIONS");
        }
        let poll_interval_ms = r.positive("WORKER_POLL_INTERVAL_MS", 1000);
        let batch_size = r.positive("WORKER_BATCH_SIZE", 10);
        let lease_secs = r.positive("WORKER_LEASE_SECS", 300);
        let s3 = S3Config::read(&mut r);
        let password_hash = PasswordHashConfig::read(&mut r);
        let kek = KekConfig::read(&mut r);
        let photo_max_bytes = r.positive("PHOTO_MAX_BYTES", DEFAULT_PHOTO_MAX_BYTES);
        if photo_max_bytes > MAX_MEDIA_BYTES {
            r.problem(format!(
                "PHOTO_MAX_BYTES tidak boleh lebih dari {MAX_MEDIA_BYTES}"
            ));
        }
        let access_ttl_secs = access_ttl_secs(&mut r);
        r.finish(Self {
            common,
            queue_url,
            app_url,
            dragonfly_url,
            dragonfly_command_timeout_ms,
            max_connections,
            min_connections,
            poll_interval_ms,
            batch_size,
            lease_secs,
            s3,
            password_hash,
            kek,
            photo_max_bytes,
            access_ttl_secs,
        })
    }
}

impl KekConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(std::env::vars())
    }

    pub fn from_vars(
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut r = Reader::new(vars);
        let kek = Self::read(&mut r);
        r.finish(kek)
    }

    fn read(r: &mut Reader) -> Self {
        const PREFIX: &str = "EZCBT_KEK_";
        let current_version = if r.is_set("EZCBT_KEK_CURRENT_VERSION") {
            match r.parse_raw::<u32>("EZCBT_KEK_CURRENT_VERSION") {
                Some(0) => {
                    r.problem("EZCBT_KEK_CURRENT_VERSION minimal 1 (versi 0 khusus DEK tiruan)");
                    0
                }
                Some(version) => version,
                None => 0,
            }
        } else {
            r.problem("EZCBT_KEK_CURRENT_VERSION wajib diisi");
            0
        };
        let current = r.key("EZCBT_KEK_CURRENT");

        let mut versions: Vec<(String, u32)> = r
            .vars
            .keys()
            .filter_map(|name| {
                let suffix = name.strip_prefix(PREFIX)?;
                (!suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| (name.clone(), suffix.parse::<u32>().unwrap_or(0)))
            })
            .collect();
        versions.sort();
        let mut previous = BTreeMap::new();
        for (name, version) in versions {
            if version == 0 {
                r.problem(format!("{name}: versi KEK harus bilangan bulat ≥ 1"));
            } else if version == current_version {
                r.problem(format!(
                    "{name}: versi sama dengan EZCBT_KEK_CURRENT_VERSION; KEK aktif hanya di EZCBT_KEK_CURRENT"
                ));
            } else {
                let key = r.key(&name);
                previous.insert(version, key);
            }
        }
        Self {
            current_version,
            current,
            previous,
        }
    }
}

impl CommonConfig {
    fn read(r: &mut Reader) -> Self {
        Self {
            env: r.environment(),
            log_filter: r.optional("RUST_LOG").unwrap_or_else(|| "info".to_owned()),
            otlp_endpoint: r.optional("OTEL_EXPORTER_OTLP_ENDPOINT"),
            metrics_listen_addr: r
                .parse_raw("METRICS_LISTEN_ADDR")
                .unwrap_or(SocketAddr::from(([127, 0, 0, 1], 9464))),
        }
    }
}

impl DatabaseConfig {
    fn read(r: &mut Reader) -> Self {
        let url = r.secret("DATABASE_URL");
        let platform_url = r.secret("DATABASE_PLATFORM_URL");
        let max_connections = r.positive("DB_MAX_CONNECTIONS", 50);
        let min_connections = r.parse_raw("DB_MIN_CONNECTIONS").unwrap_or(5);
        if min_connections > max_connections {
            r.problem("DB_MIN_CONNECTIONS tidak boleh lebih besar dari DB_MAX_CONNECTIONS");
        }
        Self {
            url,
            platform_url,
            max_connections,
            min_connections,
        }
    }
}

/// `JWT_ACCESS_TTL_SECS`, bawaan 12 jam (PRD AUTH-09); dibaca `ezcbt-api` dan `ezcbt-worker`.
fn access_ttl_secs(r: &mut Reader) -> u64 {
    r.positive("JWT_ACCESS_TTL_SECS", 43_200)
}

impl JwtConfig {
    fn read(r: &mut Reader) -> Self {
        let access_secret = r.secret("JWT_ACCESS_SECRET");
        let refresh_secret = r.secret("JWT_REFRESH_SECRET");
        // PRD 10.2: ≥ 32 karakter dan berbeda satu sama lain.
        for (name, value) in [
            ("JWT_ACCESS_SECRET", &access_secret),
            ("JWT_REFRESH_SECRET", &refresh_secret),
        ] {
            if r.is_set(name) && value.expose().chars().count() < 32 {
                r.problem(format!("{name} minimal 32 karakter"));
            }
        }
        if r.is_set("JWT_ACCESS_SECRET") && access_secret == refresh_secret {
            r.problem("JWT_ACCESS_SECRET dan JWT_REFRESH_SECRET harus berbeda");
        }
        Self {
            access_secret,
            refresh_secret,
            access_ttl_secs: access_ttl_secs(r),
            refresh_ttl_secs: r.positive("JWT_REFRESH_TTL_SECS", 604_800),
        }
    }
}

impl PlatformConfig {
    fn read(r: &mut Reader) -> Self {
        let base_domains: Vec<String> = r
            .optional("PLATFORM_BASE_DOMAINS")
            .unwrap_or_else(|| "goschool.id,ezyverse.id".to_owned())
            .split(',')
            .map(|d| d.trim().to_owned())
            .collect();
        if base_domains.iter().any(String::is_empty) {
            r.problem("PLATFORM_BASE_DOMAINS: daftar dipisah koma tanpa entri kosong");
        }
        Self {
            base_domains,
            primary_domain: r
                .optional("PLATFORM_PRIMARY_DOMAIN")
                .unwrap_or_else(|| "goschool.id".to_owned()),
            console_host: r.required("PLATFORM_CONSOLE_HOST"),
        }
    }
}

/// Pembaca variabel yang mengumpulkan masalah. Nilai kosong dianggap tidak diisi.
struct Reader {
    vars: HashMap<String, String>,
    problems: Vec<String>,
}

impl Reader {
    fn new(vars: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            vars: vars
                .into_iter()
                .filter(|(_, v)| !v.trim().is_empty())
                .collect(),
            problems: Vec::new(),
        }
    }

    fn problem(&mut self, message: impl Into<String>) {
        self.problems.push(message.into());
    }

    fn is_set(&self, name: &str) -> bool {
        self.vars.contains_key(name)
    }

    fn optional(&self, name: &str) -> Option<String> {
        self.vars.get(name).cloned()
    }

    fn required(&mut self, name: &str) -> String {
        self.optional(name).unwrap_or_else(|| {
            self.problem(format!("{name} wajib diisi"));
            String::new()
        })
    }

    fn secret(&mut self, name: &str) -> Secret<String> {
        Secret(self.required(name))
    }

    fn environment(&mut self) -> Environment {
        let value = self.required("EZCBT_ENV");
        if value.is_empty() {
            return Environment::Development;
        }
        value.parse().unwrap_or_else(|()| {
            self.problem("EZCBT_ENV harus development, staging, atau production");
            Environment::Development
        })
    }

    /// `None` bila tidak diisi atau formatnya salah (masalah dicatat).
    fn parse_raw<T: FromStr>(&mut self, name: &str) -> Option<T> {
        let raw = self.vars.get(name)?.trim().to_owned();
        let parsed = raw.parse().ok();
        if parsed.is_none() {
            self.problem(format!("{name}: format tidak valid"));
        }
        parsed
    }

    fn positive<T: FromStr + Default + PartialOrd>(&mut self, name: &str, default: T) -> T {
        match self.parse_raw::<T>(name) {
            Some(value) if value <= T::default() => {
                self.problem(format!("{name} harus lebih besar dari 0"));
                default
            }
            Some(value) => value,
            None => default,
        }
    }

    /// Kunci 32 byte dalam base64 standar (ADR-0004).
    fn key(&mut self, name: &str) -> Secret<[u8; 32]> {
        let raw = self.required(name);
        if raw.is_empty() {
            return Secret([0; 32]);
        }
        match BASE64
            .decode(raw.trim())
            .ok()
            .and_then(|b| <[u8; 32]>::try_from(b).ok())
        {
            Some(key) => Secret(key),
            None => {
                self.problem(format!("{name} harus 32 byte dalam base64 standar"));
                Secret([0; 32])
            }
        }
    }

    fn finish<T>(self, value: T) -> Result<T, ConfigError> {
        if self.problems.is_empty() {
            Ok(value)
        } else {
            Err(ConfigError {
                problems: self.problems,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEK_A: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
    const KEK_B: &str = "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8=";

    fn api_vars() -> Vec<(String, String)> {
        [
            ("EZCBT_ENV", "development"),
            ("DATABASE_URL", "postgres://ezcbt_app:rahasia-db@db/ezcbt"),
            (
                "DATABASE_PLATFORM_URL",
                "postgres://ezcbt_platform:rahasia-db@db/ezcbt",
            ),
            ("DRAGONFLY_URL", "redis://df:6379"),
            ("S3_ENDPOINT", "http://s3:3900"),
            ("S3_BUCKET", "ezcbt"),
            ("S3_ACCESS_KEY", "GKkunci"),
            ("S3_SECRET_KEY", "rahasia-s3"),
            ("S3_REGION", "garage"),
            ("JWT_ACCESS_SECRET", "rahasia-akses-0123456789abcdefghij"),
            ("JWT_REFRESH_SECRET", "rahasia-segar-0123456789abcdefghij"),
            ("EZCBT_KEK_CURRENT", KEK_A),
            ("EZCBT_KEK_CURRENT_VERSION", "1"),
            ("MEDIA_URL_SECRET", "rahasia-media-0123456789abcdefghij"),
            ("PLATFORM_CONSOLE_HOST", "admin.goschool.id"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
    }

    fn with(mut vars: Vec<(String, String)>, name: &str, value: &str) -> Vec<(String, String)> {
        vars.retain(|(k, _)| k != name);
        vars.push((name.to_owned(), value.to_owned()));
        vars
    }

    fn problems(vars: Vec<(String, String)>) -> Vec<String> {
        ApiConfig::from_vars(vars)
            .expect_err("harus gagal")
            .problems
    }

    #[test]
    fn semua_wajib_kosong_disebut_sekaligus() {
        let err = ApiConfig::from_vars([("DATABASE_URL".to_owned(), "  ".to_owned())])
            .expect_err("harus gagal");
        let text = err.to_string();
        for name in [
            "EZCBT_ENV",
            "DATABASE_URL",
            "DATABASE_PLATFORM_URL",
            "DRAGONFLY_URL",
            "S3_ENDPOINT",
            "S3_BUCKET",
            "S3_ACCESS_KEY",
            "S3_SECRET_KEY",
            "S3_REGION",
            "JWT_ACCESS_SECRET",
            "JWT_REFRESH_SECRET",
            "EZCBT_KEK_CURRENT_VERSION",
            "EZCBT_KEK_CURRENT",
            "MEDIA_URL_SECRET",
            "PLATFORM_CONSOLE_HOST",
        ] {
            assert!(
                text.contains(&format!("{name} wajib diisi")),
                "{name} tidak disebut:\n{text}"
            );
        }
        assert_eq!(err.problems.len(), 15, "{text}");
    }

    #[test]
    fn nilai_bawaan_terisi() {
        let c = ApiConfig::from_vars(api_vars()).expect("valid");
        assert_eq!(c.common.env, Environment::Development);
        assert_eq!(c.common.log_filter, "info");
        assert_eq!(c.common.otlp_endpoint, None);
        assert_eq!(c.common.metrics_listen_addr.to_string(), "127.0.0.1:9464");
        assert_eq!(c.listen_addr.to_string(), "127.0.0.1:8080");
        assert_eq!(
            (c.database.max_connections, c.database.min_connections),
            (50, 5)
        );
        assert_eq!(
            (c.jwt.access_ttl_secs, c.jwt.refresh_ttl_secs),
            (43_200, 604_800)
        );
        assert_eq!(c.platform.base_domains, ["goschool.id", "ezyverse.id"]);
        assert_eq!(c.platform.primary_domain, "goschool.id");
        assert_eq!(c.platform.console_host, "admin.goschool.id");
        assert_eq!(c.ws_outbound_queue, 256);
        assert_eq!(c.tenant_host_cache_ttl_secs, 300);
        assert_eq!(c.dragonfly_command_timeout_ms, 500);
        assert_eq!(
            (
                c.password_hash.memory_kib,
                c.password_hash.iterations,
                c.password_hash.parallelism
            ),
            (19_456, 2, 1)
        );
        assert!(c.password_hash.max_concurrent >= 1);
        assert_eq!(c.kek.current_version, 1);
        assert_eq!(c.kek.current.expose()[..4], [0, 1, 2, 3]);
        assert!(c.kek.previous.is_empty());
        assert!(c.ai_platform_keys.gemini.is_none());
    }

    #[test]
    fn nilai_diisi_menimpa_bawaan() {
        let vars = with(api_vars(), "DB_MAX_CONNECTIONS", "20");
        let vars = with(vars, "PLATFORM_BASE_DOMAINS", " goschool.id , contoh.id ");
        let vars = with(vars, "PLATFORM_CONSOLE_HOST", "konsol.contoh.id");
        let vars = with(vars, "METRICS_LISTEN_ADDR", "10.0.0.5:9464");
        let vars = with(vars, "API_LISTEN_ADDR", "0.0.0.0:9000");
        let vars = with(vars, "DRAGONFLY_COMMAND_TIMEOUT_MS", "250");
        let vars = with(vars, "PASSWORD_HASH_MEMORY_KIB", "65536");
        let vars = with(vars, "PASSWORD_HASH_MAX_CONCURRENT", "3");
        let vars = with(vars, "EZCBT_ENV", "production");
        let c = ApiConfig::from_vars(vars).expect("valid");
        assert_eq!(c.database.max_connections, 20);
        assert_eq!(c.platform.base_domains, ["goschool.id", "contoh.id"]);
        assert_eq!(c.platform.console_host, "konsol.contoh.id");
        assert_eq!(c.common.metrics_listen_addr.to_string(), "10.0.0.5:9464");
        assert_eq!(c.listen_addr.to_string(), "0.0.0.0:9000");
        assert_eq!(c.dragonfly_command_timeout_ms, 250);
        assert_eq!(c.password_hash.memory_kib, 65_536);
        assert_eq!(c.password_hash.max_concurrent, 3);
        assert_eq!(c.common.env, Environment::Production);
    }

    #[test]
    fn nilai_tidak_valid_ditolak() {
        let cases = [
            ("EZCBT_ENV", "prod", "EZCBT_ENV harus development"),
            (
                "DB_MAX_CONNECTIONS",
                "lima",
                "DB_MAX_CONNECTIONS: format tidak valid",
            ),
            (
                "DB_MAX_CONNECTIONS",
                "0",
                "DB_MAX_CONNECTIONS harus lebih besar dari 0",
            ),
            (
                "DB_MIN_CONNECTIONS",
                "60",
                "DB_MIN_CONNECTIONS tidak boleh lebih besar",
            ),
            (
                "METRICS_LISTEN_ADDR",
                "localhost",
                "METRICS_LISTEN_ADDR: format tidak valid",
            ),
            (
                "API_LISTEN_ADDR",
                "localhost:8080",
                "API_LISTEN_ADDR: format tidak valid",
            ),
            (
                "DRAGONFLY_COMMAND_TIMEOUT_MS",
                "0",
                "DRAGONFLY_COMMAND_TIMEOUT_MS harus lebih besar dari 0",
            ),
            (
                "PASSWORD_HASH_ITERATIONS",
                "0",
                "PASSWORD_HASH_ITERATIONS harus lebih besar dari 0",
            ),
            (
                "PASSWORD_HASH_MAX_CONCURRENT",
                "banyak",
                "PASSWORD_HASH_MAX_CONCURRENT: format tidak valid",
            ),
            (
                "JWT_ACCESS_SECRET",
                "pendek",
                "JWT_ACCESS_SECRET minimal 32 karakter",
            ),
            (
                "MEDIA_URL_SECRET",
                "pendek",
                "MEDIA_URL_SECRET minimal 32 byte",
            ),
            (
                "PLATFORM_BASE_DOMAINS",
                "goschool.id,,x.id",
                "PLATFORM_BASE_DOMAINS",
            ),
            (
                "EZCBT_KEK_CURRENT",
                "bukan base64!",
                "EZCBT_KEK_CURRENT harus 32 byte",
            ),
            (
                "EZCBT_KEK_CURRENT",
                "AAEC",
                "EZCBT_KEK_CURRENT harus 32 byte",
            ),
            (
                "EZCBT_KEK_CURRENT_VERSION",
                "0",
                "EZCBT_KEK_CURRENT_VERSION minimal 1",
            ),
            (
                "EZCBT_KEK_CURRENT_VERSION",
                "-1",
                "EZCBT_KEK_CURRENT_VERSION: format tidak valid",
            ),
        ];
        for (name, value, expected) in cases {
            let found = problems(with(api_vars(), name, value));
            assert!(
                found.iter().any(|p| p.contains(expected)),
                "{name}={value}: diharapkan '{expected}', didapat {found:?}"
            );
        }
    }

    #[test]
    fn secret_jwt_harus_berbeda() {
        let same = "rahasia-sama-0123456789abcdefghijk";
        let vars = with(api_vars(), "JWT_ACCESS_SECRET", same);
        let found = problems(with(vars, "JWT_REFRESH_SECRET", same));
        assert_eq!(
            found,
            ["JWT_ACCESS_SECRET dan JWT_REFRESH_SECRET harus berbeda"]
        );
    }

    #[test]
    fn kek_versi_lama() {
        let vars = with(api_vars(), "EZCBT_KEK_CURRENT_VERSION", "3");
        let c = ApiConfig::from_vars(with(vars.clone(), "EZCBT_KEK_2", KEK_B)).expect("valid");
        assert_eq!(c.kek.previous.keys().copied().collect::<Vec<_>>(), [2]);
        assert_eq!(c.kek.previous[&2].expose()[0], 0x20);

        let found = problems(with(vars.clone(), "EZCBT_KEK_3", KEK_B));
        assert!(found[0].starts_with("EZCBT_KEK_3: versi sama"), "{found:?}");
        let found = problems(with(vars.clone(), "EZCBT_KEK_0", KEK_B));
        assert!(found[0].starts_with("EZCBT_KEK_0: versi KEK"), "{found:?}");
        let found = problems(with(vars, "EZCBT_KEK_2", "AAEC"));
        assert_eq!(found, ["EZCBT_KEK_2 harus 32 byte dalam base64 standar"]);
    }

    #[test]
    fn galat_dan_debug_tidak_memuat_nilai_rahasia() {
        let c = ApiConfig::from_vars(api_vars()).expect("valid");
        let debug = format!("{c:?}");
        for secret in ["rahasia", KEK_A, "GKkunci"] {
            assert!(!debug.contains(secret), "Debug memuat {secret}");
        }

        let vars = with(api_vars(), "JWT_ACCESS_SECRET", "rahasia-pendek");
        let vars = with(vars, "EZCBT_KEK_CURRENT", "rahasia-bukan-kunci");
        let text = ApiConfig::from_vars(vars)
            .expect_err("harus gagal")
            .to_string();
        assert!(!text.contains("rahasia"), "{text}");
    }

    #[test]
    fn worker_wajib_env_dan_url_antrean_dengan_bawaan_q048() {
        let err = WorkerConfig::from_vars([]).expect_err("harus gagal");
        assert_eq!(
            err.problems,
            [
                "EZCBT_ENV wajib diisi",
                "DATABASE_WORKER_QUEUE_URL wajib diisi",
                "DATABASE_URL wajib diisi",
                "DRAGONFLY_URL wajib diisi",
                "S3_ENDPOINT wajib diisi",
                "S3_BUCKET wajib diisi",
                "S3_ACCESS_KEY wajib diisi",
                "S3_SECRET_KEY wajib diisi",
                "S3_REGION wajib diisi",
                "EZCBT_KEK_CURRENT_VERSION wajib diisi",
                "EZCBT_KEK_CURRENT wajib diisi"
            ]
        );
        let vars = || {
            vec![
                ("EZCBT_ENV".to_owned(), "development".to_owned()),
                (
                    "DATABASE_WORKER_QUEUE_URL".to_owned(),
                    "postgres://ezcbt_worker:rahasia-db@db/ezcbt".to_owned(),
                ),
                (
                    "DATABASE_URL".to_owned(),
                    "postgres://ezcbt_app:rahasia-app@db/ezcbt".to_owned(),
                ),
                (
                    "DRAGONFLY_URL".to_owned(),
                    "redis://:rahasia-df@df:6379".to_owned(),
                ),
                ("S3_ENDPOINT".to_owned(), "http://s3:3900".to_owned()),
                ("S3_BUCKET".to_owned(), "ezcbt".to_owned()),
                ("S3_ACCESS_KEY".to_owned(), "GKkunci".to_owned()),
                ("S3_SECRET_KEY".to_owned(), "rahasia-s3".to_owned()),
                ("S3_REGION".to_owned(), "garage".to_owned()),
                ("EZCBT_KEK_CURRENT".to_owned(), KEK_A.to_owned()),
                ("EZCBT_KEK_CURRENT_VERSION".to_owned(), "1".to_owned()),
            ]
        };
        let c = WorkerConfig::from_vars(vars()).expect("valid");
        assert_eq!(c.dragonfly_command_timeout_ms, 500);
        assert_eq!(c.poll_interval_ms, 1000);
        assert_eq!(c.batch_size, 10);
        assert_eq!(c.lease_secs, 300);
        assert_eq!((c.max_connections, c.min_connections), (50, 5));
        assert_eq!(c.s3.bucket, "ezcbt");
        assert_eq!(c.password_hash.memory_kib, 19_456);
        assert_eq!(c.photo_max_bytes, 2 * 1024 * 1024);
        assert_eq!(c.access_ttl_secs, 43_200);
        for secret in [
            "rahasia-db",
            "rahasia-app",
            "rahasia-df",
            "rahasia-s3",
            KEK_A,
        ] {
            assert!(!format!("{c:?}").contains(secret), "{secret}");
        }

        let c = WorkerConfig::from_vars(with(
            with(
                with(vars(), "WORKER_POLL_INTERVAL_MS", "250"),
                "WORKER_BATCH_SIZE",
                "3",
            ),
            "WORKER_LEASE_SECS",
            "60",
        ))
        .expect("valid");
        assert_eq!(
            (c.poll_interval_ms, c.batch_size, c.lease_secs),
            (250, 3, 60)
        );

        let c = WorkerConfig::from_vars(with(vars(), "PHOTO_MAX_BYTES", "1048576")).expect("valid");
        assert_eq!(c.photo_max_bytes, 1_048_576);
        let err = WorkerConfig::from_vars(with(vars(), "PHOTO_MAX_BYTES", "104857601"))
            .expect_err("di atas batas media");
        assert!(err.to_string().contains("PHOTO_MAX_BYTES"), "{err}");

        for name in [
            "WORKER_POLL_INTERVAL_MS",
            "WORKER_BATCH_SIZE",
            "WORKER_LEASE_SECS",
            "PHOTO_MAX_BYTES",
            "JWT_ACCESS_TTL_SECS",
        ] {
            let err = WorkerConfig::from_vars(with(vars(), name, "0")).expect_err("nol ditolak");
            assert!(err.to_string().contains(name), "{name}: {err}");
        }
    }

    #[test]
    fn platform_user_butuh_url_platform() {
        let err = PlatformUserConfig::from_vars([]).expect_err("harus gagal");
        assert_eq!(err.problems, ["DATABASE_PLATFORM_URL wajib diisi"]);
        let c = PlatformUserConfig::from_vars([(
            "DATABASE_PLATFORM_URL".to_owned(),
            "postgres://p@db/ezcbt".to_owned(),
        )])
        .expect("valid");
        assert_eq!(c.database_url.expose(), "postgres://p@db/ezcbt");
        assert_eq!(c.password_hash.memory_kib, 19_456);
    }

    #[test]
    fn migrator_hanya_butuh_env_dan_url() {
        let err = MigratorConfig::from_vars([]).expect_err("harus gagal");
        assert_eq!(
            err.problems,
            ["EZCBT_ENV wajib diisi", "DATABASE_MIGRATOR_URL wajib diisi"]
        );
        let c = MigratorConfig::from_vars([
            ("EZCBT_ENV".to_owned(), "staging".to_owned()),
            (
                "DATABASE_MIGRATOR_URL".to_owned(),
                "postgres://m@db/ezcbt".to_owned(),
            ),
        ])
        .expect("valid");
        assert_eq!(c.env, Environment::Staging);
        assert!(c.app_database_url.is_none());
        let c = MigratorConfig::from_vars([
            ("EZCBT_ENV".to_owned(), "staging".to_owned()),
            (
                "DATABASE_MIGRATOR_URL".to_owned(),
                "postgres://m@db/ezcbt".to_owned(),
            ),
            (
                "DATABASE_URL".to_owned(),
                "postgres://a@db/ezcbt".to_owned(),
            ),
        ])
        .expect("valid");
        assert_eq!(
            c.app_database_url.as_ref().map(|u| u.expose().as_str()),
            Some("postgres://a@db/ezcbt")
        );
    }
}
