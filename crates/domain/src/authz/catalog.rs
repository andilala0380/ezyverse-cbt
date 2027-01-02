//! Katalog izin v2.0, peran sistem, dan pemetaan izin kasar v1.x (BE §9.1, §9.2; PRD 3.2, 3.3,
//! 3.9). Daftar ditetapkan tugas F0-12 dan disetujui pemilik produk; tidak ada izin di luar
//! [`PERMISSIONS`].
//!
//! `ezcbt-migrator` menyinkronkan [`PERMISSIONS`] ke tabel `permissions`. Menghapus izin dari
//! katalog wajib disertai migrasi yang membersihkan `role_permissions`.

use std::collections::BTreeSet;

use super::ResourceKind;
use super::ScopeType::{self, Class, Exam, ExamRoom, ExamSession, Subject, Tenant};
use super::Sensitivity::{self, Locked, Normal, Sensitive};
use crate::identity::UserRole;

/// Satu izin katalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionDef {
    /// Pola `modul:aksi` (PRD 3.3).
    pub key: &'static str,
    pub sensitivity: Sensitivity,
    /// Cakupan penugasan yang sah untuk izin ini.
    pub scopes: &'static [ScopeType],
    /// Jenis sumber daya action Cedar (`appliesTo`, Q-065); lebih dari satu bila tindakannya juga
    /// berlaku untuk seluruh ujian (ADR-0029).
    pub resources: &'static [ResourceKind],
}

const fn p(
    key: &'static str,
    sensitivity: Sensitivity,
    scopes: &'static [ScopeType],
    resources: &'static [ResourceKind],
) -> PermissionDef {
    PermissionDef {
        key,
        sensitivity,
        scopes,
        resources,
    }
}

const ON_TENANT: &[ResourceKind] = &[ResourceKind::Tenant];
const ON_USER: &[ResourceKind] = &[ResourceKind::User];
const ON_PACKAGE: &[ResourceKind] = &[ResourceKind::QuestionPackage];
const ON_EXAM: &[ResourceKind] = &[ResourceKind::Exam];
const ON_PARTICIPANT: &[ResourceKind] = &[ResourceKind::Participant];
const ON_PARTICIPANT_OR_EXAM: &[ResourceKind] = &[ResourceKind::Participant, ResourceKind::Exam];

const TENANT: &[ScopeType] = &[Tenant];
const TENANT_CLASS: &[ScopeType] = &[Tenant, Class];
const AUTHORING: &[ScopeType] = &[Tenant, Subject];
const EXAM_OWNED: &[ScopeType] = &[Tenant, Exam, Subject];
const EXAM_READ: &[ScopeType] = &[Tenant, Exam, Class, Subject];
/// Cakupan izin pengawasan; izin bercakupan ini membentuk grup `proctoring_actions` (Q-065).
pub const PROCTORING: &[ScopeType] = &[Tenant, Exam, ExamSession, ExamRoom];

/// Izin yang dirujuk deklarasi rute `.perm(…)` (BE §9.9). Setiap izin didefinisikan sekali di sini
/// dan dipakai juga di [`PERMISSIONS`], sehingga kunci tidak tersalin dan tidak dicari saat runtime.
pub mod perm {
    use super::{
        AUTHORING, EXAM_OWNED, EXAM_READ, Locked, Normal, ON_EXAM, ON_PACKAGE, ON_PARTICIPANT,
        ON_PARTICIPANT_OR_EXAM, ON_TENANT, ON_USER, PROCTORING, PermissionDef, Sensitive, TENANT,
        TENANT_CLASS, p,
    };

