//! Pengguna dan peran platform, serta sesi impersonasi (PRD 3.2, 3.4, PLT-04; BE §5.5; F0-18).

use std::time::Duration;

id_type!(
    /// `platform_users.id`.
    PlatformUserId
);

id_type!(
    /// `platform_sessions.id`: sesi login konsol platform (Q-099).
    PlatformSessionId
);

id_type!(
    /// `impersonation_sessions.id` (klaim `imp`, BE §8.3).
    ImpersonationId
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlatformError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

text_enum!(PlatformError;
    /// Peran platform (PRD 3.2, `platform_users.role`). Tidak pernah ada di `roles` tenant (BE §9.2).
    PlatformRole, "role", {
        SuperAdmin => "super_admin_platform",
        Support => "support_platform",
    }
);

impl PlatformRole {
    /// Peran ini memenuhi syarat `required`: Super Admin Platform mewarisi Support Platform
    /// (PRD 3.2, Q-100).
    pub const fn covers(self, required: Self) -> bool {
        matches!(
            (self, required),
            (Self::SuperAdmin, _) | (Self::Support, Self::Support)
        )
    }
}

text_enum!(PlatformError;
    /// `platform_users.status`.
    PlatformUserStatus, "status", {
        Active => "active",
        Inactive => "inactive",
    }
);

/// Umur sesi impersonasi, tidak dapat diperpanjang (PLT-04, Q-101).
pub const IMPERSONATION_DURATION: Duration = Duration::from_secs(60 * 60);

/// Kardinalitas minimal Super Admin Platform aktif (PRD 3.4, Q-103).
pub const MIN_ACTIVE_SUPER_ADMINS: i64 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn super_admin_mewarisi_support() {
        use PlatformRole::{SuperAdmin, Support};
        assert!(SuperAdmin.covers(SuperAdmin));
        assert!(SuperAdmin.covers(Support));
        assert!(Support.covers(Support));
        assert!(!Support.covers(SuperAdmin));
    }

    #[test]
    fn kode_peran_dan_status() {
        assert_eq!(
            PlatformRole::parse("support_platform"),
            Ok(PlatformRole::Support)
        );
        assert!(PlatformRole::parse("support").is_err());
        assert_eq!(
            PlatformUserStatus::parse("inactive"),
            Ok(PlatformUserStatus::Inactive)
        );
    }
}
