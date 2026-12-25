//! Batasan RBAC: SSD, DSD, kardinalitas, prasyarat (PRD 3.4; BE §9.5; Q-059..Q-062). Fungsi di sini
//! murni; adapter memuat data dan menjalankannya di dalam transaksi yang terkunci.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use uuid::Uuid;

use super::{AuthzError, RoleId, ScopeType};
use crate::identity::UserRole;

text_enum!(AuthzError;
    /// Nilai `details.constraint` pada galat `constraint_violation` (Q-061). Teks pesan untuk
    /// pengguna ada di i18n frontend.
    ConstraintCode, "constraint", {
        RoleHierarchyCycle => "role_hierarchy_cycle",
        SsdStudentStaff => "ssd_student_staff",
        SsdPackageAuthorProctor => "ssd_package_author_proctor",
        DsdAuditorAdmin => "dsd_auditor_admin",
        DsdImpersonation => "dsd_impersonation",
        // DSD umum saat aktivasi peran (Q-075); `details.constraint_id` menunjuk barisnya.
        Dsd => "dsd",
        SsdPlatformTenant => "ssd_platform_tenant",
        CardinalityMinActive => "cardinality_min_active",
        CardinalityMaxActive => "cardinality_max_active",
        PrerequisiteScope => "prerequisite_scope",
        PrerequisiteActiveStaff => "prerequisite_active_staff",
        // Proteksi akun staf (SET-05, Q-142): akun sendiri dan admin utama.
        SelfAccount => "self_account",
        PrimaryAdmin => "primary_admin",
    }
);

text_enum!(AuthzError;
    /// `sod_constraints.kind`: SSD dicek saat penugasan, DSD saat aktivasi peran (BE §9.5).
    SodKind, "kind", {
        Ssd => "ssd",
        Dsd => "dsd",
    }
);

/// Referensi cakupan sebuah sumber daya, dicocokkan dengan cakupan penugasan (BE §9.3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScopeRefs {
    pub exam_id: Option<Uuid>,
    pub session_slot_id: Option<Uuid>,
    pub room_id: Option<Uuid>,
    pub class_id: Option<Uuid>,
    pub subject_id: Option<Uuid>,
}

/// Cakupan sebuah penugasan beserta kolom referensinya (BE §9.3). Kombinasi kolom yang tidak sah
/// tidak dapat dibentuk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignmentScope {
    Tenant,
    Exam {
        exam_id: Uuid,
    },
    ExamSession {
        exam_id: Uuid,
        session_slot_id: Uuid,
    },
    ExamRoom {
        exam_id: Uuid,
        room_id: Uuid,
    },
    Class {
        class_id: Uuid,
    },
    Subject {
        subject_id: Uuid,
    },
}

impl AssignmentScope {
    pub const fn scope_type(&self) -> ScopeType {
        match self {
            Self::Tenant => ScopeType::Tenant,
            Self::Exam { .. } => ScopeType::Exam,
            Self::ExamSession { .. } => ScopeType::ExamSession,
            Self::ExamRoom { .. } => ScopeType::ExamRoom,
            Self::Class { .. } => ScopeType::Class,
            Self::Subject { .. } => ScopeType::Subject,
        }
    }

    pub const fn exam_id(&self) -> Option<Uuid> {
        match self {
            Self::Exam { exam_id }
            | Self::ExamSession { exam_id, .. }
            | Self::ExamRoom { exam_id, .. } => Some(*exam_id),
            _ => None,
        }
    }

    pub const fn session_slot_id(&self) -> Option<Uuid> {
        match self {
            Self::ExamSession {
                session_slot_id, ..
            } => Some(*session_slot_id),
            _ => None,
        }
    }

    pub const fn room_id(&self) -> Option<Uuid> {
        match self {
            Self::ExamRoom { room_id, .. } => Some(*room_id),
            _ => None,
        }
    }

    pub const fn class_id(&self) -> Option<Uuid> {
        match self {
            Self::Class { class_id } => Some(*class_id),
            _ => None,
        }
    }

    pub const fn subject_id(&self) -> Option<Uuid> {
        match self {
            Self::Subject { subject_id } => Some(*subject_id),
            _ => None,
        }
    }

