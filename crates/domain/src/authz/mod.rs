//! Otorisasi: katalog izin, peran sistem, dan cakupan penugasan (PRD 3.2, 3.3; BE §9.1–9.3).

pub mod activation;
pub mod assignment_window;
pub mod catalog;
pub mod constraints;
pub mod exam_coverage;
pub mod hierarchy;
pub mod policy;

/// Jenis sumber daya, sama dengan entitas resource di skema Cedar (BE §9.6, Q-065).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceKind {
    /// Izin tanpa sumber daya tertentu (pengaturan, data master, daftar pengguna).
    Tenant,
    Exam,
    Participant,
    QuestionPackage,
    User,
}

impl ResourceKind {
    pub const ALL: [Self; 5] = [
        Self::Tenant,
        Self::Exam,
        Self::Participant,
        Self::QuestionPackage,
        Self::User,
    ];

    /// Nama tipe entitas Cedar.
    pub const fn entity_type(self) -> &'static str {
        match self {
            Self::Tenant => "Tenant",
            Self::Exam => "Exam",
            Self::Participant => "Participant",
            Self::QuestionPackage => "QuestionPackage",
            Self::User => "User",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthzError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

text_enum!(AuthzError;
    /// Tingkat sensitivitas izin (PRD 3.3, `permissions.sensitivity`).
    Sensitivity, "sensitivity", {
        Normal => "normal",
        Sensitive => "sensitive",
        Locked => "locked",
    }
);

text_enum!(AuthzError;
    /// Cakupan penugasan (BE §9.3, `user_role_assignments.scope_type`).
    ScopeType, "scope_type", {
        Tenant => "tenant",
        Exam => "exam",
        ExamSession => "exam_session",
        ExamRoom => "exam_room",
        Class => "class",
        Subject => "subject",
    }
);

impl ScopeType {
    pub const ALL: [Self; 6] = [
        Self::Tenant,
        Self::Exam,
        Self::ExamSession,
        Self::ExamRoom,
        Self::Class,
        Self::Subject,
    ];
}

id_type!(
    /// `roles.id`.
    RoleId
);

id_type!(
    /// `user_role_assignments.id`.
    RoleAssignmentId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nilai_teks_bolak_balik() {
        for scope in ScopeType::ALL {
            assert_eq!(ScopeType::parse(scope.as_str()), Ok(scope));
        }
        assert_eq!(Sensitivity::parse("locked"), Ok(Sensitivity::Locked));
        assert!(ScopeType::parse("room").is_err());
    }
}
