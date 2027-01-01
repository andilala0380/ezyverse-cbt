//! Grup action dan mode kebijakan Cedar (BE §9.6, §9.7; PRD 3.5, 3.8; Q-065..Q-067, Q-069).
//!
//! Grup action dihasilkan dari katalog izin, sehingga skema Cedar (`policies/schema.cedarschema`,
//! dibuat `cargo xtask gen-cedar-schema`) selalu sama dengan [`PERMISSIONS`].

use super::AuthzError;
use super::catalog::{PERMISSIONS, PROCTORING, PermissionDef};

/// Grup action Cedar (bukan izin). Sebuah izin boleh menjadi anggota beberapa grup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionGroup {
    /// Simpan jawaban dan submit ujian yang sedang berjalan; dikecualikan ABAC-03.
    ExamRuntimeWrites,
    /// Aksi pengawasan: semua izin bercakupan [`PROCTORING`] (ABAC-05, Q-065).
    ProctoringActions,
    /// Mengubah paket soal, ujian, dan hasil (ABAC-02, Q-065).
    OwnedContentWrites,
    /// Semua izin tulis; yang dibatasi ABAC-03 saat tenant ditangguhkan (Q-066).
    TenantWrites,
    /// Izin hapus data (ABAC-04, Q-067).
    DataDeletes,
}

const EXAM_RUNTIME_WRITES: &[&str] = &["answers:save", "exams:submit"];
const OWNED_CONTENT_WRITES: &[&str] = &[
    "questions:update",
    "questions:delete",
    "exams:update",
    "exams:delete",
    "results:grade",
    "results:recalculate",
];
const DATA_DELETES: &[&str] = &["questions:delete", "exams:delete"];

impl ActionGroup {
    pub const ALL: [Self; 5] = [
        Self::ExamRuntimeWrites,
        Self::ProctoringActions,
        Self::OwnedContentWrites,
        Self::TenantWrites,
        Self::DataDeletes,
    ];

    /// Nama entitas action grup di skema Cedar.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ExamRuntimeWrites => "exam_runtime_writes",
            Self::ProctoringActions => "proctoring_actions",
            Self::OwnedContentWrites => "owned_content_writes",
            Self::TenantWrites => "tenant_writes",
            Self::DataDeletes => "data_deletes",
        }
    }

    pub fn contains(self, def: &PermissionDef) -> bool {
        match self {
            Self::ExamRuntimeWrites => EXAM_RUNTIME_WRITES.contains(&def.key),
            Self::ProctoringActions => def.scopes == PROCTORING,
            Self::OwnedContentWrites => OWNED_CONTENT_WRITES.contains(&def.key),
            Self::TenantWrites => !is_read(def.key),
            Self::DataDeletes => DATA_DELETES.contains(&def.key),
        }
    }

    pub fn members(self) -> impl Iterator<Item = &'static PermissionDef> {
        PERMISSIONS.iter().filter(move |def| self.contains(def))
    }

    /// Grup yang memuat `def`.
    pub fn of(def: &PermissionDef) -> impl Iterator<Item = Self> + '_ {
        Self::ALL
            .into_iter()
            .filter(move |group| group.contains(def))
    }
}

/// Izin baca (Q-066): `*:view`, `exams:monitor`, dan `access:review`. Selain itu izin tulis,
/// termasuk `exams:take`.
pub fn is_read(key: &str) -> bool {
    key.ends_with(":view") || key == "exams:monitor" || key == "access:review"
}

text_enum!(AuthzError;
    /// Mode kebijakan per tenant (BE §9.7, PRD 3.8; `authz_policies.mode`).
    PolicyMode, "mode", {
        Off => "off",
        Shadow => "shadow",
        Enforce => "enforce",
    }
);

text_enum!(AuthzError;
    /// Ujian yang diawasi penugasan bercakupan sekolah (PRD 3.3; `tenant_settings.proctor_scope`).
    ProctorScope, "proctor_scope", {
        AllExams => "all_exams",
        AssignedOnly => "assigned_only",
    }
);

/// Kebijakan dasar RBAC; selalu ditegakkan dan tidak punya mode.
pub const BASE_POLICY: &str = "BASE";

/// ABAC-01, ditegakkan di Rust sebelum Cedar (BE §9.6).
pub const TENANT_MATCH_POLICY: &str = "ABAC-01";

/// ABAC-03; penolakannya dijawab `tenant_suspended` (Q-066).
pub const TENANT_SUSPENDED_POLICY: &str = "ABAC-03";

/// Kebijakan yang modenya terkunci `enforce` (BE §9.7).
pub const LOCKED_POLICIES: &[&str] = &["ABAC-01", "ABAC-02", "ABAC-03", "ABAC-04"];

pub fn is_locked(policy_id: &str) -> bool {
    LOCKED_POLICIES.contains(&policy_id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::authz::catalog::permission;

    fn keys(group: ActionGroup) -> BTreeSet<&'static str> {
        group.members().map(|def| def.key).collect()
    }

    #[test]
    fn anggota_grup_ada_di_katalog() {
        for list in [EXAM_RUNTIME_WRITES, OWNED_CONTENT_WRITES, DATA_DELETES] {
            for key in list {
                assert!(permission(key).is_some(), "{key}");
            }
        }
    }

    #[test]
    fn grup_pengawasan_berisi_12_izin_bercakupan_pengawasan() {
        let proctoring = keys(ActionGroup::ProctoringActions);
        assert_eq!(proctoring.len(), 12);
        for key in [
            "exams:monitor",
            "participants:force_submit",
            "devices:decide",
        ] {
            assert!(proctoring.contains(key), "{key}");
        }
        assert!(!proctoring.contains("exams:view"));
    }

    #[test]
    fn grup_tulis_tenant_mengikuti_q_066() {
        let writes = keys(ActionGroup::TenantWrites);
        for key in [
            "exams:take",
            "answers:save",
            "exams:submit",
            "access:manage",
        ] {
            assert!(writes.contains(key), "{key}");
        }
        for key in ["exams:view", "exams:monitor", "access:review", "audit:view"] {
            assert!(!writes.contains(key), "{key}");
        }
        // Simpan jawaban dan submit adalah tulis yang dikecualikan ABAC-03 lewat grupnya sendiri.
        assert!(keys(ActionGroup::ExamRuntimeWrites).is_subset(&writes));
    }

    #[test]
    fn grup_hapus_dan_konten_milik() {
        assert_eq!(
            keys(ActionGroup::DataDeletes),
            BTreeSet::from(["questions:delete", "exams:delete"])
        );
        assert_eq!(keys(ActionGroup::OwnedContentWrites).len(), 6);
    }

    #[test]
    fn kebijakan_terkunci() {
        for id in ["ABAC-01", "ABAC-02", "ABAC-03", "ABAC-04"] {
            assert!(is_locked(id));
        }
        assert!(!is_locked("ABAC-05"));
        assert!(!is_locked(BASE_POLICY));
        assert_eq!(PolicyMode::parse("shadow"), Ok(PolicyMode::Shadow));
        assert!(PolicyMode::parse("audit").is_err());
    }
}