    pub const ACCESS_REVIEW: &PermissionDef = &p("access:review", Normal, TENANT, ON_TENANT);
    pub const ACCESS_MANAGE: &PermissionDef = &p("access:manage", Locked, TENANT, ON_TENANT);
    pub const USERS_VIEW: &PermissionDef = &p("users:view", Normal, TENANT, ON_TENANT);
    pub const USERS_MANAGE: &PermissionDef = &p("users:manage", Sensitive, TENANT, ON_TENANT);
    pub const ACCOUNTS_UNLOCK: &PermissionDef = &p("accounts:unlock", Normal, TENANT, ON_USER);
    pub const CREDENTIALS_RESET: &PermissionDef =
        &p("credentials:reset", Sensitive, TENANT_CLASS, ON_USER);
    pub const CREDENTIALS_DECRYPT: &PermissionDef =
        &p("credentials:decrypt", Locked, TENANT_CLASS, ON_USER);
    pub const MASTER_VIEW: &PermissionDef = &p("master:view", Normal, TENANT, ON_TENANT);
    pub const MASTER_MANAGE: &PermissionDef = &p("master:manage", Normal, TENANT, ON_TENANT);
    /// Sumber dayanya tenant, karena yang dibuat belum ada (Q-117); dipakai juga untuk upload media.
    pub const QUESTIONS_CREATE: &PermissionDef =
        &p("questions:create", Normal, AUTHORING, ON_TENANT);
    pub const QUESTIONS_VIEW: &PermissionDef = &p("questions:view", Normal, AUTHORING, ON_PACKAGE);
    pub const QUESTIONS_UPDATE: &PermissionDef =
        &p("questions:update", Normal, AUTHORING, ON_PACKAGE);
    pub const QUESTIONS_DELETE: &PermissionDef =
        &p("questions:delete", Normal, AUTHORING, ON_PACKAGE);
    pub const EXAMS_VIEW: &PermissionDef = &p("exams:view", Normal, EXAM_READ, ON_EXAM);
    /// Sumber dayanya tenant, karena ujian yang dibuat belum ada.
    pub const EXAMS_CREATE: &PermissionDef = &p("exams:create", Normal, AUTHORING, ON_TENANT);
    pub const EXAMS_UPDATE: &PermissionDef = &p("exams:update", Normal, EXAM_OWNED, ON_EXAM);
    pub const EXAMS_DELETE: &PermissionDef = &p("exams:delete", Normal, EXAM_OWNED, ON_EXAM);
    pub const EXAMS_MONITOR: &PermissionDef = &p("exams:monitor", Normal, PROCTORING, ON_EXAM);
    pub const VIOLATIONS_VIEW: &PermissionDef = &p("violations:view", Normal, PROCTORING, ON_EXAM);
    pub const EXPORTS_CREATE: &PermissionDef = &p("exports:create", Sensitive, EXAM_READ, ON_EXAM);
    pub const PARTICIPANTS_WARN: &PermissionDef =
        &p("participants:warn", Normal, PROCTORING, ON_PARTICIPANT);
    pub const PARTICIPANTS_EXTEND_TIME: &PermissionDef = &p(
        "participants:extend_time",
        Normal,
        PROCTORING,
        ON_PARTICIPANT_OR_EXAM,
    );
    pub const PARTICIPANTS_UNBLOCK: &PermissionDef =
        &p("participants:unblock", Normal, PROCTORING, ON_PARTICIPANT);
    pub const PARTICIPANTS_REOPEN: &PermissionDef =
        &p("participants:reopen", Normal, PROCTORING, ON_PARTICIPANT);
    pub const PARTICIPANTS_KICK: &PermissionDef =
        &p("participants:kick", Normal, PROCTORING, ON_PARTICIPANT);
    pub const PARTICIPANTS_FORCE_SUBMIT: &PermissionDef = &p(
        "participants:force_submit",
        Sensitive,
        PROCTORING,
        ON_PARTICIPANT,
    );
    /// Siswa mengikuti ujian (daftar dan mulai).
    pub const EXAMS_TAKE: &PermissionDef = &p("exams:take", Normal, TENANT, ON_EXAM);
    pub const ANSWERS_SAVE: &PermissionDef = &p("answers:save", Normal, TENANT, ON_PARTICIPANT);
    pub const EXAMS_SUBMIT: &PermissionDef = &p("exams:submit", Normal, TENANT, ON_PARTICIPANT);
    /// Sumber dayanya ujian: reset login dapat diminta sebelum baris peserta ada (ADR-0022).
    pub const DEVICES_DECIDE: &PermissionDef = &p("devices:decide", Normal, PROCTORING, ON_EXAM);
    pub const STUDENTS_END_SESSION: &PermissionDef =
        &p("students:end_session", Normal, PROCTORING, ON_USER);
    pub const SETTINGS_VIEW: &PermissionDef = &p("settings:view", Normal, TENANT, ON_TENANT);
    pub const SETTINGS_UPDATE: &PermissionDef = &p("settings:update", Sensitive, TENANT, ON_TENANT);
    pub const SETTINGS_SECURITY: &PermissionDef =
        &p("settings:security", Locked, TENANT, ON_TENANT);
}

