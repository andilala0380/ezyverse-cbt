//! Lonceng notifikasi staf (PRD NTF-02, NTF-04, NTF-05; Q-173 opsi a, ADR-0032).

use time::Duration;

use crate::anticheat::ViolationKind;
use crate::device::DeviceEventKind;

id_type!(
    /// ID notifikasi (`notifications.id`, UUIDv7): urutan lonceng.
    NotificationId
);

/// Masa simpan notifikasi.
pub const RETENTION: Duration = Duration::days(30);

/// Hitungan belum dibaca berhenti di sini; layar menulisnya "99+".
pub const UNREAD_CAP: u32 = 100;

/// Isi notifikasi menurut jenisnya, dengan nama field event asalnya (PRD 7.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Violation {
        kind: ViolationKind,
        strikes: i64,
        strike_limit: i64,
        /// Pelanggaran ini memblokir peserta.
        blocked: bool,
    },
    Device {
        kind: DeviceEventKind,
        device_label: Option<String>,
        previous_device_label: Option<String>,
    },
    /// *Tindakan Sistem*: `count` peserta dikumpulkan otomatis dalam satu putaran.
    AutoSubmitted { count: u32 },
}
