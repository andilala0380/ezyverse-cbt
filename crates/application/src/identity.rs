//! Login, refresh, logout, dan pemeriksaan sesi (BE §8.1, §8.3, §8.5; PRD AUTH-01, 02, 09).
//!
//! Token tidak dibuat di sini: lapisan `api` menerbitkan token dan memberikan hash refresh token
//! kepada use case. Aktivasi peran dijalankan lapisan `api` sesudah sesi dibuat (F0-16).
//!
//! Langkah 5 siswa (BE §8.4; PRD AUTH-03..06; ADR-0021): selama ujiannya berjalan, siswa terkunci
//! ke perangkat sesi terakhirnya dan butuh izin pengawas untuk pindah. Di luar itu, login hanya
//! ditolak selama perangkat lain terhubung, dan siswa dapat meminta reset login.

use std::time::Duration;

use domain::audit::{Actor, AuditAction, LoginOutcome};
use domain::device::{DEVICE_LABEL_MAX_CHARS, DeviceEventKind, DeviceRequestKind, Permit, permit};
use domain::identity::{SessionId, UserId, UserRole, UserStatus, looks_like_password_hash};
use domain::notification::Notice;
use domain::tenant::TenantId;
use serde_json::{Value, json};
use shared::error::{AppError, DenyReason, FieldError, UnauthorizedCode};

use crate::ports::audit::AuditEntry;
use crate::ports::identity::{
    Account, ClaimMode, Claimed, ClientInfo, IdentityProvider, LoginDevices, LoginLogs,
    LoginRateLimiter, LoginRecord, NewDeviceRequest, NewSession, PasswordStamp, PortError,
    RevocationCache, SessionAdmission, SessionRegistry, SessionStore, SessionUpdate, Verified,
};
use crate::ports::notifications::{NewNotification, NotificationLog};
use crate::ports::realtime::{DeviceNotice, Event, EventPublisher};

impl From<PortError> for AppError {
    fn from(err: PortError) -> Self {
        AppError::internal(err)
    }
}

fn deny(reason: DenyReason) -> AppError {
    AppError::Forbidden {
        reason,
        details: Value::Null,
    }
}

fn unauthorized(code: UnauthorizedCode) -> AppError {
    AppError::Unauthorized { code }
}

fn required(fields: &[&str]) -> AppError {
    AppError::validation(
        fields
            .iter()
            .map(|field| FieldError {
                field: (*field).to_owned(),
                code: "required".to_owned(),
            })
            .collect(),
    )
}

/// Lama perangkat yang dikeluarkan masih boleh menyimpan jawaban (Q-151, ADR-0016): 3 detik kiriman
/// klien (PRD STU-06) ditambah waktu tempuh `force_logout` dan request.
pub const LAST_ANSWERS_WINDOW: Duration = Duration::from_secs(5);

/// Tindak lanjut sesi yang dicabut karena sesi lain (BE §8.3, §8.4; PRD AUTH-09): access token-nya
/// langsung ditolak lewat cache pencabutan, kecuali untuk menyimpan jawaban selama
/// [`LAST_ANSWERS_WINDOW`], dan perangkatnya menerima `force_logout`.
#[derive(Clone)]
pub struct RevocationNotice<R, P> {
    revocations: R,
    publisher: P,
    /// Umur penuh access token: batas atas sisa umur token sesi yang dicabut.
    access_ttl: Duration,
}

impl<R: RevocationCache, P: EventPublisher> RevocationNotice<R, P> {
    pub fn new(revocations: R, publisher: P, access_ttl: Duration) -> Self {
        Self {
            revocations,
            publisher,
            access_ttl,
        }
    }

    /// `device_event` ke staf tenant dan, bila ada ujiannya, staf ujian itu (PRD 7.3).
    async fn device_event(&self, tenant: TenantId, notice: DeviceNotice) {
        if notice.exam.is_some() {
            let event = Event::Device {
                exam: notice.exam,
                notice: notice.clone(),
            };
            self.publisher.publish(tenant, &event).await;
        }
        let event = Event::Device { exam: None, notice };
        self.publisher.publish(tenant, &event).await;
    }