/// Katalog izin lengkap (40 izin).
pub const PERMISSIONS: &[PermissionDef] = &[
    // Bank soal.
    *perm::QUESTIONS_VIEW,
    *perm::QUESTIONS_CREATE,
    *perm::QUESTIONS_UPDATE,
    *perm::QUESTIONS_DELETE,
    // Ujian.
    *perm::EXAMS_VIEW,
    *perm::EXAMS_CREATE,
    *perm::EXAMS_UPDATE,
    *perm::EXAMS_DELETE,
    // Pengawasan dan administrasi ujian.
    *perm::EXAMS_MONITOR,
    *perm::PARTICIPANTS_WARN,
    *perm::PARTICIPANTS_EXTEND_TIME,
    p("administration:view", Normal, PROCTORING, ON_EXAM),
    p("administration:update", Normal, PROCTORING, ON_EXAM),
    *perm::VIOLATIONS_VIEW,
    // Tindakan proktor.
    *perm::DEVICES_DECIDE,
    *perm::STUDENTS_END_SESSION,
    *perm::PARTICIPANTS_UNBLOCK,
    *perm::PARTICIPANTS_REOPEN,
    *perm::PARTICIPANTS_KICK,
    *perm::PARTICIPANTS_FORCE_SUBMIT,
    // Hasil.
    p("results:view", Normal, EXAM_READ, ON_EXAM),
    p("results:grade", Normal, EXAM_OWNED, ON_EXAM),
    p("results:recalculate", Sensitive, EXAM_OWNED, ON_EXAM),
    *perm::EXPORTS_CREATE,
    // Data master, akun, dan kredensial siswa.
    p("master:view", Normal, TENANT, ON_TENANT),
    p("master:manage", Normal, TENANT, ON_TENANT),
    *perm::ACCOUNTS_UNLOCK,
    *perm::USERS_VIEW,
    *perm::CREDENTIALS_RESET,
    *perm::CREDENTIALS_DECRYPT,
    // Pengaturan sekolah, pengguna, kontrol akses, audit.
    *perm::USERS_MANAGE,
    *perm::SETTINGS_VIEW,
    *perm::SETTINGS_UPDATE,
    *perm::SETTINGS_SECURITY,
    *perm::ACCESS_REVIEW,
    *perm::ACCESS_MANAGE,
    p("audit:view", Normal, TENANT, ON_TENANT),
    // Siswa.
    *perm::EXAMS_TAKE,
    *perm::ANSWERS_SAVE,
    *perm::EXAMS_SUBMIT,
];

/// Izin katalog dengan kunci `key`.
pub fn permission(key: &str) -> Option<&'static PermissionDef> {
    PERMISSIONS.iter().find(|def| def.key == key)
}

/// Izin terkunci pertama (urut kunci) yang berbeda antara izin langsung `current` dan `desired`
/// sebuah peran. Tenant tidak dapat mencabut maupun menambahkan izin terkunci (Q-055, Q-094).
pub fn locked_change<'a>(
    current: &BTreeSet<&'a str>,
    desired: &BTreeSet<&'a str>,
) -> Option<&'a str> {
    current
        .symmetric_difference(desired)
        .copied()
        .find(|key| permission(key).is_some_and(|def| def.sensitivity == Locked))
}