    /// Cakupan dari kolom `user_role_assignments`; `None` bila kolom referensi yang wajib kosong.
    /// Kolom yang tidak relevan diabaikan (dijaga constraint `CHECK` tabel).
    pub fn from_parts(scope_type: ScopeType, refs: ScopeRefs) -> Option<Self> {
        Some(match scope_type {
            ScopeType::Tenant => Self::Tenant,
            ScopeType::Exam => Self::Exam {
                exam_id: refs.exam_id?,
            },
            ScopeType::ExamSession => Self::ExamSession {
                exam_id: refs.exam_id?,
                session_slot_id: refs.session_slot_id?,
            },
            ScopeType::ExamRoom => Self::ExamRoom {
                exam_id: refs.exam_id?,
                room_id: refs.room_id?,
            },
            ScopeType::Class => Self::Class {
                class_id: refs.class_id?,
            },
            ScopeType::Subject => Self::Subject {
                subject_id: refs.subject_id?,
            },
        })
    }

    /// Penugasan bercakupan ini mencakup sumber daya dengan referensi `res` (BE §9.3).
    pub fn covers(&self, res: &ScopeRefs) -> bool {
        match *self {
            Self::Tenant => true,
            Self::Exam { exam_id } => res.exam_id == Some(exam_id),
            Self::ExamSession {
                exam_id,
                session_slot_id,
            } => res.exam_id == Some(exam_id) && res.session_slot_id == Some(session_slot_id),
            Self::ExamRoom { exam_id, room_id } => {
                res.exam_id == Some(exam_id) && res.room_id == Some(room_id)
            }
            Self::Class { class_id } => res.class_id == Some(class_id),
            Self::Subject { subject_id } => res.subject_id == Some(subject_id),
        }
    }

    /// Cakupan yang hanya boleh diberikan ke akun staf aktif (PRD 3.4, prasyarat).
    pub const fn requires_active_staff(&self) -> bool {
        matches!(self, Self::ExamSession { .. } | Self::ExamRoom { .. })
    }
}

/// Satu baris `sod_constraints` yang aktif (`enabled`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SodRule {
    pub id: Uuid,
    pub kind: SodKind,
    pub role_ids: BTreeSet<RoleId>,
    pub max_count: u32,
}

impl SodRule {
    fn count_in(&self, roles: &BTreeSet<RoleId>) -> usize {
        self.role_ids.intersection(roles).count()
    }
}

/// SSD: aturan pertama yang dilanggar bila pengguna yang memegang `held` (peran berbeda dari
/// penugasan yang belum kedaluwarsa) diberi `role`. Peran yang sudah dipegang tidak menambah
/// hitungan, sehingga cakupan kedua untuk peran yang sama selalu lolos SSD.
pub fn ssd_violation<'a>(
    held: &BTreeSet<RoleId>,
    role: RoleId,
    rules: &'a [SodRule],
) -> Option<&'a SodRule> {
    if held.contains(&role) {
        return None;
    }
    rules.iter().find(|rule| {
        rule.kind == SodKind::Ssd
            && rule.role_ids.contains(&role)
            && rule.count_in(held) >= rule.max_count as usize
    })
}

/// DSD: aturan yang dilanggar bila `active` aktif bersamaan dalam satu sesi (dipakai F0-16).
pub fn dsd_violations<'a>(active: &BTreeSet<RoleId>, rules: &'a [SodRule]) -> Vec<&'a SodRule> {
    rules
        .iter()
        .filter(|rule| rule.kind == SodKind::Dsd && rule.count_in(active) > rule.max_count as usize)
        .collect()
}

/// Satu baris `role_cardinality`. Jumlah aktif dihitung adapter menurut Q-062.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardinalityRule {
    pub min_active: u32,
    pub max_active: Option<NonZeroU32>,
}

impl CardinalityRule {
    /// Pelanggaran akibat perubahan jumlah `before` → `after`. Perubahan yang tidak memperburuk
    /// keadaan selalu lolos, sehingga tenant yang sudah melanggar (misalnya data lama) tetap dapat
    /// memperbaikinya.
    pub fn check(&self, before: u64, after: u64) -> Option<ConstraintCode> {
        if after < before && after < u64::from(self.min_active) {
            return Some(ConstraintCode::CardinalityMinActive);
        }
        let max = self.max_active.map(|m| u64::from(m.get()));
        if after > before && max.is_some_and(|max| after > max) {
            return Some(ConstraintCode::CardinalityMaxActive);
        }
        None
    }
}

/// SSD sistem "Siswa tidak dapat memegang peran staf apa pun" (Q-060): satu pasangan
/// {siswa, peran staf} per peran staf sistem, dengan `max_count = 1`.
pub fn system_ssd_pairs() -> impl Iterator<Item = (UserRole, UserRole)> {
    super::catalog::SYSTEM_ROLES
        .iter()
        .map(|def| def.role)
        .filter(|role| *role != UserRole::Siswa)
        .map(|staff| (UserRole::Siswa, staff))
}

