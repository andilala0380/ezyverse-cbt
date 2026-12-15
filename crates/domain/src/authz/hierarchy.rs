//! Jalur pewarisan peran (BE §9.2, §9.10): tinjauan akses menunjukkan dari peran yang ditugaskan
//! turun ke peran mana sebuah izin berasal.

use std::collections::{HashMap, HashSet, VecDeque};

use super::RoleId;

/// Jalur terpendek `from` → … → `to` pada sisi `(senior, junior)`, termasuk kedua ujung; `[from]`
/// bila `from == to`. Junior dikunjungi menurut urutan `edges`, jadi hasilnya deterministik bila
/// pemanggil mengurutkan sisi (misalnya menurut key junior). `None` bila `to` tidak diwarisi `from`.
pub fn shortest_path(edges: &[(RoleId, RoleId)], from: RoleId, to: RoleId) -> Option<Vec<RoleId>> {
    let mut previous: HashMap<RoleId, RoleId> = HashMap::new();
    let mut seen = HashSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(current) = queue.pop_front() {
        if current == to {
            let mut path = vec![current];
            let mut at = current;
            while let Some(&before) = previous.get(&at) {
                path.push(before);
                at = before;
            }
            path.reverse();
            return Some(path);
        }
        for &(senior, junior) in edges {
            if senior == current && seen.insert(junior) {
                previous.insert(junior, current);
                queue.push_back(junior);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn role(n: u128) -> RoleId {
        RoleId::from_uuid(Uuid::from_u128(n))
    }

    #[test]
    fn diri_sendiri_dan_langsung() {
        let edges = [(role(1), role(2))];
        assert_eq!(shortest_path(&edges, role(1), role(1)), Some(vec![role(1)]));
        assert_eq!(
            shortest_path(&edges, role(1), role(2)),
            Some(vec![role(1), role(2)])
        );
    }

    #[test]
    fn bertingkat_dan_arah_senior_ke_junior() {
        let edges = [(role(1), role(2)), (role(2), role(3))];
        assert_eq!(
            shortest_path(&edges, role(1), role(3)),
            Some(vec![role(1), role(2), role(3)])
        );
        assert_eq!(shortest_path(&edges, role(3), role(1)), None);
        assert_eq!(shortest_path(&edges, role(1), role(4)), None);
    }

    #[test]
    fn berlian_terpendek_lalu_urutan_sisi() {
        // 1 → 2 → 4, 1 → 3 → 4, dan 1 → 5 → 6 → 4: jalur dua langkah, lewat sisi yang lebih dulu.
        let edges = [
            (role(1), role(5)),
            (role(1), role(3)),
            (role(1), role(2)),
            (role(2), role(4)),
            (role(3), role(4)),
            (role(5), role(6)),
            (role(6), role(4)),
        ];
        assert_eq!(
            shortest_path(&edges, role(1), role(4)),
            Some(vec![role(1), role(3), role(4)])
        );
    }
}