/// Peran sistem (PRD 3.2), di-seed per tenant. Kode peran sama dengan `users.role`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemRoleDef {
    pub role: UserRole,
    /// `roles.name`.
    pub name: &'static str,
    /// Peran yang diwarisi (junior di `role_hierarchy`).
    pub inherits: &'static [UserRole],
    /// Izin bawaan yang diberikan langsung, di luar izin warisan.
    pub permissions: &'static [&'static str],
}

impl SystemRoleDef {
    pub const fn key(&self) -> &'static str {
        self.role.as_str()
    }

    /// Peran yang memuat izin terkunci, langsung atau lewat warisan, sehingga tidak dapat
    /// diwarisi peran kustom (Q-055).
    pub fn is_locked(&self) -> bool {
        effective_permissions(self.role)
            .iter()
            .any(|key| permission(key).is_some_and(|def| def.sensitivity == Locked))
    }
}

const PENGAWAS: SystemRoleDef = SystemRoleDef {
    role: UserRole::Pengawas,
    name: "Pengawas",
    inherits: &[],
    permissions: &[
        "exams:view",
        "exams:monitor",
        "participants:warn",
        "participants:extend_time",
        "administration:view",
        "administration:update",
        "violations:view",
        "master:view",
    ],
};

const PROKTOR: SystemRoleDef = SystemRoleDef {
    role: UserRole::Proktor,
    name: "Proktor",
    inherits: &[UserRole::Pengawas],
    permissions: &[
        "devices:decide",
        "students:end_session",
        "participants:unblock",
        "participants:reopen",
        "participants:kick",
        "participants:force_submit",
    ],
};

const GURU: SystemRoleDef = SystemRoleDef {
    role: UserRole::Guru,
    name: "Guru",
    inherits: &[],
    permissions: &[
        "questions:view",
        "questions:create",
        "questions:update",
        "questions:delete",
        "exams:view",
        "exams:create",
        "exams:update",
        "exams:delete",
        "violations:view",
        "results:view",
        "results:grade",
        "exports:create",
        "master:view",
    ],
};

const KOORDINATOR_KURIKULUM: SystemRoleDef = SystemRoleDef {
    role: UserRole::KoordinatorKurikulum,
    name: "Koordinator Kurikulum",
    inherits: &[UserRole::Guru],
    permissions: &["results:recalculate"],
};

const OPERATOR: SystemRoleDef = SystemRoleDef {
    role: UserRole::Operator,
    name: "Operator",
    inherits: &[UserRole::Proktor, UserRole::KoordinatorKurikulum],
    permissions: &[
        "master:manage",
        "accounts:unlock",
        "users:view",
        "credentials:reset",
        "credentials:decrypt",
    ],
};

const ADMIN_SEKOLAH: SystemRoleDef = SystemRoleDef {
    role: UserRole::AdminSekolah,
    name: "Admin Sekolah",
    inherits: &[UserRole::Operator],
    permissions: &[
        "users:manage",
        "settings:view",
        "settings:update",
        "settings:security",
        "access:review",
        "access:manage",
        "audit:view",
    ],
};

const SISWA: SystemRoleDef = SystemRoleDef {
    role: UserRole::Siswa,
    name: "Siswa",
    inherits: &[],
    permissions: &["exams:take", "answers:save", "exams:submit"],
};

/// Peran sistem, junior sebelum senior.
pub const SYSTEM_ROLES: &[SystemRoleDef] = &[
    PENGAWAS,
    PROKTOR,
    GURU,
    KOORDINATOR_KURIKULUM,
    OPERATOR,
    ADMIN_SEKOLAH,
    SISWA,
];

/// Kunci peran sistem Support (Q-101): satu-satunya peran yang aktif dalam sesi impersonasi
/// (PRD 3.4, DSD). Tidak dapat ditugaskan ke pengguna tenant, izinnya tidak dapat diubah, dan tidak
/// ikut hierarki peran (SSD peran platform ↔ peran tenant).
pub const SUPPORT_ROLE_KEY: &str = "support";

/// `roles.name` peran Support.
pub const SUPPORT_ROLE_NAME: &str = "Support";