/// Peran baris SSD sistem konflik kepentingan "pembuat paket soal suatu ujian tidak dapat
/// ditugaskan sebagai Pengawas ujian itu" (PRD 3.4; BE §9.5; Q-129). Baris ini satu per tenant,
/// bawaan `enabled = false`, dan dikenali sebagai SSD sistem tanpa peran Siswa. Ia tidak dihitung
/// sebagai SSD peran biasa: bila menyala, penugasan peran Pengawas bercakupan ujian kepada pemilik
/// paket ujian itu ditolak.
pub const CONFLICT_OF_INTEREST_ROLES: (UserRole, UserRole) = (UserRole::Guru, UserRole::Pengawas);

/// Nama batasan (Q-061) sebuah baris `sod_constraints`; `has_student` = `role_ids` memuat peran
/// Siswa. SSD sistem dengan Siswa adalah Siswa ↔ staf (Q-060), tanpa Siswa konflik kepentingan
/// (Q-129); tugas yang menambah jenis lain (P1) menambah pemetaannya.
pub fn sod_constraint_code(
    kind: SodKind,
    is_system: bool,
    has_student: bool,
) -> Option<ConstraintCode> {
    match (kind, is_system, has_student) {
        (SodKind::Ssd, true, true) => Some(ConstraintCode::SsdStudentStaff),
        (SodKind::Ssd, true, false) => Some(ConstraintCode::SsdPackageAuthorProctor),
        _ => None,
    }
}

/// `max_count` SSD sistem.
pub const SYSTEM_SSD_MAX_COUNT: u32 = 1;

/// Kardinalitas sistem: minimal 1 Admin Sekolah aktif, tanpa batas atas bawaan (PRD 3.4, Q-062).
pub const SYSTEM_CARDINALITY: &[(UserRole, CardinalityRule)] = &[(
    UserRole::AdminSekolah,
    CardinalityRule {
        min_active: 1,
        max_active: None,
    },
)];

#[cfg(test)]
mod tests {
    use super::*;

    fn role(n: u128) -> RoleId {
        RoleId::from_uuid(Uuid::from_u128(n))
    }

    const SISWA: u128 = 1;
    const GURU: u128 = 2;
    const PROKTOR: u128 = 3;

    fn rule(kind: SodKind, roles: &[u128], max_count: u32) -> SodRule {
        SodRule {
            id: Uuid::from_u128(100 + roles.iter().sum::<u128>()),
            kind,
            role_ids: roles.iter().map(|&n| role(n)).collect(),
            max_count,
        }
    }

    fn held(roles: &[u128]) -> BTreeSet<RoleId> {
        roles.iter().map(|&n| role(n)).collect()
    }

    fn student_staff() -> Vec<SodRule> {
        vec![
            rule(SodKind::Ssd, &[SISWA, GURU], 1),
            rule(SodKind::Ssd, &[SISWA, PROKTOR], 1),
        ]
    }

    #[test]
    fn ssd_siswa_dan_staf_ditolak_dua_arah() {
        let rules = student_staff();
        let hit = ssd_violation(&held(&[SISWA]), role(GURU), &rules);
        assert_eq!(hit.map(|r| r.id), Some(rules[0].id));
        let hit = ssd_violation(&held(&[PROKTOR]), role(SISWA), &rules);
        assert_eq!(hit.map(|r| r.id), Some(rules[1].id));
    }

    #[test]
    fn ssd_mengizinkan_dua_peran_staf_dan_cakupan_kedua_peran_yang_sama() {
        let rules = student_staff();
        assert_eq!(ssd_violation(&held(&[GURU]), role(PROKTOR), &rules), None);
        assert_eq!(ssd_violation(&held(&[SISWA]), role(SISWA), &rules), None);
        assert_eq!(ssd_violation(&held(&[]), role(GURU), &rules), None);
        // Aturan DSD tidak dicek saat penugasan.
        let dsd = [rule(SodKind::Dsd, &[GURU, PROKTOR], 1)];
        assert_eq!(ssd_violation(&held(&[GURU]), role(PROKTOR), &dsd), None);
    }

    #[test]
    fn dsd_hanya_untuk_kombinasi_aktif_di_atas_max_count() {
        let rules = [
            rule(SodKind::Dsd, &[GURU, PROKTOR], 1),
            rule(SodKind::Ssd, &[SISWA, GURU], 1),
        ];
        let hits = dsd_violations(&held(&[GURU, PROKTOR]), &rules);
        assert_eq!(hits.iter().map(|r| r.id).collect::<Vec<_>>(), [rules[0].id]);
        assert!(dsd_violations(&held(&[GURU]), &rules).is_empty());
        assert!(dsd_violations(&held(&[SISWA, GURU]), &rules).is_empty());
    }

