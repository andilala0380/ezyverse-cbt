//! Audit log dan riwayat login (PRD AUD-02, AUD-03; Q-050..Q-054).

use crate::identity::UserId;
use crate::platform::PlatformUserId;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuditError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

text_enum!(AuditError;
    /// Kode aksi audit berformat `sumber:aksi` seperti katalog izin (Q-052). Aksi yang dijaga izin
    /// memakai kode izinnya; aksi lain ditambahkan lewat rencana tugas pemakainya. `auth:login`:
    /// login staf berhasil (AUD-02); login siswa hanya di `login_logs`. `access:manage`: perubahan
    /// peran, hierarki, atau penugasan (F0-12).
    AuditAction, "action", {
        AuthLogin => "auth:login",
        AccessManage => "access:manage",
        // Ganti peran aktif sesi (BE §9.4, F0-16).
        AuthSwitchRoles => "auth:switch_roles",
        // Login konsol platform yang gagal (Q-099); hanya di `platform_audit_logs`.
        AuthLoginFailed => "auth:login_failed",
        // Konsol platform (F0-18): tenant, impersonasi (PLT-04), pengguna platform (Q-103), dan
        // penolakan rute platform (Q-100).
        PlatformTenantCreate => "platform:tenant_create",
        PlatformTenantUpdate => "platform:tenant_update",
        PlatformImpersonate => "platform:impersonate",
        PlatformUserAdd => "platform:user_add",
        PlatformUserSetRole => "platform:user_set_role",
        PlatformUserDeactivate => "platform:user_deactivate",
        PlatformForbidden => "platform:forbidden",
        // Paket soal (F1-05.1, Q-125 opsi a): `question_package.created/updated/deleted/shared/
        // copied` ditulis dalam format `sumber:aksi` yang diwajibkan `audit_logs.action`.
        QuestionPackageCreate => "question_package:create",
        QuestionPackageUpdate => "question_package:update",
        QuestionPackageDelete => "question_package:delete",
        QuestionPackageShare => "question_package:share",
        QuestionPackageCopy => "question_package:copy",
        QuestionCreate => "question:create",
        QuestionUpdate => "question:update",
        QuestionDelete => "question:delete",
        PassageCreate => "passage:create",
        PassageUpdate => "passage:update",
        PassageDelete => "passage:delete",
        ExamCreate => "exam:create",
        ExamUpdate => "exam:update",
        ExamDelete => "exam:delete",
        // Tindakan proktor (F2-11.2, Q-158, PRC-12).
        DeviceRequestDecide => "device_request:decide",
        StudentEndSession => "student:end_session",
        // Pengaturan keamanan (SET-02, Q-172); detailnya nilai lama dan baru.
        SettingsSecurity => "settings:security",
        // Profil sekolah (SET-01, Q-184); gambarnya hanya dicatat diganti atau dihapus.
        SettingsUpdate => "settings:update",
        // Ekspor Laporan Pelanggaran (AUD-02, Q-176); detailnya saringan dan jumlah baris.
        ExportsCreate => "exports:create",
        // Akun guru dan staf (F1-03.1, Q-142); detailnya tidak memuat password.
        UserCreate => "user:create",
        UserUpdate => "user:update",
        UserDelete => "user:delete",
        // Buka kunci login siswa atau staf (AUTH-02, Q-181).
        UserUnlock => "user:unlock",
        // Password Kartu Login baru (AUTH-10, Q-182); tidak memuat passwordnya.
        CredentialsReset => "credentials:reset",
        // Password Kartu Login dibuka untuk dicetak (ADM-01, Q-183); tidak memuat passwordnya.
        CredentialsDecrypt => "credentials:decrypt",
    }
);

text_enum!(AuditError;
    /// Hasil login di `login_logs.outcome` (Q-054): `success` atau kode galat BE §7.2 yang
    /// dikembalikan.
    LoginOutcome, "outcome", {
        Success => "success",
        InvalidCredentials => "invalid_credentials",
        AccountBlockedViolation => "account_blocked_violation",
        AccountInUse => "account_in_use",
        DeviceApprovalPending => "device_approval_pending",
        LoginResetPending => "login_reset_pending",
        LoginResetUnavailable => "login_reset_unavailable",
        DeviceRequestRejected => "device_request_rejected",
    }
);

/// Pelaku aksi tenant (`audit_logs.actor_kind`, `actor_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    User(UserId),
    /// Pengguna platform yang sedang impersonasi (PLT-04, F0-18).
    PlatformUser(PlatformUserId),
    /// Job atau proses tanpa pengguna.
    System,
}

impl Actor {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::User(_) => "user",
            Self::PlatformUser(_) => "platform_user",
            Self::System => "system",
        }
    }

    pub const fn id(&self) -> Option<uuid::Uuid> {
        match self {
            Self::User(id) => Some(id.as_uuid()),
            Self::PlatformUser(id) => Some(id.as_uuid()),
            Self::System => None,
        }
    }
}

/// Batas panjang `login_logs.user_agent` dalam karakter (Q-051).
pub const USER_AGENT_MAX_CHARS: usize = 512;

/// Memotong user agent menjadi paling banyak [`USER_AGENT_MAX_CHARS`] karakter.
pub fn truncate_user_agent(value: &str) -> String {
    value.chars().take(USER_AGENT_MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kode_aksi_berformat_sumber_aksi() {
        assert_eq!(AuditAction::AuthLogin.as_str(), "auth:login");
        assert_eq!(AuditAction::parse("auth:login"), Ok(AuditAction::AuthLogin));
        assert!(AuditAction::parse("auth:logout").is_err());
    }

    #[test]
    fn user_agent_dipotong_per_karakter() {
        let long = "é".repeat(USER_AGENT_MAX_CHARS + 10);
        let cut = truncate_user_agent(&long);
        assert_eq!(cut.chars().count(), USER_AGENT_MAX_CHARS);
        assert_eq!(truncate_user_agent("Chrome"), "Chrome");
    }
}