/// Izin peran Support: semua izin baca katalog (Q-066, Q-101), urut katalog.
pub fn support_permissions() -> Vec<&'static str> {
    PERMISSIONS
        .iter()
        .map(|def| def.key)
        .filter(|key| super::policy::is_read(key))
        .collect()
}

/// Definisi peran sistem `role`.
pub const fn system_role(role: UserRole) -> &'static SystemRoleDef {
    match role {
        UserRole::Pengawas => &PENGAWAS,
        UserRole::Proktor => &PROKTOR,
        UserRole::Guru => &GURU,
        UserRole::KoordinatorKurikulum => &KOORDINATOR_KURIKULUM,
        UserRole::Operator => &OPERATOR,
        UserRole::AdminSekolah => &ADMIN_SEKOLAH,
        UserRole::Siswa => &SISWA,
    }
}

/// Izin efektif peran sistem: izinnya sendiri ∪ izin semua peran yang diwarisinya (BE §9.2).
pub fn effective_permissions(role: UserRole) -> BTreeSet<&'static str> {
    let mut result = BTreeSet::new();
    let mut pending = vec![role];
    let mut seen = Vec::new();
    while let Some(current) = pending.pop() {
        if seen.contains(&current) {
            continue;
        }
        seen.push(current);
        let def = system_role(current);
        result.extend(def.permissions.iter().copied());
        pending.extend(def.inherits.iter().copied());
    }
    result
}

