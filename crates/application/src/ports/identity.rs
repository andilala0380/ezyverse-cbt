//! Port identitas dan sesi (BE §5.7, §8). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::time::Duration;

use domain::audit::LoginOutcome;
use domain::device::{DeviceRequest, DeviceRequestId, DeviceRequestKind};
use domain::exam::ExamId;
use domain::identity::{SessionId, UserId, UserRole, UserStatus};
use domain::participant::ParticipantId;
use domain::student::StudentId;
use domain::tenant::TenantId;

use crate::ports::audit::AuditEntry;

/// Galat adapter identitas; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter identitas")]
pub struct PortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl PortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Akun yang dibaca dari `users`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: UserId,
    pub username: String,
    pub role: UserRole,
    pub status: UserStatus,
}

/// Hash password yang tersimpan, untuk mengenali password yang diganti setelah dicocokkan. `Debug`
/// tidak menampilkan isinya.
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordStamp(String);

impl PasswordStamp {
    pub fn new(stored_hash: impl Into<String>) -> Self {
        Self(stored_hash.into())
    }
}

impl fmt::Debug for PasswordStamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PasswordStamp(..)")
    }
}

/// Hasil [`IdentityProvider::verify`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verified {
    /// Password cocok dengan hash itu, apa pun status akunnya.
    Account(Account, PasswordStamp),
    /// Username ada, password tidak cocok (dicatat di `login_logs`, Q-054).
    WrongPassword(UserId),
    /// Username tidak ada atau akun tanpa password.
    Unknown,
}

/// Penyedia identitas (BE §5.7). Implementasi GA satu-satunya: `LocalPasswordProvider`.
pub trait IdentityProvider: Send + Sync {
    /// Hash bcrypt asal v1.6 yang cocok di-rehash ke argon2id dalam transaksi yang sama. Waktu
    /// verifikasi tidak membedakan username yang ada dan yang tidak.
    fn verify(
        &self,
        tenant: TenantId,
        username: &str,
        password: &str,
    ) -> impl Future<Output = Result<Verified, PortError>> + Send;
}

/// Asal permintaan login (AUD-03): dicatat di `login_logs` dan audit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientInfo {
    /// Q-053.
    pub ip: Option<IpAddr>,
    /// Sudah dipotong [`domain::audit::USER_AGENT_MAX_CHARS`] karakter.
    pub user_agent: Option<String>,
}

/// Satu baris `login_logs` (AUD-03, Q-054). Tidak pernah memuat password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginRecord {
    pub user_id: UserId,
    /// Terisi hanya untuk [`LoginOutcome::Success`].
    pub session_id: Option<SessionId>,
    pub outcome: LoginOutcome,
    pub client: ClientInfo,
    pub device_id: Option<String>,
    pub device_label: Option<String>,
}

/// Login gagal di `login_logs`. Login berhasil dicatat [`SessionStore`] dalam transaksi pembuatan
/// sesi.
pub trait LoginLogs: Send + Sync {
    /// Upaya terbaik: kegagalan dicatat adapter, dan galat login aslinya tetap dikembalikan ke
    /// klien.
    fn record_failure(
        &self,
        tenant: TenantId,
        record: &LoginRecord,
    ) -> impl Future<Output = ()> + Send;
}

