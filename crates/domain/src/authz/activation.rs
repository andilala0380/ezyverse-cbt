//! Aktivasi peran dalam sesi (BE §9.4; PRD 3.3, 3.4; Q-072, Q-074). Murni: adapter memuat peran
//! yang berlaku, pilihan sesi, dan aturan DSD, lalu fungsi ini menentukan peran aktif.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use super::RoleId;
use super::constraints::{SodRule, dsd_violations};

/// Peran yang ditugaskan kepada pengguna dan sedang berlaku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldRole {
    pub id: RoleId,
    pub key: String,
    /// Jumlah junior di `role_closure`, tanpa peran itu sendiri (urutan prioritas, Q-072).
    pub juniors: u32,
}

/// Hasil [`resolve`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activation {
    pub active: BTreeSet<RoleId>,
    /// Ada peran yang belum dipilih pengguna dan tidak diaktifkan karena DSD (BE §9.4).
    pub role_switch_required: bool,
}

/// Urutan prioritas (Q-072): junior terbanyak lebih dulu, seri menurut `key`.
pub fn by_priority(roles: &[HeldRole]) -> Vec<&HeldRole> {
    let mut ordered: Vec<&HeldRole> = roles.iter().collect();
    ordered.sort_by(|a, b| {
        (Reverse(a.juniors), a.key.as_str()).cmp(&(Reverse(b.juniors), b.key.as_str()))
    });
    ordered
}

/// Peran aktif sesi (Q-074): peran yang dipilih aktif (`choices[r] = true`) lebih dulu, lalu peran
/// tanpa pilihan (baru ditugaskan atau belum pernah dipilih), masing-masing menurut prioritas.
/// Peran yang membuat himpunan aktif melanggar DSD dilewati. Peran yang dinonaktifkan pengguna
/// (`false`) tidak pernah aktif. Pilihan untuk peran yang tidak lagi berlaku diabaikan.
pub fn resolve(
    held: &[HeldRole],
    choices: &BTreeMap<RoleId, bool>,
    rules: &[SodRule],
) -> Activation {
    let ordered = by_priority(held);
    let mut active = BTreeSet::new();
    let mut role_switch_required = false;
    let chosen = ordered
        .iter()
        .filter(|role| choices.get(&role.id) == Some(&true));
    let unchosen = ordered
        .iter()
        .filter(|role| !choices.contains_key(&role.id));
    for (role, is_choice) in chosen
        .map(|role| (role, true))
        .chain(unchosen.map(|role| (role, false)))
    {
        let mut next = active.clone();
        next.insert(role.id);
        if dsd_violations(&next, rules).is_empty() {
            active = next;
        } else if !is_choice {
            role_switch_required = true;
        }
    }
    Activation {
        active,
        role_switch_required,
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::authz::constraints::SodKind;

    fn id(n: u128) -> RoleId {
        RoleId::from_uuid(Uuid::from_u128(n))
    }

    fn held(n: u128, key: &str, juniors: u32) -> HeldRole {
        HeldRole {
            id: id(n),
            key: key.to_owned(),
            juniors,
        }
    }

    fn dsd(roles: &[u128]) -> SodRule {
        SodRule {
            id: Uuid::from_u128(0xd5d),
            kind: SodKind::Dsd,
            role_ids: roles.iter().copied().map(id).collect(),
            max_count: 1,
        }
    }

    fn set(roles: &[u128]) -> BTreeSet<RoleId> {
        roles.iter().copied().map(id).collect()
    }

    // Admin (6 junior) > Operator (4) > Guru dan Pengawas (0, urut key).
    fn roles() -> Vec<HeldRole> {
        vec![
            held(3, "pengawas", 0),
            held(1, "admin_sekolah", 6),
            held(4, "guru", 0),
            held(2, "operator", 4),
        ]
    }

    #[test]
    fn prioritas_junior_terbanyak_lalu_key() {
        let held = roles();
        let keys: Vec<&str> = by_priority(&held)
            .iter()
            .map(|role| role.key.as_str())
            .collect();
        assert_eq!(keys, ["admin_sekolah", "operator", "guru", "pengawas"]);
    }

    #[test]
    fn tanpa_dsd_semua_peran_aktif() {
        let activation = resolve(&roles(), &BTreeMap::new(), &[]);
        assert_eq!(activation.active, set(&[1, 2, 3, 4]));
        assert!(!activation.role_switch_required);
    }

    #[test]
    fn dsd_saat_login_mengaktifkan_prioritas_tertinggi() {
        let rules = [dsd(&[2, 4])];
        let activation = resolve(&roles(), &BTreeMap::new(), &rules);
        assert_eq!(activation.active, set(&[1, 2, 3]));
        assert!(activation.role_switch_required);
    }

    #[test]
    fn pilihan_pengguna_didahulukan_dan_yang_dinonaktifkan_tidak_aktif() {
        let rules = [dsd(&[2, 4])];
        let choices =
            BTreeMap::from([(id(4), true), (id(2), false), (id(1), true), (id(3), false)]);
        let activation = resolve(&roles(), &choices, &rules);
        assert_eq!(activation.active, set(&[1, 4]));
        assert!(!activation.role_switch_required);
    }

    #[test]
    fn peran_baru_aktif_kecuali_bentrok_dengan_pilihan() {
        let mut assigned = roles();
        assigned.push(held(5, "proktor", 1));
        let rules = [dsd(&[4, 5])];
        // Pilihan dibuat sebelum Proktor ditugaskan.
        let choices = BTreeMap::from([(id(1), true), (id(2), true), (id(3), true), (id(4), true)]);
        let activation = resolve(&assigned, &choices, &rules);
        assert_eq!(activation.active, set(&[1, 2, 3, 4]));
        assert!(activation.role_switch_required);

        let activation = resolve(&assigned, &choices, &[]);
        assert_eq!(activation.active, set(&[1, 2, 3, 4, 5]));
        assert!(!activation.role_switch_required);
    }

    #[test]
    fn pilihan_yang_kini_melanggar_dsd_baru_dipangkas_menurut_prioritas() {
        let rules = [dsd(&[1, 2])];
        let choices = BTreeMap::from([(id(1), true), (id(2), true)]);
        let both = [held(1, "admin_sekolah", 6), held(2, "operator", 4)];
        let activation = resolve(&both, &choices, &rules);
        assert_eq!(activation.active, set(&[1]));
        // Bukan karena peran yang belum dipilih: pengguna tidak diminta memilih lagi.
        assert!(!activation.role_switch_required);
    }

    #[test]
    fn pilihan_untuk_peran_yang_tidak_berlaku_diabaikan() {
        let choices = BTreeMap::from([(id(9), true)]);
        let activation = resolve(&roles()[..1], &choices, &[]);
        assert_eq!(activation.active, set(&[3]));
    }
}