/// Pemetaan izin kasar v1.x (kolom *Hak* PRD 9) ke izin katalog, untuk ETL (PRD 3.9) dan
/// penulisan rute. `Admin` adalah hak peran Admin pada v1.x, bukan kunci izin.
pub const LEGACY_PERMISSIONS: &[(&str, &[&str])] = &[
    ("master:*", &["master:view", "master:manage"]),
    (
        "exams:edit",
        &[
            "exams:update",
            "participants:warn",
            "participants:extend_time",
            "participants:unblock",
            "participants:reopen",
            "participants:kick",
            "participants:force_submit",
            "devices:decide",
            "students:end_session",
        ],
    ),
    (
        "credentials:reset",
        &["credentials:reset", "accounts:unlock"],
    ),
    (
        "questions:*",
        &[
            "questions:view",
            "questions:create",
            "questions:update",
            "questions:delete",
        ],
    ),
    ("questions:edit", &["questions:create", "questions:update"]),
    (
        "exams:*",
        &["exams:view", "exams:create", "exams:update", "exams:delete"],
    ),
    ("exams:view", &["exams:view", "exams:monitor"]),
    ("violations:view", &["violations:view"]),
    (
        "analytics:*",
        &[
            "results:view",
            "results:grade",
            "results:recalculate",
            "exports:create",
        ],
    ),
    ("analytics:grading", &["results:grade"]),
    (
        "administration:*",
        &["administration:view", "administration:update"],
    ),
    (
        "Admin",
        &[
            "settings:view",
            "settings:update",
            "settings:security",
            "users:view",
            "users:manage",
            "access:review",
            "access:manage",
            "audit:view",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn key_pattern_ok(key: &str) -> bool {
        let part = |s: &str| {
            let mut chars = s.chars();
            chars.next().is_some_and(|c| c.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        };
        matches!(key.split_once(':'), Some((m, a)) if part(m) && part(a))
    }

    fn all_roles() -> [UserRole; 7] {
        [
            UserRole::AdminSekolah,
            UserRole::Operator,
            UserRole::KoordinatorKurikulum,
            UserRole::Guru,
            UserRole::Proktor,
            UserRole::Pengawas,
            UserRole::Siswa,
        ]
    }

    #[test]
    fn konstanta_perm_sama_dengan_entri_katalog() {
        assert_eq!(permission("access:review"), Some(perm::ACCESS_REVIEW));
        assert_eq!(permission("access:manage"), Some(perm::ACCESS_MANAGE));
        assert_eq!(permission("master:view"), Some(perm::MASTER_VIEW));
        assert_eq!(permission("master:manage"), Some(perm::MASTER_MANAGE));
        assert_eq!(permission("questions:create"), Some(perm::QUESTIONS_CREATE));
    }

    #[test]
    fn izin_terkunci_tidak_dapat_dicabut_atau_ditambahkan() {
        let set = |keys: &[&'static str]| keys.iter().copied().collect::<BTreeSet<_>>();
        let admin = set(&["access:manage", "settings:security", "users:manage"]);
        // Izin normal dan sensitif boleh berubah selama izin terkunci tetap.
        assert_eq!(
            locked_change(
                &admin,
                &set(&["access:manage", "settings:security", "audit:view"])
            ),
            None
        );
        // Dicabut.
        assert_eq!(
            locked_change(&admin, &set(&["settings:security", "users:manage"])),
            Some("access:manage")
        );
        // Ditambahkan ke peran yang belum memilikinya.
        assert_eq!(
            locked_change(
                &set(&["exams:view"]),
                &set(&["exams:view", "credentials:decrypt"])
            ),
            Some("credentials:decrypt")
        );
        // Pertama menurut urutan kunci.
        assert_eq!(locked_change(&admin, &set(&[])), Some("access:manage"));
    }

    #[test]
    fn kunci_unik_berpola_modul_aksi_dan_bercakupan() {
        let keys: BTreeSet<_> = PERMISSIONS.iter().map(|def| def.key).collect();
        assert_eq!(keys.len(), PERMISSIONS.len(), "kunci izin ganda");
        assert_eq!(PERMISSIONS.len(), 40);
        for def in PERMISSIONS {
            assert!(
                key_pattern_ok(def.key),
                "{} tidak berpola modul:aksi",
                def.key
            );
            assert!(def.scopes.contains(&ScopeType::Tenant), "{}", def.key);
            let scopes: BTreeSet<_> = def.scopes.iter().map(|s| s.as_str()).collect();
            assert_eq!(scopes.len(), def.scopes.len(), "{}: cakupan ganda", def.key);
        }
    }

    #[test]
    fn contoh_sensitivitas_prd_3_3() {
        let sensitivity = |key| permission(key).map(|def| def.sensitivity);
        for key in ["exams:view", "participants:warn"] {
            assert_eq!(sensitivity(key), Some(Normal), "{key}");
        }
        for key in [
            "participants:force_submit",
            "exports:create",
            "results:recalculate",
        ] {
            assert_eq!(sensitivity(key), Some(Sensitive), "{key}");
        }
        for key in ["credentials:decrypt", "access:manage", "settings:security"] {
            assert_eq!(sensitivity(key), Some(Locked), "{key}");
        }
    }

    #[test]
    fn setiap_peran_akun_punya_definisi_sistem_tunggal() {
        for role in all_roles() {
            let count = SYSTEM_ROLES.iter().filter(|def| def.role == role).count();
            assert_eq!(count, 1, "{}", role.as_str());
        }
        assert_eq!(SYSTEM_ROLES.len(), 7);
    }

    #[test]
    fn izin_peran_sistem_ada_di_katalog_tanpa_duplikat_dan_junior_lebih_dulu() {
        for (index, def) in SYSTEM_ROLES.iter().enumerate() {
            let direct: BTreeSet<_> = def.permissions.iter().collect();
            assert_eq!(direct.len(), def.permissions.len(), "{}", def.key());
            for key in def.permissions {
                assert!(
                    permission(key).is_some(),
                    "{}: {key} di luar katalog",
                    def.key()
                );
            }
            for junior in def.inherits {
                let position = SYSTEM_ROLES.iter().position(|d| d.role == *junior);
                assert!(position.is_some_and(|p| p < index), "{}", def.key());
            }
        }
    }

    #[test]
    fn setiap_izin_dimiliki_peran_sistem() {
        let granted: BTreeSet<_> = SYSTEM_ROLES
            .iter()
            .flat_map(|def| def.permissions.iter().copied())
            .collect();
        let catalog: BTreeSet<_> = PERMISSIONS.iter().map(|def| def.key).collect();
        assert_eq!(granted, catalog);
    }

    #[test]
    fn izin_efektif_mengikuti_hierarki_prd_3_2() {
        let eff = effective_permissions;
        // Proktor ⊇ Pengawas, Koordinator ⊇ Guru, Operator ⊇ Proktor ∪ Koordinator,
        // Admin ⊇ Operator.
        assert!(eff(UserRole::Proktor).is_superset(&eff(UserRole::Pengawas)));
        assert!(eff(UserRole::KoordinatorKurikulum).is_superset(&eff(UserRole::Guru)));
        let operator = eff(UserRole::Operator);
        assert!(operator.is_superset(&eff(UserRole::Proktor)));
        assert!(operator.is_superset(&eff(UserRole::KoordinatorKurikulum)));
        assert!(eff(UserRole::AdminSekolah).is_superset(&operator));

        // Admin Sekolah memegang semua izin staf; Siswa hanya izin ujiannya sendiri.
        let student = eff(UserRole::Siswa);
        assert_eq!(
            student,
            BTreeSet::from(["exams:take", "answers:save", "exams:submit"])
        );
        let staff: BTreeSet<_> = PERMISSIONS
            .iter()
            .map(|def| def.key)
            .filter(|key| !student.contains(key))
            .collect();
        assert_eq!(eff(UserRole::AdminSekolah), staff);
        for role in all_roles() {
            if role != UserRole::Siswa {
                assert!(eff(role).is_disjoint(&student), "{}", role.as_str());
            }
        }

        // Cabang pengawasan tidak menyentuh bank soal; cabang kurikulum tidak memutus perangkat.
        assert!(!eff(UserRole::Proktor).contains("questions:view"));
        assert!(!eff(UserRole::Pengawas).contains("devices:decide"));
        assert!(eff(UserRole::Proktor).contains("participants:force_submit"));
        assert!(!eff(UserRole::KoordinatorKurikulum).contains("devices:decide"));
        assert!(!eff(UserRole::Guru).contains("results:recalculate"));
        assert!(eff(UserRole::KoordinatorKurikulum).contains("results:recalculate"));
        // Operator: data master, Kartu Login, daftar pengguna (lihat), bukan kelola pengguna.
        for key in ["master:manage", "credentials:decrypt", "users:view"] {
            assert!(operator.contains(key), "{key}");
        }
        for key in ["users:manage", "access:manage", "settings:security"] {
            assert!(!operator.contains(key), "{key}");
        }
    }

    #[test]
    fn peran_terkunci_hanya_admin_sekolah_dan_operator() {
        let locked: Vec<_> = SYSTEM_ROLES
            .iter()
            .filter(|def| def.is_locked())
            .map(|def| def.key())
            .collect();
        assert_eq!(locked, ["operator", "admin_sekolah"]);
    }

    #[test]
    fn peran_support_hanya_izin_baca_tanpa_izin_terkunci() {
        let keys = support_permissions();
        assert!(keys.contains(&"exams:view"));
        assert!(keys.contains(&"exams:monitor"));
        assert!(keys.contains(&"access:review"));
        for key in &keys {
            assert!(super::super::policy::is_read(key), "{key}");
            assert!(
                permission(key).is_some_and(|def| def.sensitivity != Locked),
                "{key}"
            );
        }
        let reads = PERMISSIONS
            .iter()
            .filter(|def| super::super::policy::is_read(def.key))
            .count();
        assert_eq!(keys.len(), reads);
        assert!(SYSTEM_ROLES.iter().all(|def| def.key() != SUPPORT_ROLE_KEY));
    }

    #[test]
    fn pemetaan_izin_kasar_hanya_ke_izin_katalog() {
        let coarse: BTreeSet<_> = LEGACY_PERMISSIONS.iter().map(|(key, _)| key).collect();
        assert_eq!(coarse.len(), LEGACY_PERMISSIONS.len());
        for (coarse, fine) in LEGACY_PERMISSIONS {
            assert!(!fine.is_empty(), "{coarse}");
            for key in *fine {
                assert!(
                    permission(key).is_some(),
                    "{coarse} → {key} di luar katalog"
                );
            }
        }
    }
}