    #[test]
    fn kardinalitas_hanya_menolak_perubahan_yang_memperburuk() {
        let rule = CardinalityRule {
            min_active: 1,
            max_active: NonZeroU32::new(2),
        };
        assert_eq!(rule.check(1, 0), Some(ConstraintCode::CardinalityMinActive));
        assert_eq!(rule.check(2, 1), None);
        assert_eq!(rule.check(2, 3), Some(ConstraintCode::CardinalityMaxActive));
        assert_eq!(rule.check(1, 2), None);
        // Tenant yang sudah di luar batas tetap dapat mendekati batas.
        assert_eq!(rule.check(0, 0), None);
        assert_eq!(rule.check(4, 3), None);
        let unbounded = CardinalityRule {
            min_active: 0,
            max_active: None,
        };
        assert_eq!(unbounded.check(100, 101), None);
        assert_eq!(unbounded.check(1, 0), None);
    }

    #[test]
    fn cakupan_menentukan_kolom_referensi() {
        let (exam, other) = (Uuid::from_u128(7), Uuid::from_u128(8));
        let room = AssignmentScope::ExamRoom {
            exam_id: exam,
            room_id: other,
        };
        assert_eq!(room.scope_type(), ScopeType::ExamRoom);
        assert_eq!((room.exam_id(), room.room_id()), (Some(exam), Some(other)));
        assert_eq!(room.session_slot_id(), None);
        assert!(room.requires_active_staff());
        assert!(!AssignmentScope::Tenant.requires_active_staff());
        assert_eq!(AssignmentScope::Tenant.exam_id(), None);
        let class = AssignmentScope::Class { class_id: other };
        assert_eq!((class.class_id(), class.exam_id()), (Some(other), None));
    }

    #[test]
    fn batasan_sistem_enam_ssd_dan_admin_minimal_satu() {
        let pairs: Vec<_> = system_ssd_pairs().collect();
        assert_eq!(pairs.len(), 6);
        assert!(
            pairs
                .iter()
                .all(|(s, staff)| *s == UserRole::Siswa && *staff != UserRole::Siswa)
        );
        assert_eq!(
            SYSTEM_CARDINALITY,
            [(
                UserRole::AdminSekolah,
                CardinalityRule {
                    min_active: 1,
                    max_active: None
                }
            )]
        );
    }

    #[test]
    fn kode_batasan_q_061() {
        assert_eq!(
            ConstraintCode::SsdStudentStaff.as_str(),
            "ssd_student_staff"
        );
        assert_eq!(
            ConstraintCode::parse("role_hierarchy_cycle"),
            Ok(ConstraintCode::RoleHierarchyCycle)
        );
    }

    #[test]
    fn cakupan_mencakup_sumber_daya_bs_9_3() {
        let (exam, other, slot, room) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        );
        let res = ScopeRefs {
            exam_id: Some(exam),
            session_slot_id: Some(slot),
            room_id: Some(room),
            ..ScopeRefs::default()
        };
        assert!(AssignmentScope::Tenant.covers(&ScopeRefs::default()));
        assert!(AssignmentScope::Exam { exam_id: exam }.covers(&res));
        assert!(!AssignmentScope::Exam { exam_id: other }.covers(&res));
        let session = AssignmentScope::ExamSession {
            exam_id: exam,
            session_slot_id: slot,
        };
        assert!(session.covers(&res));
        assert!(!session.covers(&ScopeRefs {
            exam_id: Some(exam),
            ..ScopeRefs::default()
        }));
        assert!(
            !AssignmentScope::ExamRoom {
                exam_id: other,
                room_id: room
            }
            .covers(&res)
        );
        assert!(!AssignmentScope::Class { class_id: exam }.covers(&res));
        assert!(!AssignmentScope::Subject { subject_id: exam }.covers(&ScopeRefs::default()));
    }

    #[test]
    fn cakupan_dari_kolom_tabel() {
        let exam = Uuid::from_u128(1);
        let refs = ScopeRefs {
            exam_id: Some(exam),
            room_id: Some(exam),
            ..ScopeRefs::default()
        };
        assert_eq!(
            AssignmentScope::from_parts(ScopeType::ExamRoom, refs),
            Some(AssignmentScope::ExamRoom {
                exam_id: exam,
                room_id: exam
            })
        );
        assert_eq!(
            AssignmentScope::from_parts(ScopeType::Tenant, refs),
            Some(AssignmentScope::Tenant)
        );
        assert_eq!(
            AssignmentScope::from_parts(ScopeType::ExamSession, refs),
            None
        );
        assert_eq!(
            AssignmentScope::from_parts(ScopeType::Class, ScopeRefs::default()),
            None
        );
    }
}