    /// Upaya terbaik; `sessions.revoked_at` tetap menjadi sumber kebenaran.
    pub async fn send(&self, tenant: TenantId, user: UserId, sessions: &[SessionId]) {
        for &session in sessions {
            self.revocations
                .allow_answers(tenant, session, LAST_ANSWERS_WINDOW)
                .await;
            self.revocations
                .mark(tenant, session, self.access_ttl)
                .await;
            self.publisher
                .publish(tenant, &Event::ForceLogout { user, session })
                .await;
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoginCmd {
    pub username: String,
    pub password: String,
    pub device_id: Option<String>,
    pub device_label: Option<String>,
    /// *Ajukan Reset Login* (PRD AUTH-05).
    pub request_reset: bool,
    /// Percobaan ulang otomatis halaman tunggu (PRD AUTH-06): tidak pernah membuat permintaan.
    pub auto_retry: bool,
    pub client: ClientInfo,
}

/// Keputusan langkah 5 yang dijalankan sesudah transaksinya selesai.
struct DeviceVerdict {
    refused: Option<AppError>,
    notice: Option<DeviceNotice>,
}

/// `POST /auth/login` (BE §8.1).
#[derive(Clone)]
pub struct Login<I, L, S, G, R, P> {
    identity: I,
    limiter: L,
    sessions: S,
    registry: G,
    notice: RevocationNotice<R, P>,
}

impl<I, L, S, G, R, P> Login<I, L, S, G, R, P>
where
    I: IdentityProvider,
    L: LoginRateLimiter,
    S: SessionStore + LoginLogs + NotificationLog,
    G: SessionRegistry,
    R: RevocationCache,
    P: EventPublisher,
{
    pub fn new(
        identity: I,
        limiter: L,
        sessions: S,
        registry: G,
        notice: RevocationNotice<R, P>,
    ) -> Self {
        Self {
            identity,
            limiter,
            sessions,
            registry,
            notice,
        }
    }

    /// `issue` dipanggil sekali setelah akun lolos langkah 2–4: lapisan `api` menerbitkan refresh
    /// token untuk akun itu dan mengembalikan ID sesi + hash-nya beserta token (`T`). Token siswa
    /// dibuang bila langkah 5 menolak.
    ///
    /// Langkah 7 (Q-054): login berhasil dicatat bersama sesi; login gagal untuk akun yang ada
    /// dicatat dengan kode galatnya. Username tidak dikenal, input berbentuk hash, dan akun
    /// terkunci tidak dicatat karena akunnya tidak diperiksa.
    pub async fn execute<T>(
        &self,
        tenant: TenantId,
        cmd: LoginCmd,
        issue: impl FnOnce(&Account) -> Result<(NewSessionSecrets, T), AppError> + Send,
    ) -> Result<(Account, T), AppError> {
        let missing: Vec<&str> = [("username", &cmd.username), ("password", &cmd.password)]
            .into_iter()
            .filter(|(_, value)| value.is_empty())
            .map(|(field, _)| field)
            .collect();
        if !missing.is_empty() {
            return Err(required(&missing));
        }

        // Langkah 2: selama terkunci, password benar pun ditolak (Q-038).
        if self.limiter.is_locked(tenant, &cmd.username).await? {
            return Err(deny(DenyReason::AccountLocked));
        }
        // Langkah 3. Input berbentuk hash tidak pernah diverifikasi (SEC-009).
        let verified = if looks_like_password_hash(&cmd.password) {
            Verified::Unknown
        } else {
            self.identity
                .verify(tenant, &cmd.username, &cmd.password)
                .await?
        };
        let (account, password) = match verified {
            Verified::Account(account, password) => (account, password),
            Verified::WrongPassword(user) => {
                self.limiter.record_failure(tenant, &cmd.username).await?;
                self.log_failure(tenant, &cmd, user, LoginOutcome::InvalidCredentials)
                    .await;
                return Err(unauthorized(UnauthorizedCode::InvalidCredentials));
            }
            Verified::Unknown => {
                self.limiter.record_failure(tenant, &cmd.username).await?;
                return Err(unauthorized(UnauthorizedCode::InvalidCredentials));
            }
        };

        let user = account.id;
        let result = self.admit(tenant, &cmd, account, &password, issue).await;
        if let Err(err) = &result
            && let Some(outcome) = failure_outcome(err)
            && !(cmd.auto_retry && is_waiting(outcome))
        {
            self.log_failure(tenant, &cmd, user, outcome).await;
        }
        result
    }

    /// Langkah 4–6 untuk akun yang password-nya cocok.
    async fn admit<T>(
        &self,
        tenant: TenantId,
        cmd: &LoginCmd,
        account: Account,
        password: &PasswordStamp,
        issue: impl FnOnce(&Account) -> Result<(NewSessionSecrets, T), AppError> + Send,
    ) -> Result<(Account, T), AppError> {
        // Langkah 4 (Q-029).
        match account.status {
            UserStatus::Active => {}
            UserStatus::Inactive => return Err(unauthorized(UnauthorizedCode::InvalidCredentials)),
            UserStatus::BlockedViolation => {
                return Err(deny(DenyReason::AccountBlockedViolation));
            }
        }

        // Siswa wajib membawa identitas perangkat (PRD AUTH-08) untuk langkah 5.
        let student_device = match (account.role, cmd.device_id.as_deref()) {
            (UserRole::Siswa, Some(device)) if !device.is_empty() => Some(device.to_owned()),
            (UserRole::Siswa, _) => return Err(required(&["device_id"])),
            _ => None,
        };

        self.limiter.clear(tenant, &cmd.username).await?;
        let (secrets, issued) = issue(&account)?;
        // Login staf masuk audit tenant (AUD-02); login siswa hanya di `login_logs`.
        let audit = (account.role != UserRole::Siswa).then(|| {
            AuditEntry::new(
                Actor::User(account.id),
                AuditAction::AuthLogin,
                cmd.client.ip,
            )
        });
        let session = NewSession {
            id: secrets.id,
            user_id: account.id,
            refresh_hash: secrets.refresh_hash,
            device_id: cmd.device_id.clone(),
            device_label: cmd.device_label.clone(),
            ttl: secrets.ttl,
            client: cmd.client.clone(),
            audit,
        };
        match student_device {
            None => self.sessions.create(tenant, &session).await?,
            Some(device) => {
                // Langkah 5 (BE §8.4). Dragonfly tidak tersedia → galat, login ditolak (Q-040).
                let (session, device) = (&session, device.as_str());
                let admit = |devices: LoginDevices| async move {
                    // Password yang diganti setelah dicocokkan langsung tidak berlaku (AUTH-10).
                    if devices.password.as_ref() != Some(password) {
                        return Err(unauthorized(UnauthorizedCode::InvalidCredentials));
                    }
                    self.check_device(tenant, cmd, session, device, devices)
                        .await
                };
                let (revoked, verdict) = self
                    .sessions
                    .create_exclusive::<_, AppError, _, _>(tenant, session, admit)
                    .await?;
                self.notice.send(tenant, account.id, &revoked).await;
                if let Some(notice) = verdict.notice
                    && (notice.kind != DeviceEventKind::AccountInUse
                        || self.registry.in_use_notice_due(tenant, account.id).await)
                {
                    let notification = NewNotification {
                        exam: notice.exam,
                        student: Some(notice.student),
                        participant: notice.participant,
                        notice: Notice::Device {
                            kind: notice.kind,
                            device_label: notice.device_label.clone(),
                            previous_device_label: notice.previous_device_label.clone(),
                        },
                    };
                    self.sessions.record(tenant, &notification).await;
                    self.notice.device_event(tenant, notice).await;
                }
                if let Some(refused) = verdict.refused {
                    return Err(refused);
                }
            }
        }
        Ok((account, issued))
    }

    /// Langkah 5 siswa: masuk, atau ditolak dengan permintaan izin bila perlu (ADR-0021).
    async fn check_device(
        &self,
        tenant: TenantId,
        cmd: &LoginCmd,
        session: &NewSession,
        device: &str,
        devices: LoginDevices,
    ) -> Result<(SessionAdmission, DeviceVerdict), AppError> {
        let claim = |mode| {
            self.registry
                .claim(tenant, session.user_id, session.id, device, mode)
        };
        let LoginDevices { last, student, .. } = devices;
        let (student, exam) = match student {
            Some(mut student) => {
                let exam = student.exam.take();
                (Some(student), exam)
            }
            None => (None, None),
        };
        let locked = exam.as_ref().is_some_and(|exam| exam.in_progress)
            && last.as_ref().is_some_and(|last| last.id != device);
        if !locked && claim(ClaimMode::Login).await? == Claimed::Ok {
            let verdict = DeviceVerdict {
                refused: None,
                notice: None,
            };
            return Ok((SessionAdmission::Enter { used: None }, verdict));
        }

        // Perangkat lain memegang akun ini: hanya izin pengawas yang meneruskan login.
        let device_label: Option<String> = cmd
            .device_label
            .as_ref()
            .map(|label| label.chars().take(DEVICE_LABEL_MAX_CHARS).collect());
        let previous_device_label = last.and_then(|last| last.label);
        let notice = |kind| {
            student.as_ref().map(|student| DeviceNotice {
                kind,
                student: student.id,
                student_name: student.name.clone(),
                class_name: student.class_name.clone(),
                exam: exam.as_ref().map(|exam| exam.id),
                participant: exam.as_ref().and_then(|exam| exam.participant),
                device_label: device_label.clone(),
                previous_device_label: previous_device_label.clone(),
            })
        };
        let refuse = |refused, request, notice| {
            let verdict = DeviceVerdict {
                refused: Some(refused),
                notice,
            };
            Ok((SessionAdmission::Refuse { request }, verdict))
        };
        let in_use = || {
            refuse(
                deny(DenyReason::AccountInUse),
                None,
                notice(DeviceEventKind::AccountInUse),
            )
        };

        let (Some(student), Some(exam)) = (&student, &exam) else {
            return if cmd.request_reset {
                refuse(deny(DenyReason::LoginResetUnavailable), None, None)
            } else {
                in_use()
            };
        };
        let (kind, mode, waiting, asked) = if locked {
            (
                DeviceRequestKind::DeviceChange,
                ClaimMode::ApprovedChange,
                DenyReason::DeviceApprovalPending,
                DeviceEventKind::ApprovalRequested,
            )
        } else {
            (
                DeviceRequestKind::LoginReset,
                ClaimMode::ApprovedReset,
                DenyReason::LoginResetPending,
                DeviceEventKind::ResetRequested,
            )
        };
        // Pindah perangkat saat ujian selalu meminta izin; reset login hanya bila siswa memintanya.
        let wants = locked || cmd.request_reset;
        match permit(exam.request.as_ref(), wants, cmd.auto_retry) {
            Permit::Granted(id) => {
                if claim(mode).await? != Claimed::Ok {
                    return in_use();
                }
                let verdict = DeviceVerdict {
                    refused: None,
                    notice: notice(DeviceEventKind::Switched),
                };
                Ok((SessionAdmission::Enter { used: Some(id) }, verdict))
            }
            Permit::Waiting => refuse(deny(waiting), None, None),
            Permit::Ask => {
                let request = NewDeviceRequest {
                    exam: exam.id,
                    student: student.id,
                    kind,
                    device_id: device.to_owned(),
                    device_label: device_label.clone(),
                    previous_device_label: previous_device_label.clone(),
                    ip: cmd.client.ip,
                };
                refuse(deny(waiting), Some(request), notice(asked))
            }
            Permit::Rejected { reason } => refuse(
                AppError::Forbidden {
                    reason: DenyReason::DeviceRequestRejected,
                    details: json!({ "reason": reason.unwrap_or_default() }),
                },
                None,
                None,
            ),
            Permit::NotAsked => in_use(),
        }
    }

    async fn log_failure(
        &self,
        tenant: TenantId,
        cmd: &LoginCmd,
        user: UserId,
        outcome: LoginOutcome,
    ) {
        let record = LoginRecord {
            user_id: user,
            session_id: None,
            outcome,
            client: cmd.client.clone(),
            device_id: cmd.device_id.clone(),
            device_label: cmd.device_label.clone(),
        };
        self.sessions.record_failure(tenant, &record).await;
    }
}

/// Kode `login_logs.outcome` untuk penolakan login (Q-054); `None` untuk galat yang bukan
/// keputusan autentikasi (validasi, galat internal).
fn failure_outcome(err: &AppError) -> Option<LoginOutcome> {
    match err {
        AppError::Unauthorized {
            code: UnauthorizedCode::InvalidCredentials,
        } => Some(LoginOutcome::InvalidCredentials),
        AppError::Forbidden { reason, .. } => match reason {
            DenyReason::AccountBlockedViolation => Some(LoginOutcome::AccountBlockedViolation),
            DenyReason::AccountInUse => Some(LoginOutcome::AccountInUse),
            DenyReason::DeviceApprovalPending => Some(LoginOutcome::DeviceApprovalPending),
            DenyReason::LoginResetPending => Some(LoginOutcome::LoginResetPending),
            DenyReason::LoginResetUnavailable => Some(LoginOutcome::LoginResetUnavailable),
            DenyReason::DeviceRequestRejected => Some(LoginOutcome::DeviceRequestRejected),
            _ => None,
        },
        _ => None,
    }
}

/// Masih menunggu pengawas. Halaman tunggu mencoba lagi tiap 5 detik; percobaan ulang itu tidak
/// dicatat di `login_logs` (Q-157).
fn is_waiting(outcome: LoginOutcome) -> bool {
    matches!(
        outcome,
        LoginOutcome::DeviceApprovalPending | LoginOutcome::LoginResetPending
    )
}

/// *Keluarkan sesi lama* (BE §8.4, PRD AUTH-07): mencabut semua sesi siswa dan melepas perangkat
/// ujiannya tanpa mengubah status ujian. Otorisasinya di pemanggil.
#[derive(Clone)]
pub struct EndStudentSessions<S, G, R, P> {
    sessions: S,
    registry: G,
    notice: RevocationNotice<R, P>,
}

impl<S, G, R, P> EndStudentSessions<S, G, R, P>
where
    S: SessionStore,
    G: SessionRegistry,
    R: RevocationCache,
    P: EventPublisher,
{
    pub fn new(sessions: S, registry: G, notice: RevocationNotice<R, P>) -> Self {
        Self {
            sessions,
            registry,
            notice,
        }
    }

    /// `not_found` bila pengguna tidak ada atau bukan siswa.
    pub async fn execute(
        &self,
        tenant: TenantId,
        user: UserId,
        audit: Option<&AuditEntry>,
    ) -> Result<(), AppError> {
        let release = || async {
            self.registry
                .release(tenant, user)
                .await
                .map_err(AppError::from)
        };
        let revoked = self
            .sessions
            .revoke_student_sessions(tenant, user, audit, release)
            .await?
            .ok_or_else(|| AppError::not_found("user"))?;
        self.notice.send(tenant, user, &revoked).await;
        Ok(())
    }
}

impl<S, G, R, P> crate::ports::students::StudentSessions for EndStudentSessions<S, G, R, P>
where
    S: SessionStore,
    G: SessionRegistry,
    R: RevocationCache,
    P: EventPublisher,
{
    async fn end(
        &self,
        tenant: TenantId,
        user: UserId,
        audit: Option<&AuditEntry>,
    ) -> Result<(), AppError> {
        self.execute(tenant, user, audit).await
    }
}

impl<S, G, R, P> crate::ports::proctoring::KickedSessions for EndStudentSessions<S, G, R, P>
where
    S: SessionStore,
    G: SessionRegistry,
    R: RevocationCache,
    P: EventPublisher,
{
    async fn release(&self, tenant: TenantId, user: UserId) -> Result<(), AppError> {
        self.registry
            .release(tenant, user)
            .await
            .map_err(AppError::from)
    }

    async fn ended(&self, tenant: TenantId, user: UserId, sessions: &[SessionId]) {
        self.notice.send(tenant, user, sessions).await;
    }
}

/// ID sesi dan hash refresh token yang diterbitkan lapisan `api` untuk akun yang lolos login.
#[derive(Debug, Clone)]
pub struct NewSessionSecrets {
    pub id: SessionId,
    pub refresh_hash: String,
    pub ttl: Duration,
}

/// Refresh token yang dibawa klien (tanda tangan dan `exp` sudah diperiksa lapisan `api`).
#[derive(Debug, Clone)]
pub struct PresentedRefresh {
    pub session: SessionId,
    pub hash: String,
}

/// Refresh token pengganti.
#[derive(Debug, Clone)]
pub struct RotatedRefresh {
    pub hash: String,
    pub ttl: Duration,
}

/// Hasil keputusan refresh di dalam transaksi sesi.
enum Refreshed {
    Rotated(Account),
    /// Dicabut oleh refresh ini (pemakaian ulang atau akun tidak aktif).
    Revoked,
    /// Sudah dicabut atau kedaluwarsa sebelumnya.
    Dead,
}

/// `POST /auth/refresh`, `POST /auth/logout`, dan pemeriksaan pencabutan oleh extractor `Principal`
/// (BE §8.3).
#[derive(Clone)]
pub struct Sessions<S, R, G> {
    sessions: S,
    revocations: R,
    registry: G,
}

impl<S: SessionStore, R: RevocationCache, G: SessionRegistry> Sessions<S, R, G> {
    pub fn new(sessions: S, revocations: R, registry: G) -> Self {
        Self {
            sessions,
            revocations,
            registry,
        }
    }

    /// Rotasi refresh token dan deteksi pemakaian ulang. Sesi yang dicabut di sini juga ditandai di
    /// cache pencabutan selama `access_ttl` (umur penuh access token), agar access token yang
    /// sudah terbit untuk sesi itu langsung ditolak. Rotasi sesi siswa memperpanjang kunci
    /// `SessionRegistry`-nya.
    pub async fn refresh(
        &self,
        tenant: TenantId,
        presented: PresentedRefresh,
        next: RotatedRefresh,
        access_ttl: Duration,
    ) -> Result<Account, AppError> {
        let outcome = self
            .sessions
            .update(tenant, presented.session, |state| {
                if state.revoked || state.expired {
                    (SessionUpdate::Keep, Refreshed::Dead)
                } else if state.refresh_hash != presented.hash {
                    // Token lama dipakai lagi: anggap dicuri, cabut sesinya.
                    (SessionUpdate::Revoke, Refreshed::Revoked)
                } else if state.account.status != UserStatus::Active {
                    (SessionUpdate::Revoke, Refreshed::Revoked)
                } else {
                    let rotate = SessionUpdate::Rotate {
                        refresh_hash: next.hash,
                        ttl: next.ttl,
                    };
                    (rotate, Refreshed::Rotated(state.account.clone()))
                }
            })
            .await?;
        match outcome {
            Some(Refreshed::Rotated(account)) => {
                // Kunci `session` siswa ikut umur refresh token yang baru (ADR-0008).
                if account.role == UserRole::Siswa {
                    self.registry
                        .extend(tenant, account.id, presented.session)
                        .await;
                }
                Ok(account)
            }
            Some(Refreshed::Revoked) => {
                self.revocations
                    .mark(tenant, presented.session, access_ttl)
                    .await;
                Err(unauthorized(UnauthorizedCode::SessionRevoked))
            }
            Some(Refreshed::Dead) | None => Err(unauthorized(UnauthorizedCode::SessionRevoked)),
        }
    }

    /// Mencabut sesi `session` milik `user`. `access_ttl` = sisa umur access token yang dipakai.
    /// Kunci `SessionRegistry` siswa ikut dilepas, agar perangkat lain dapat langsung login.
    pub async fn logout(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
        access_ttl: Duration,
    ) -> Result<(), AppError> {
        self.sessions
            .update(tenant, session, |_| (SessionUpdate::Revoke, ()))
            .await?;
        self.revocations.mark(tenant, session, access_ttl).await;
        self.registry.release_if(tenant, user, session).await;
        Ok(())
    }

    /// `session_revoked` bila sesi sudah dicabut. Dragonfly lebih dulu; PostgreSQL bila tidak
    /// dapat dibaca.
    pub async fn ensure_active(
        &self,
        tenant: TenantId,
        session: SessionId,
    ) -> Result<(), AppError> {
        let revoked = match self.revocations.is_marked(tenant, session).await {
            Some(marked) => marked,
            None => self.sessions.is_revoked(tenant, session).await?,
        };
        if revoked {
            return Err(unauthorized(UnauthorizedCode::SessionRevoked));
        }
        Ok(())
    }

    /// Seperti [`Self::ensure_active`], tetapi sesi yang baru digantikan masih diterima
    /// (Q-151, ADR-0016). Hanya untuk menyimpan jawaban.
    pub async fn ensure_can_save_answers(
        &self,
        tenant: TenantId,
        session: SessionId,
    ) -> Result<(), AppError> {
        let active = self.ensure_active(tenant, session).await;
        if active.is_err() && self.revocations.answers_allowed(tenant, session).await {
            return Ok(());
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, PoisonError};

    use domain::device::{DeviceRequest, DeviceRequestId, DeviceRequestStatus};
    use domain::exam::ExamId;
    use domain::participant::ParticipantId;
    use domain::student::StudentId;
    use shared::error::ErrorCode;
    use uuid::Uuid;

    use super::*;
    use crate::ports::identity::{LastDevice, LoginExam, LoginStudent, SessionState};

    const IP: std::net::IpAddr = std::net::IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 7));

    fn client() -> ClientInfo {
        ClientInfo {
            ip: Some(IP),
            user_agent: Some("UA-uji".to_owned()),
        }
    }

    const T: TenantId = TenantId::from_uuid(Uuid::from_u128(0xa));
    const USER: UserId = UserId::from_uuid(Uuid::from_u128(0x11));
    const SID: SessionId = SessionId::from_uuid(Uuid::from_u128(0x51));
    const SID2: SessionId = SessionId::from_uuid(Uuid::from_u128(0x52));
    const PASSWORD: &str = "rahasia-benar";
    const ACCESS_TTL: Duration = Duration::from_secs(60);

    /// Hash yang tersimpan dan dicocokkan `Fake`.
    fn stamp() -> PasswordStamp {
        PasswordStamp::new("hash-sekarang")
    }

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Satu pengguna `siswa-a` (atau staf); penghitung kegagalan, sesi, `SessionRegistry`, cache
    /// pencabutan, dan event di memori.
    #[derive(Clone)]
    struct Fake {
        role: UserRole,
        status: UserStatus,
        verified: Arc<Mutex<u32>>,
        failures: Arc<Mutex<HashMap<String, u32>>>,
        sessions: Arc<Mutex<Vec<(SessionId, SessionState)>>>,
        /// Hasil `claim` berikutnya; `None` = Dragonfly tidak tersedia.
        claim: Arc<Mutex<Option<Claimed>>>,
        /// Panggilan `SessionRegistry`, berurutan.
        registry: Arc<Mutex<Vec<String>>>,
        /// `None` = cache pencabutan tidak dapat dibaca.
        marked: Arc<Mutex<Option<Vec<SessionId>>>>,
        answers: Arc<Mutex<Vec<SessionId>>>,
        published: Arc<Mutex<Vec<Event>>>,
        /// `NotificationLog::record`, beserta jumlah event yang sudah dikirim saat itu.
        stored: Arc<Mutex<Vec<(usize, NewNotification)>>>,
        /// Sesi yang berhasil dibuat, apa adanya.
        created: Arc<Mutex<Vec<NewSession>>>,
        /// `LoginLogs::record_failure`.
        login_failures: Arc<Mutex<Vec<LoginRecord>>>,
        /// Yang dibaca `create_exclusive` sebelum `admit`.
        devices: Arc<Mutex<LoginDevices>>,
        admissions: Arc<Mutex<Vec<SessionAdmission>>>,
        /// Penolakan `account_in_use` pertama dalam satu menit.
        notice_due: Arc<Mutex<bool>>,
    }

    impl Fake {
        fn new(status: UserStatus) -> Self {
            Self::with_role(UserRole::Siswa, status)
        }

        fn with_role(role: UserRole, status: UserStatus) -> Self {
            Self {
                role,
                status,
                verified: Arc::default(),
                failures: Arc::default(),
                sessions: Arc::default(),
                claim: Arc::new(Mutex::new(Some(Claimed::Ok))),
                registry: Arc::default(),
                marked: Arc::new(Mutex::new(Some(Vec::new()))),
                answers: Arc::default(),
                published: Arc::default(),
                stored: Arc::default(),
                created: Arc::default(),
                login_failures: Arc::default(),
                devices: Arc::default(),
                admissions: Arc::default(),
                notice_due: Arc::new(Mutex::new(true)),
            }
        }

        fn account(&self) -> Account {
            Account {
                id: USER,
                username: "siswa-a".to_owned(),
                role: self.role,
                status: self.status,
            }
        }

        fn failures(&self, username: &str) -> u32 {
            lock(&self.failures).get(username).copied().unwrap_or(0)
        }

        fn state(&self, id: SessionId) -> Option<SessionState> {
            lock(&self.sessions)
                .iter()
                .find(|(sid, _)| *sid == id)
                .map(|(_, state)| state.clone())
        }

        fn active(&self) -> Vec<SessionId> {
            lock(&self.sessions)
                .iter()
                .filter(|(_, state)| !state.revoked)
                .map(|(sid, _)| *sid)
                .collect()
        }

        fn new_state(&self, session: &NewSession) -> (SessionId, SessionState) {
            let state = SessionState {
                refresh_hash: session.refresh_hash.clone(),
                revoked: false,
                expired: false,
                account: self.account(),
            };
            (session.id, state)
        }

        /// Mencabut semua sesi aktif selain `keep`; mengembalikan ID-nya.
        fn revoke_others(&self, keep: Option<SessionId>) -> Vec<SessionId> {
            let mut revoked = Vec::new();
            for (sid, state) in lock(&self.sessions).iter_mut() {
                if Some(*sid) != keep && !state.revoked {
                    state.revoked = true;
                    revoked.push(*sid);
                }
            }
            revoked
        }

        fn calls(&self) -> Vec<String> {
            lock(&self.registry).clone()
        }
    }

    impl IdentityProvider for Fake {
        async fn verify(
            &self,
            _: TenantId,
            username: &str,
            password: &str,
        ) -> Result<Verified, PortError> {
            *lock(&self.verified) += 1;
            Ok(match (username, password) {
                ("siswa-a", PASSWORD) => Verified::Account(self.account(), stamp()),
                ("siswa-a", _) => Verified::WrongPassword(USER),
                _ => Verified::Unknown,
            })
        }
    }

    impl LoginRateLimiter for Fake {
        async fn is_locked(&self, _: TenantId, username: &str) -> Result<bool, PortError> {
            Ok(self.failures(username) >= domain::identity::LOGIN_MAX_FAILURES)
        }

        async fn record_failure(&self, _: TenantId, username: &str) -> Result<(), PortError> {
            *lock(&self.failures).entry(username.to_owned()).or_default() += 1;
            Ok(())
        }

        async fn clear(&self, _: TenantId, username: &str) -> Result<(), PortError> {
            lock(&self.failures).remove(username);
            Ok(())
        }
    }

    impl SessionStore for Fake {
        async fn create(&self, _: TenantId, session: &NewSession) -> Result<(), PortError> {
            let entry = self.new_state(session);
            lock(&self.sessions).push(entry);
            lock(&self.created).push(session.clone());
            Ok(())
        }

        async fn update<T, F>(
            &self,
            _: TenantId,
            id: SessionId,
            decide: F,
        ) -> Result<Option<T>, PortError>
        where
            T: Send,
            F: FnOnce(&SessionState) -> (SessionUpdate, T) + Send,
        {
            let mut guard = lock(&self.sessions);
            let Some((_, state)) = guard.iter_mut().find(|(sid, _)| *sid == id) else {
                return Ok(None);
            };
            let (update, out) = decide(state);
            match update {
                SessionUpdate::Keep => {}
                SessionUpdate::Revoke => state.revoked = true,
                SessionUpdate::Rotate { refresh_hash, .. } => state.refresh_hash = refresh_hash,
            }
            Ok(Some(out))
        }

        async fn is_revoked(&self, _: TenantId, id: SessionId) -> Result<bool, PortError> {
            Ok(self.state(id).is_none_or(|s| s.revoked))
        }

        async fn create_exclusive<T, E, F, Fut>(
            &self,
            _: TenantId,
            session: &NewSession,
            admit: F,
        ) -> Result<(Vec<SessionId>, T), E>
        where
            T: Send,
            E: From<PortError> + Send,
            F: FnOnce(LoginDevices) -> Fut + Send,
            Fut: std::future::Future<Output = Result<(SessionAdmission, T), E>> + Send,
        {
            let mut devices = lock(&self.devices).clone();
            devices.password.get_or_insert_with(stamp);
            let (admission, out) = admit(devices).await?;
            lock(&self.admissions).push(admission.clone());
            if matches!(admission, SessionAdmission::Refuse { .. }) {
                return Ok((Vec::new(), out));
            }
            let entry = self.new_state(session);
            lock(&self.sessions).push(entry);
            lock(&self.created).push(session.clone());
            Ok((self.revoke_others(Some(session.id)), out))
        }

        async fn revoke_student_sessions<E, F, Fut>(
            &self,
            _: TenantId,
            user: UserId,
            _: Option<&AuditEntry>,
            release: F,
        ) -> Result<Option<Vec<SessionId>>, E>
        where
            E: From<PortError> + Send,
            F: FnOnce() -> Fut + Send,
            Fut: std::future::Future<Output = Result<(), E>> + Send,
        {
            if user != USER || self.role != UserRole::Siswa {
                return Ok(None);
            }
            release().await?;
            Ok(Some(self.revoke_others(None)))
        }
    }

    impl LoginLogs for Fake {
        async fn record_failure(&self, _: TenantId, record: &LoginRecord) {
            lock(&self.login_failures).push(record.clone());
        }
    }

    impl NotificationLog for Fake {
        async fn record(&self, _: TenantId, notification: &NewNotification) {
            let sent = lock(&self.published).len();
            lock(&self.stored).push((sent, notification.clone()));
        }
    }

    impl SessionRegistry for Fake {
        async fn claim(
            &self,
            _: TenantId,
            _: UserId,
            session: SessionId,
            device: &str,
            mode: ClaimMode,
        ) -> Result<Claimed, PortError> {
            lock(&self.registry).push(format!("claim {session} {device} {mode:?}"));
            let claimed =
                (*lock(&self.claim)).ok_or_else(|| PortError::new("dragonfly tidak tersedia"))?;
            // Izin pengawas melewati pemeriksaan perangkat yang terhubung.
            Ok(if mode == ClaimMode::Login {
                claimed
            } else {
                Claimed::Ok
            })
        }

        async fn extend(&self, _: TenantId, _: UserId, session: SessionId) {
            lock(&self.registry).push(format!("extend {session}"));
        }

        async fn touch_presence(&self, _: TenantId, _: UserId, _: &str) -> Result<(), PortError> {
            Ok(())
        }

        async fn in_use_notice_due(&self, _: TenantId, _: UserId) -> bool {
            *lock(&self.notice_due)
        }

        async fn release(&self, _: TenantId, _: UserId) -> Result<(), PortError> {
            lock(&self.registry).push("release".to_owned());
            if lock(&self.claim).is_none() {
                return Err(PortError::new("dragonfly tidak tersedia"));
            }
            Ok(())
        }

        async fn release_if(&self, _: TenantId, _: UserId, session: SessionId) {
            lock(&self.registry).push(format!("release_if {session}"));
        }
    }

    impl RevocationCache for Fake {
        async fn mark(&self, _: TenantId, id: SessionId, _: Duration) {
            if let Some(marked) = lock(&self.marked).as_mut() {
                marked.push(id);
            }
        }

        async fn is_marked(&self, _: TenantId, id: SessionId) -> Option<bool> {
            lock(&self.marked).as_ref().map(|m| m.contains(&id))
        }

        async fn allow_answers(&self, _: TenantId, id: SessionId, window: Duration) {
            assert_eq!(window, LAST_ANSWERS_WINDOW);
            lock(&self.answers).push(id);
        }

        async fn answers_allowed(&self, _: TenantId, id: SessionId) -> bool {
            lock(&self.answers).contains(&id)
        }
    }

    impl EventPublisher for Fake {
        async fn publish(&self, _: TenantId, event: &Event) {
            lock(&self.published).push(event.clone());
        }
    }

    fn notice(fake: &Fake) -> RevocationNotice<Fake, Fake> {
        RevocationNotice::new(fake.clone(), fake.clone(), ACCESS_TTL)
    }

    fn sessions(fake: &Fake) -> Sessions<Fake, Fake, Fake> {
        Sessions::new(fake.clone(), fake.clone(), fake.clone())
    }

    async fn login_with(
        fake: &Fake,
        username: &str,
        password: &str,
        device: Option<&str>,
        sid: SessionId,
    ) -> Result<Account, AppError> {
        login_flags(fake, username, password, device, sid, (false, false)).await
    }

    /// `flags` = (`request_reset`, `auto_retry`).
    async fn login_flags(
        fake: &Fake,
        username: &str,
        password: &str,
        device: Option<&str>,
        sid: SessionId,
        flags: (bool, bool),
    ) -> Result<Account, AppError> {
        Login::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            notice(fake),
        )
        .execute(
            T,
            LoginCmd {
                username: username.to_owned(),
                password: password.to_owned(),
                device_id: device.map(str::to_owned),
                device_label: None,
                request_reset: flags.0,
                auto_retry: flags.1,
                client: client(),
            },
            |_| {
                let secrets = NewSessionSecrets {
                    id: sid,
                    refresh_hash: "h1".to_owned(),
                    ttl: Duration::from_secs(60),
                };
                Ok((secrets, ()))
            },
        )
        .await
        .map(|(account, ())| account)
    }

    async fn login(fake: &Fake, username: &str, password: &str) -> Result<Account, AppError> {
        login_with(fake, username, password, Some("perangkat-a"), SID).await
    }

    fn code(result: Result<impl Sized, AppError>) -> ErrorCode {
        match result {
            Ok(_) => panic!("diharapkan galat"),
            Err(err) => err.code(),
        }
    }

    #[tokio::test]
    async fn login_berhasil_membuat_sesi_dan_menghapus_hitungan() {
        let fake = Fake::new(UserStatus::Active);
        assert_eq!(
            code(login(&fake, "siswa-a", "salah").await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(fake.failures("siswa-a"), 1);
        let account = login(&fake, "siswa-a", PASSWORD).await.expect("login");
        assert_eq!(account.username, "siswa-a");
        assert_eq!(fake.failures("siswa-a"), 0);
        assert_eq!(fake.active(), vec![SID]);
        assert_eq!(fake.calls(), vec![format!("claim {SID} perangkat-a Login")]);
    }

    #[tokio::test]
    async fn semua_kode_galat_login() {
        let fake = Fake::new(UserStatus::Active);
        let err = login(&fake, "", "").await.expect_err("validasi");
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
        assert_eq!(
            err.public_details()["fields"].as_array().map(Vec::len),
            Some(2)
        );
        assert_eq!(
            code(login(&fake, "tidak-ada", PASSWORD).await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(
            code(login(&fake, "siswa-a", "salah").await),
            ErrorCode::InvalidCredentials
        );

        let inactive = Fake::new(UserStatus::Inactive);
        assert_eq!(
            code(login(&inactive, "siswa-a", PASSWORD).await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(
            inactive.failures("siswa-a"),
            0,
            "password benar tidak dihitung gagal"
        );
        assert!(inactive.active().is_empty());

        let blocked = Fake::new(UserStatus::BlockedViolation);
        assert_eq!(
            code(login(&blocked, "siswa-a", PASSWORD).await),
            ErrorCode::AccountBlockedViolation
        );
        assert!(blocked.active().is_empty());
        assert!(blocked.calls().is_empty(), "tidak sampai langkah 5");
    }

    #[tokio::test]
    async fn lima_gagal_mengunci_akun_walau_password_benar() {
        let fake = Fake::new(UserStatus::Active);
        for _ in 0..5 {
            assert_eq!(
                code(login(&fake, "siswa-a", "salah").await),
                ErrorCode::InvalidCredentials
            );
        }
        assert_eq!(
            code(login(&fake, "siswa-a", PASSWORD).await),
            ErrorCode::AccountLocked
        );
        // Username yang tidak ada juga dihitung dan terkunci.
        for _ in 0..5 {
            login(&fake, "tidak-ada", "x").await.expect_err("gagal");
        }
        assert_eq!(
            code(login(&fake, "tidak-ada", "x").await),
            ErrorCode::AccountLocked
        );
    }

    #[tokio::test]
    async fn hash_sebagai_password_ditolak_tanpa_verifikasi() {
        let fake = Fake::new(UserStatus::Active);
        let hash = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA";
        assert_eq!(
            code(login(&fake, "siswa-a", hash).await),
            ErrorCode::InvalidCredentials
        );
        assert_eq!(*lock(&fake.verified), 0);
        assert_eq!(fake.failures("siswa-a"), 1);
    }

    #[tokio::test]
    async fn siswa_wajib_membawa_device_id() {
        let fake = Fake::new(UserStatus::Active);
        for device in [None, Some("")] {
            let err = login_with(&fake, "siswa-a", PASSWORD, device, SID)
                .await
                .expect_err("validasi");
            assert_eq!(err.code(), ErrorCode::ValidationFailed);
            assert_eq!(err.public_details()["fields"][0]["field"], "device_id");
        }
        assert!(fake.active().is_empty());
        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn login_siswa_mencabut_sesi_lain_dan_mengirim_force_logout() {
        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", PASSWORD).await.expect("login 1");
        login_with(&fake, "siswa-a", PASSWORD, Some("perangkat-b"), SID2)
            .await
            .expect("login 2");

        assert_eq!(fake.active(), vec![SID2]);
        assert_eq!(*lock(&fake.marked), Some(vec![SID]));
        // Sesi yang digantikan hanya masih boleh menyimpan jawaban (Q-151).
        assert_eq!(
            code(sessions(&fake).ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );
        sessions(&fake)
            .ensure_can_save_answers(T, SID)
            .await
            .expect("jawaban terakhir");
        assert_eq!(
            *lock(&fake.published),
            vec![Event::ForceLogout {
                user: USER,
                session: SID
            }]
        );
        assert_eq!(
            code(sessions(&fake).ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );
    }

    #[tokio::test]
    async fn klaim_ditolak_tidak_membuat_sesi() {
        for (claimed, expected) in [
            (Some(Claimed::AccountInUse), ErrorCode::AccountInUse),
            // Dragonfly tidak tersedia: login siswa ditolak (Q-040).
            (None, ErrorCode::InternalError),
        ] {
            let fake = Fake::new(UserStatus::Active);
            login(&fake, "siswa-a", PASSWORD).await.expect("login 1");
            *lock(&fake.claim) = claimed;
            assert_eq!(
                code(login_with(&fake, "siswa-a", PASSWORD, Some("perangkat-b"), SID2).await),
                expected
            );
            assert_eq!(fake.active(), vec![SID], "sesi lama tetap aktif");
            assert!(lock(&fake.published).is_empty());
        }
    }

    #[tokio::test]
    async fn staf_tanpa_satu_perangkat() {
        let fake = Fake::with_role(UserRole::Guru, UserStatus::Active);
        login_with(&fake, "siswa-a", PASSWORD, None, SID)
            .await
            .expect("login 1");
        login_with(&fake, "siswa-a", PASSWORD, None, SID2)
            .await
            .expect("login 2");
        assert_eq!(fake.active(), vec![SID, SID2]);
        assert!(fake.calls().is_empty());
        assert!(lock(&fake.published).is_empty());
    }

    fn failure(outcome: LoginOutcome, device: &str) -> LoginRecord {
        LoginRecord {
            user_id: USER,
            session_id: None,
            outcome,
            client: client(),
            device_id: Some(device.to_owned()),
            device_label: None,
        }
    }

    #[tokio::test]
    async fn login_berhasil_dicatat_bersama_sesi_dan_staf_masuk_audit() {
        let student = Fake::new(UserStatus::Active);
        login(&student, "siswa-a", PASSWORD)
            .await
            .expect("login siswa");
        let created = lock(&student.created).clone();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].client, client());
        assert_eq!(created[0].audit, None, "login siswa hanya di login_logs");

        let staff = Fake::with_role(UserRole::Operator, UserStatus::Active);
        login_with(&staff, "siswa-a", PASSWORD, None, SID)
            .await
            .expect("login staf");
        let created = lock(&staff.created).clone();
        assert_eq!(created[0].client, client());
        assert_eq!(
            created[0].audit,
            Some(AuditEntry::new(
                Actor::User(USER),
                AuditAction::AuthLogin,
                Some(IP)
            ))
        );
        assert!(lock(&student.login_failures).is_empty());
        assert!(lock(&staff.login_failures).is_empty());
    }

    #[tokio::test]
    async fn login_gagal_dicatat_untuk_akun_yang_ada() {
        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", "salah").await.expect_err("gagal");
        assert_eq!(
            *lock(&fake.login_failures),
            vec![failure(LoginOutcome::InvalidCredentials, "perangkat-a")]
        );

        for (status, outcome) in [
            (UserStatus::Inactive, LoginOutcome::InvalidCredentials),
            (
                UserStatus::BlockedViolation,
                LoginOutcome::AccountBlockedViolation,
            ),
        ] {
            let fake = Fake::new(status);
            login(&fake, "siswa-a", PASSWORD)
                .await
                .expect_err("ditolak");
            assert_eq!(
                *lock(&fake.login_failures),
                vec![failure(outcome, "perangkat-a")]
            );
        }

        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", PASSWORD).await.expect("login 1");
        *lock(&fake.claim) = Some(Claimed::AccountInUse);
        login_with(&fake, "siswa-a", PASSWORD, Some("perangkat-b"), SID2)
            .await
            .expect_err("ditolak");
        assert_eq!(
            *lock(&fake.login_failures),
            vec![failure(LoginOutcome::AccountInUse, "perangkat-b")]
        );
        assert_eq!(lock(&fake.created).len(), 1, "sesi kedua tidak dibuat");
    }

    const EXAM: ExamId = ExamId::from_uuid(Uuid::from_u128(31));
    const STUDENT: StudentId = StudentId::from_uuid(Uuid::from_u128(32));
    const PARTICIPANT: ParticipantId = ParticipantId::from_uuid(Uuid::from_u128(33));
    const REQUEST: DeviceRequestId = DeviceRequestId::from_uuid(Uuid::from_u128(34));
    /// (`request_reset`, `auto_retry`).
    const MANUAL: (bool, bool) = (false, false);
    const RESET: (bool, bool) = (true, false);
    const RETRY: (bool, bool) = (false, true);

    fn request(status: DeviceRequestStatus) -> DeviceRequest {
        DeviceRequest {
            id: REQUEST,
            status,
            expired: false,
            used: false,
            reason: None,
        }
    }

    /// Siswa dengan sesi terakhir di perangkat-a. `in_progress`: `None` = tanpa ujian hari itu.
    fn student(in_progress: Option<bool>, latest: Option<DeviceRequest>) -> Fake {
        let fake = Fake::new(UserStatus::Active);
        *lock(&fake.devices) = LoginDevices {
            password: None,
            last: Some(LastDevice {
                id: "perangkat-a".to_owned(),
                label: Some("Chrome · Windows".to_owned()),
            }),
            student: Some(LoginStudent {
                id: STUDENT,
                name: "Siswa Sintetis".to_owned(),
                class_name: "X-1".to_owned(),
                exam: in_progress.map(|in_progress| LoginExam {
                    id: EXAM,
                    participant: in_progress.then_some(PARTICIPANT),
                    in_progress,
                    request: latest,
                }),
            }),
        };
        fake
    }

    /// Login dari perangkat-b; mengembalikan kode galat, atau `None` bila masuk.
    async fn from_b(fake: &Fake, flags: (bool, bool)) -> Option<ErrorCode> {
        login_flags(fake, "siswa-a", PASSWORD, Some("perangkat-b"), SID2, flags)
            .await
            .err()
            .map(|err| err.code())
    }

    /// Jenis permintaan yang dibuat.
    fn requested(fake: &Fake) -> Vec<DeviceRequestKind> {
        lock(&fake.admissions)
            .iter()
            .filter_map(|admission| match admission {
                SessionAdmission::Refuse {
                    request: Some(request),
                } => {
                    assert_eq!(request.exam, EXAM);
                    assert_eq!(request.student, STUDENT);
                    assert_eq!(request.device_id, "perangkat-b");
                    assert_eq!(
                        request.previous_device_label.as_deref(),
                        Some("Chrome · Windows")
                    );
                    assert_eq!(request.ip, Some(IP));
                    Some(request.kind)
                }
                _ => None,
            })
            .collect()
    }

    /// `device_event` yang dikirim: jenis dan ujian kanalnya.
    fn notices(fake: &Fake) -> Vec<(DeviceEventKind, Option<ExamId>)> {
        lock(&fake.published)
            .iter()
            .filter_map(|event| match event {
                Event::Device { exam, notice } => Some((notice.kind, *exam)),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn pindah_perangkat_saat_ujian_meminta_izin_walau_perangkat_lama_offline() {
        // Klaim akan berhasil: perangkat lama tidak terhubung. Kunci ujian tetap berlaku.
        let fake = student(Some(true), None);
        assert_eq!(
            from_b(&fake, MANUAL).await,
            Some(ErrorCode::DeviceApprovalPending)
        );
        assert_eq!(requested(&fake), vec![DeviceRequestKind::DeviceChange]);
        assert_eq!(
            notices(&fake),
            vec![
                (DeviceEventKind::ApprovalRequested, Some(EXAM)),
                (DeviceEventKind::ApprovalRequested, None)
            ]
        );
        assert!(fake.active().is_empty());
        assert!(fake.calls().is_empty(), "tidak ada klaim tanpa izin");
        assert_eq!(
            *lock(&fake.login_failures),
            vec![failure(LoginOutcome::DeviceApprovalPending, "perangkat-b")]
        );
    }

    /// Password diganti di antara pencocokan dan pembuatan sesi (AUTH-10).
    #[tokio::test]
    async fn password_yang_diganti_di_tengah_login_ditolak() {
        let fake = student(None, None);
        lock(&fake.devices).password = Some(PasswordStamp::new("hash-baru"));
        assert_eq!(
            from_b(&fake, MANUAL).await,
            Some(ErrorCode::InvalidCredentials)
        );
        assert!(lock(&fake.admissions).is_empty());
        assert_eq!(format!("{:?}", stamp()), "PasswordStamp(..)");
    }

    #[tokio::test]
    async fn perangkat_ujian_yang_sama_atau_dilepas_staf_tidak_butuh_izin() {
        let fake = student(Some(true), None);
        login(&fake, "siswa-a", PASSWORD)
            .await
            .expect("perangkat ujian");
        assert!(notices(&fake).is_empty());

        let released = student(Some(true), None);
        lock(&released.devices).last = None;
        assert_eq!(from_b(&released, MANUAL).await, None);

        // Di luar ujian, perangkat lain boleh selama yang lama tidak terhubung.
        for in_progress in [None, Some(false)] {
            assert_eq!(from_b(&student(in_progress, None), MANUAL).await, None);
        }
    }

    #[tokio::test]
    async fn menunggu_tidak_membuat_permintaan_kedua_dan_percobaan_ulang_tidak_dicatat() {
        let pending = Some(request(DeviceRequestStatus::Pending));
        for (in_progress, claim, expected) in [
            (true, Claimed::Ok, ErrorCode::DeviceApprovalPending),
            (false, Claimed::AccountInUse, ErrorCode::LoginResetPending),
        ] {
            let fake = student(Some(in_progress), pending.clone());
            *lock(&fake.claim) = Some(claim);
            for flags in [RETRY, RETRY, RESET] {
                assert_eq!(from_b(&fake, flags).await, Some(expected));
            }
            assert!(requested(&fake).is_empty());
            assert!(notices(&fake).is_empty());
            assert_eq!(lock(&fake.login_failures).len(), 1, "hanya login manual");
        }
    }

    #[tokio::test]
    async fn izin_disetujui_dipakai_dan_mengabarkan_staf() {
        for (in_progress, claim, mode) in [
            (true, Claimed::Ok, "ApprovedChange"),
            (false, Claimed::AccountInUse, "ApprovedReset"),
        ] {
            let approved = Some(request(DeviceRequestStatus::Approved));
            let fake = student(Some(in_progress), approved);
            *lock(&fake.claim) = Some(claim);
            assert_eq!(from_b(&fake, RETRY).await, None);
            assert_eq!(
                *lock(&fake.admissions),
                vec![SessionAdmission::Enter {
                    used: Some(REQUEST)
                }]
            );
            assert_eq!(
                fake.calls().last(),
                Some(&format!("claim {SID2} perangkat-b {mode}"))
            );
            assert_eq!(
                notices(&fake),
                vec![
                    (DeviceEventKind::Switched, Some(EXAM)),
                    (DeviceEventKind::Switched, None)
                ]
            );
        }
    }

    #[tokio::test]
    async fn izin_terpakai_atau_kedaluwarsa_tidak_menghalangi_permintaan_berikutnya() {
        let approved = request(DeviceRequestStatus::Approved);
        for spent in [
            DeviceRequest {
                used: true,
                ..approved.clone()
            },
            DeviceRequest {
                expired: true,
                ..approved
            },
        ] {
            let fake = student(Some(true), Some(spent));
            // Percobaan ulang otomatis tidak pernah meminta; halaman menawarkan reset login.
            assert_eq!(from_b(&fake, RETRY).await, Some(ErrorCode::AccountInUse));
            assert!(requested(&fake).is_empty());
            assert_eq!(
                from_b(&fake, RESET).await,
                Some(ErrorCode::DeviceApprovalPending)
            );
            assert_eq!(requested(&fake), vec![DeviceRequestKind::DeviceChange]);
        }
    }

    #[tokio::test]
    async fn penolakan_pengawas_sampai_ke_halaman_yang_menunggu() {
        for (reason, expected) in [
            (Some("Kembali ke komputer 12"), "Kembali ke komputer 12"),
            (None, ""),
        ] {
            let rejected = DeviceRequest {
                reason: reason.map(str::to_owned),
                ..request(DeviceRequestStatus::Rejected)
            };
            let fake = student(Some(true), Some(rejected));
            let err = login_flags(&fake, "siswa-a", PASSWORD, Some("perangkat-b"), SID2, RETRY)
                .await
                .expect_err("ditolak");
            assert_eq!(err.code(), ErrorCode::DeviceRequestRejected);
            assert_eq!(err.public_details(), json!({ "reason": expected }));
            assert!(requested(&fake).is_empty());
            // Login manual sesudahnya boleh meminta lagi.
            assert_eq!(
                from_b(&fake, MANUAL).await,
                Some(ErrorCode::DeviceApprovalPending)
            );
            assert_eq!(requested(&fake), vec![DeviceRequestKind::DeviceChange]);
        }
    }

    #[tokio::test]
    async fn reset_login_hanya_bila_diminta_dan_ada_ujian_hari_itu() {
        let fake = student(Some(false), None);
        *lock(&fake.claim) = Some(Claimed::AccountInUse);
        assert_eq!(from_b(&fake, MANUAL).await, Some(ErrorCode::AccountInUse));
        assert!(requested(&fake).is_empty());
        assert_eq!(
            from_b(&fake, RESET).await,
            Some(ErrorCode::LoginResetPending)
        );
        assert_eq!(requested(&fake), vec![DeviceRequestKind::LoginReset]);
        assert_eq!(
            notices(&fake),
            vec![
                (DeviceEventKind::AccountInUse, Some(EXAM)),
                (DeviceEventKind::AccountInUse, None),
                (DeviceEventKind::ResetRequested, Some(EXAM)),
                (DeviceEventKind::ResetRequested, None),
            ]
        );
        // Lonceng mendapat satu notifikasi per kejadian, tersimpan sebelum event-nya dikirim.
        let stored = |sent, kind| {
            let notification = NewNotification {
                exam: Some(EXAM),
                student: Some(STUDENT),
                participant: None,
                notice: Notice::Device {
                    kind,
                    device_label: None,
                    previous_device_label: Some("Chrome · Windows".to_owned()),
                },
            };
            (sent, notification)
        };
        assert_eq!(
            *lock(&fake.stored),
            [
                stored(0, DeviceEventKind::AccountInUse),
                stored(2, DeviceEventKind::ResetRequested)
            ]
        );

        let without_exam = student(None, None);
        *lock(&without_exam.claim) = Some(Claimed::AccountInUse);
        assert_eq!(
            from_b(&without_exam, RESET).await,
            Some(ErrorCode::LoginResetUnavailable)
        );
        assert!(notices(&without_exam).is_empty());
        assert_eq!(
            from_b(&without_exam, MANUAL).await,
            Some(ErrorCode::AccountInUse)
        );
        assert_eq!(
            notices(&without_exam),
            vec![(DeviceEventKind::AccountInUse, None)],
            "tanpa ujian hanya ke kanal staf"
        );
        // Percobaan berulang dalam semenit tidak dikabarkan lagi.
        *lock(&without_exam.notice_due) = false;
        from_b(&without_exam, MANUAL).await;
        assert_eq!(notices(&without_exam).len(), 1);
        assert_eq!(lock(&without_exam.stored).len(), 1);
    }

    #[tokio::test]
    async fn password_salah_tidak_membuka_status_permintaan() {
        let fake = student(Some(true), None);
        assert_eq!(
            code(login_flags(&fake, "siswa-a", "salah", Some("perangkat-b"), SID2, RESET).await),
            ErrorCode::InvalidCredentials
        );
        assert!(lock(&fake.admissions).is_empty());
        assert!(notices(&fake).is_empty());
    }

    #[tokio::test]
    async fn yang_tidak_dicatat_sebagai_login_gagal() {
        let fake = Fake::new(UserStatus::Active);
        // Username tidak dikenal: isinya bisa password yang salah ketik (Q-054).
        login(&fake, "tidak-ada", PASSWORD)
            .await
            .expect_err("gagal");
        // Input berbentuk hash tidak diverifikasi (SEC-009).
        let hash = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA";
        login(&fake, "siswa-a", hash).await.expect_err("gagal");
        // Validasi dan galat internal bukan keputusan autentikasi.
        login_with(&fake, "siswa-a", PASSWORD, None, SID)
            .await
            .expect_err("validasi");
        *lock(&fake.claim) = None;
        login(&fake, "siswa-a", PASSWORD)
            .await
            .expect_err("internal");
        assert!(lock(&fake.login_failures).is_empty());

        // Akun terkunci: password tidak diperiksa.
        let locked = Fake::new(UserStatus::Active);
        for _ in 0..5 {
            login(&locked, "tidak-ada", "x").await.expect_err("gagal");
        }
        lock(&locked.failures).insert("siswa-a".to_owned(), 5);
        login(&locked, "siswa-a", PASSWORD)
            .await
            .expect_err("terkunci");
        assert!(lock(&locked.login_failures).is_empty());
    }

    #[tokio::test]
    async fn password_tidak_masuk_catatan_login() {
        let fake = Fake::with_role(UserRole::Guru, UserStatus::Active);
        login_with(&fake, "siswa-a", "salah-ketik-rahasia", None, SID)
            .await
            .expect_err("gagal");
        login_with(&fake, "siswa-a", PASSWORD, None, SID2)
            .await
            .expect("login");
        let written = format!("{:?} {:?}", lock(&fake.login_failures), lock(&fake.created));
        assert!(!written.contains("salah-ketik-rahasia"));
        assert!(!written.contains(PASSWORD));
    }

    fn presented(hash: &str) -> PresentedRefresh {
        PresentedRefresh {
            session: SID,
            hash: hash.to_owned(),
        }
    }

    fn next(hash: &str) -> RotatedRefresh {
        RotatedRefresh {
            hash: hash.to_owned(),
            ttl: Duration::from_secs(60),
        }
    }

    #[tokio::test]
    async fn refresh_merotasi_dan_token_lama_mencabut_sesi() {
        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        let sessions = sessions(&fake);

        sessions
            .refresh(T, presented("h1"), next("h2"), ACCESS_TTL)
            .await
            .expect("rotasi");
        assert_eq!(
            fake.state(SID).map(|s| s.refresh_hash),
            Some("h2".to_owned())
        );
        sessions.ensure_active(T, SID).await.expect("masih aktif");
        // Kunci `SessionRegistry` siswa ikut diperpanjang (ADR-0008).
        assert_eq!(fake.calls().last(), Some(&format!("extend {SID}")));
        let calls = fake.calls().len();

        let reused = sessions
            .refresh(T, presented("h1"), next("h3"), ACCESS_TTL)
            .await;
        assert_eq!(code(reused), ErrorCode::SessionRevoked);
        assert_eq!(
            fake.calls().len(),
            calls,
            "refresh yang ditolak tidak memperpanjang"
        );
        // Token terbaru pun ikut tidak berlaku, begitu juga access token sesi itu.
        assert_eq!(
            code(
                sessions
                    .refresh(T, presented("h2"), next("h4"), ACCESS_TTL)
                    .await
            ),
            ErrorCode::SessionRevoked
        );
        assert_eq!(
            code(sessions.ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );
    }

    #[tokio::test]
    async fn refresh_ditolak_untuk_sesi_tak_ada_atau_akun_tidak_aktif() {
        let fake = Fake::new(UserStatus::Active);
        let sessions = sessions(&fake);
        assert_eq!(
            code(
                sessions
                    .refresh(T, presented("h1"), next("h2"), ACCESS_TTL)
                    .await
            ),
            ErrorCode::SessionRevoked
        );

        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        for (_, state) in lock(&fake.sessions).iter_mut() {
            state.account.status = UserStatus::BlockedViolation;
        }
        assert_eq!(
            code(
                sessions
                    .refresh(T, presented("h1"), next("h2"), ACCESS_TTL)
                    .await
            ),
            ErrorCode::SessionRevoked
        );
        assert!(fake.state(SID).is_some_and(|s| s.revoked));
        assert_eq!(
            *lock(&fake.marked),
            Some(vec![SID]),
            "access token ikut ditolak"
        );
        assert!(!fake.calls().iter().any(|c| c.starts_with("extend")));
    }

    #[tokio::test]
    async fn refresh_staf_tidak_menyentuh_registry() {
        let fake = Fake::with_role(UserRole::Guru, UserStatus::Active);
        login_with(&fake, "siswa-a", PASSWORD, None, SID)
            .await
            .expect("login staf");
        sessions(&fake)
            .refresh(T, presented("h1"), next("h2"), ACCESS_TTL)
            .await
            .expect("rotasi");
        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn logout_mencabut_melepas_registry_dan_pemeriksaan_jatuh_ke_database() {
        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        let sessions = sessions(&fake);
        sessions.ensure_active(T, SID).await.expect("aktif");

        sessions
            .logout(T, USER, SID, Duration::from_secs(60))
            .await
            .expect("logout");
        assert_eq!(
            code(sessions.ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );
        // Logout biasa tidak mendapat kelonggaran simpan jawaban (Q-151).
        assert_eq!(
            code(sessions.ensure_can_save_answers(T, SID).await),
            ErrorCode::SessionRevoked
        );
        assert_eq!(fake.calls().last(), Some(&format!("release_if {SID}")));

        // Dragonfly tidak terbaca: keputusan dari PostgreSQL.
        *lock(&fake.marked) = None;
        assert_eq!(
            code(sessions.ensure_active(T, SID).await),
            ErrorCode::SessionRevoked
        );
    }

    fn end(fake: &Fake) -> EndStudentSessions<Fake, Fake, Fake, Fake> {
        EndStudentSessions::new(fake.clone(), fake.clone(), notice(fake))
    }

    #[tokio::test]
    async fn keluarkan_sesi_lama_mencabut_semua_sesi_siswa() {
        let fake = Fake::new(UserStatus::Active);
        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        end(&fake).execute(T, USER, None).await.expect("keluarkan");

        assert!(fake.active().is_empty());
        assert_eq!(fake.calls().last().map(String::as_str), Some("release"));
        assert_eq!(*lock(&fake.marked), Some(vec![SID]));
        assert_eq!(
            *lock(&fake.published),
            vec![Event::ForceLogout {
                user: USER,
                session: SID
            }]
        );
    }

    #[tokio::test]
    async fn keluarkan_sesi_lama_hanya_untuk_siswa_dan_gagal_tertutup() {
        let other = UserId::from_uuid(Uuid::from_u128(0x99));
        let fake = Fake::new(UserStatus::Active);
        assert_eq!(
            code(end(&fake).execute(T, other, None).await),
            ErrorCode::NotFound
        );

        let staff = Fake::with_role(UserRole::Guru, UserStatus::Active);
        login_with(&staff, "siswa-a", PASSWORD, None, SID)
            .await
            .expect("login staf");
        assert_eq!(
            code(end(&staff).execute(T, USER, None).await),
            ErrorCode::NotFound
        );
        assert_eq!(staff.active(), vec![SID]);

        // Dragonfly tidak tersedia: sesi tidak dicabut, tidak ada event.
        login(&fake, "siswa-a", PASSWORD).await.expect("login");
        *lock(&fake.claim) = None;
        assert_eq!(
            code(end(&fake).execute(T, USER, None).await),
            ErrorCode::InternalError
        );
        assert_eq!(fake.active(), vec![SID]);
        assert!(lock(&fake.published).is_empty());
    }

    #[test]
    fn amplop_force_logout() {
        let event = Event::ForceLogout {
            user: USER,
            session: SID,
        };
        assert_eq!(event.kind(), "force_logout");
        assert_eq!(event.topic(), format!("user:{USER}"));
        assert_eq!(
            event.data(),
            serde_json::json!({ "session_id": SID.to_string() })
        );
    }
}