/// Penghitung kegagalan login per username (BE §8.5, Q-038).
pub trait LoginRateLimiter: Send + Sync {
    fn is_locked(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> impl Future<Output = Result<bool, PortError>> + Send;

    fn record_failure(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    fn clear(
        &self,
        tenant: TenantId,
        username: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// Sesi baru: ID dan hash refresh token sudah dibuat lapisan `api` (BE §8.3).
#[derive(Debug, Clone)]
pub struct NewSession {
    pub id: SessionId,
    pub user_id: UserId,
    pub refresh_hash: String,
    pub device_id: Option<String>,
    pub device_label: Option<String>,
    /// Umur refresh token, dihitung dari jam database.
    pub ttl: Duration,
    /// Untuk baris `login_logs` `success` yang ditulis bersama sesi (BE §8.1 langkah 7).
    pub client: ClientInfo,
    /// Entri `audit_logs` yang ditulis bersama sesi (login staf, AUD-02).
    pub audit: Option<AuditEntry>,
}

/// Keadaan sesi yang dikunci untuk diputuskan use case.
#[derive(Debug, Clone)]
pub struct SessionState {
    pub refresh_hash: String,
    /// `revoked_at` terisi.
    pub revoked: bool,
    /// `expires_at` sudah lewat.
    pub expired: bool,
    pub account: Account,
}

/// Perubahan yang diterapkan ke sesi yang dikunci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionUpdate {
    Keep,
    Revoke,
    Rotate { refresh_hash: String, ttl: Duration },
}

/// Keadaan perangkat siswa yang login, dibaca di bawah kunci baris penggunanya (BE §8.4,
/// ADR-0021).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoginDevices {
    /// Password yang berlaku saat ini. Berbeda dari yang dicocokkan → diganti di tengah login.
    pub password: Option<PasswordStamp>,
    /// Perangkat sesi terakhir, juga bila siswa sudah keluar akun. `None` bila belum ada sesi
    /// berperangkat atau staf sudah melepasnya (*Keluarkan sesi lama*).
    pub last: Option<LastDevice>,
    /// `None` bila akun tidak punya data siswa.
    pub student: Option<LoginStudent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastDevice {
    pub id: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginStudent {
    pub id: StudentId,
    pub name: String,
    pub class_name: String,
    /// Ujian yang sedang dikerjakan; bila tidak ada, ujian hari itu yang belum berakhir (Q-157).
    pub exam: Option<LoginExam>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginExam {
    pub id: ExamId,
    /// `None` bila siswa belum mulai.
    pub participant: Option<ParticipantId>,
    /// `berlangsung` atau `diblokir` dan masih menerima pengumpulan: perangkatnya terkunci.
    pub in_progress: bool,
    /// Permintaan terakhir siswa di ujian ini untuk perangkat yang sedang login.
    pub request: Option<DeviceRequest>,
}

/// Permintaan izin yang disimpan bersama penolakan login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDeviceRequest {
    pub exam: ExamId,
    pub student: StudentId,
    pub kind: DeviceRequestKind,
    pub device_id: String,
    pub device_label: Option<String>,
    pub previous_device_label: Option<String>,
    pub ip: Option<IpAddr>,
}

/// Keputusan langkah 5 login siswa, diterapkan dalam transaksi yang sama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionAdmission {
    /// Sesi dibuat dan sesi lain dicabut; izin `used` ditandai terpakai.
    Enter { used: Option<DeviceRequestId> },
    /// Tanpa sesi; permintaan izin disimpan bila ada.
    Refuse { request: Option<NewDeviceRequest> },
}

/// Perangkat sesi (`sessions.device_id`), untuk presence (BE §11.7).
pub trait SessionDevices: Send + Sync {
    /// `None` bila sesi tidak ada atau tanpa perangkat.
    fn device(
        &self,
        tenant: TenantId,
        session: SessionId,
    ) -> impl Future<Output = Result<Option<String>, PortError>> + Send;
}

/// `create` dan `create_exclusive` juga menulis baris `login_logs` `success` dan
/// [`NewSession::audit`] dalam transaksi yang sama dengan sesi.
pub trait SessionStore: Send + Sync {
    fn create(
        &self,
        tenant: TenantId,
        session: &NewSession,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    /// Mengunci sesi `id` (`FOR UPDATE`), memanggil `decide`, lalu menerapkan perubahannya dalam
    /// transaksi yang sama. `None` bila sesi tidak ada.
    fn update<T, F>(
        &self,
        tenant: TenantId,
        id: SessionId,
        decide: F,
    ) -> impl Future<Output = Result<Option<T>, PortError>> + Send
    where
        T: Send,
        F: FnOnce(&SessionState) -> (SessionUpdate, T) + Send;

    /// `true` bila sesi dicabut atau tidak ada.
    fn is_revoked(
        &self,
        tenant: TenantId,
        id: SessionId,
    ) -> impl Future<Output = Result<bool, PortError>> + Send;

    /// Sesi siswa (BE §8.4): mengunci baris pengguna `session.user_id`, membaca keadaan
    /// perangkatnya, menjalankan `admit`, lalu menerapkan [`SessionAdmission`] dalam satu
    /// transaksi. Kunci baris membuat keputusan, klaim Dragonfly, dan penulisan PostgreSQL
    /// berurutan sama di semua node, sehingga satu izin hanya dipakai sekali. `admit` gagal →
    /// transaksi dibatalkan. Mengembalikan ID sesi yang dicabut dan hasil `admit`.
    fn create_exclusive<T, E, F, Fut>(
        &self,
        tenant: TenantId,
        session: &NewSession,
        admit: F,
    ) -> impl Future<Output = Result<(Vec<SessionId>, T), E>> + Send
    where
        T: Send,
        E: From<PortError> + Send,
        F: FnOnce(LoginDevices) -> Fut + Send,
        Fut: Future<Output = Result<(SessionAdmission, T), E>> + Send;

    /// *Keluarkan sesi lama* (PRD AUTH-07): mengunci baris pengguna, mencabut semua sesi aktifnya,
    /// melepas perangkat ujiannya (ADR-0021), mencatat `audit`, lalu menjalankan `release` dalam
    /// transaksi yang sama. `None` bila pengguna tidak ada atau bukan siswa: tidak ada yang
    /// ditulis, dan `release` tidak dijalankan.
    fn revoke_student_sessions<E, F, Fut>(
        &self,
        tenant: TenantId,
        user: UserId,
        audit: Option<&AuditEntry>,
        release: F,
    ) -> impl Future<Output = Result<Option<Vec<SessionId>>, E>> + Send
    where
        E: From<PortError> + Send,
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = Result<(), E>> + Send;
}

/// Cara `SessionRegistry::claim` dipanggil (BE §8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimMode {
    Login,
    /// Izin pindah perangkat dari pengawas (PRD AUTH-04).
    ApprovedChange,
    /// Reset Login yang disetujui (PRD AUTH-05).
    ApprovedReset,
}

/// Hasil `SessionRegistry::claim`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claimed {
    Ok,
    /// Perangkat lain masih terhubung.
    AccountInUse,
}

/// Satu perangkat aktif per siswa di Dragonfly (BE §8.4): kunci `t:{tid}:session:{uid}` dan
/// `t:{tid}:presence:{uid}`. Setiap operasi atomik di semua node.
pub trait SessionRegistry: Send + Sync {
    /// Skrip `claim` BE §8.4: perangkat aktif = perangkat di kunci `session`, atau isi kunci
    /// `presence` bila kunci `session` tidak ada (ADR-0008). Kunci perangkat ujian diputuskan
    /// pemanggil dari [`LoginDevices`] (ADR-0021).
    fn claim(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
        device: &str,
        mode: ClaimMode,
    ) -> impl Future<Output = Result<Claimed, PortError>> + Send;

    /// Menghitung ulang TTL kunci `session` menjadi umur refresh token bila kunci itu milik sesi
    /// `session` (refresh, ADR-0008). Kunci yang tidak ada tidak dibuat. Upaya terbaik: kegagalan
    /// dicatat adapter.
    fn extend(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> impl Future<Output = ()> + Send;

    /// Menandai perangkat `device` terhubung selama `PRESENCE_TTL` (heartbeat, F0-19).
    fn touch_presence(
        &self,
        tenant: TenantId,
        user: UserId,
        device: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    /// `true` untuk penolakan `account_in_use` pertama pengguna itu dalam satu menit, agar
    /// percobaan berulang tidak membanjiri staf (Q-157). Upaya terbaik: `false` bila gagal.
    fn in_use_notice_due(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = bool> + Send;

    /// Menghapus kunci `session` dan `presence` pengguna.
    fn release(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<(), PortError>> + Send;

    /// Seperti `release`, tetapi hanya bila kunci `session` milik sesi `session` (logout).
    /// `presence` dihapus hanya bila berisi perangkat sesi itu. Upaya terbaik: kegagalan dicatat
    /// adapter; kunci yang tertinggal hanya membuat login perangkat lain menunggu `presence`
    /// kedaluwarsa.
    fn release_if(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> impl Future<Output = ()> + Send;
}

/// Kunci pencabutan `t:{tid}:revoked:{sid}` di Dragonfly (BE §8.3). Upaya terbaik.
pub trait RevocationCache: Send + Sync {
    /// Ditulis dengan TTL = sisa umur access token. Kegagalan dicatat adapter; `sessions.revoked_at`
    /// tetap menjadi sumber kebenaran saat cache tidak dapat dibaca.
    fn mark(
        &self,
        tenant: TenantId,
        id: SessionId,
        ttl: Duration,
    ) -> impl Future<Output = ()> + Send;

    /// `None` bila cache tidak dapat dibaca; pemanggil lalu memeriksa PostgreSQL.
    fn is_marked(
        &self,
        tenant: TenantId,
        id: SessionId,
    ) -> impl Future<Output = Option<bool>> + Send;

    /// Sesi yang digantikan masih boleh menyimpan jawaban selama `window` (Q-151, ADR-0016).
    fn allow_answers(
        &self,
        tenant: TenantId,
        id: SessionId,
        window: Duration,
    ) -> impl Future<Output = ()> + Send;

    /// `false` juga bila cache tidak dapat dibaca: tanpa kelonggaran.
    fn answers_allowed(&self, tenant: TenantId, id: SessionId)
    -> impl Future<Output = bool> + Send;
}
