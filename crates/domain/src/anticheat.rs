//! Anti-cheat server (PRD AC-02, AC-03, AC-04, AC-06, 8, 9; BE §13.6; Q-134 opsi a).
//!
//! - **Pelanggaran** dihitung sebagai strike sejak `strike_reset_at` peserta; mencapai batas
//!   tenant (`tenant_settings.strike_limit`) memblokir peserta.
//! - **Indikasi fokus** hanya dicatat untuk pengawas, bukan strike, paling banyak
//!   [`FOCUS_INDICATOR_LIMIT`] per peserta.

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AntiCheatError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

text_enum!(AntiCheatError;
    /// Jenis pelanggaran (`exam_violations.type`): keluar layar penuh, tab tersembunyi
    /// (termasuk minimize), dan jendela kehilangan fokus (AC-02).
    ViolationKind, "type", {
        FullscreenExit => "fullscreen_exit",
        TabHidden => "tab_hidden",
        WindowBlur => "window_blur",
    }
);

text_enum!(AntiCheatError;
    /// Jenis indikasi fokus (`exam_focus_indicators.type`): API fokus dipalsukan, fokus hilang
    /// tanpa `blur`, dan render terhenti (AC-06).
    IndicatorKind, "type", {
        FocusApiSpoofed => "focus_api_spoofed",
        FocusLostWithoutBlur => "focus_lost_without_blur",
        RenderStalled => "render_stalled",
    }
);

/// Batas strike tenant tanpa baris `tenant_settings`: bawaan kolom `strike_limit` (AC-02).
pub const DEFAULT_STRIKE_LIMIT: i64 = 5;
/// Indikasi fokus yang disimpan per peserta; sesudahnya laporan diterima tanpa disimpan.
pub const FOCUS_INDICATOR_LIMIT: i64 = 100;
/// Laporan pelanggaran dan indikasi per peserta dalam satu [`REPORT_RATE_WINDOW`].
pub const REPORT_RATE_LIMIT: u32 = 60;
/// Jendela hitung rate limit laporan, dimulai sejak laporan pertama.
pub const REPORT_RATE_WINDOW: Duration = Duration::from_secs(60);
/// Batas body laporan pelanggaran dan indikasi, dalam byte.
pub const REPORT_BODY_LIMIT: usize = 4 * 1024;

/// Peserta diblokir bila strike mencapai batas tenant.
pub const fn reaches_limit(strikes: i64, strike_limit: i64) -> bool {
    strikes >= strike_limit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strike_ke_batas_memblokir() {
        assert!(!reaches_limit(4, 5));
        assert!(reaches_limit(5, 5));
        assert!(reaches_limit(6, 5));
    }

    #[test]
    fn jenis_dikenal_dan_ditolak() {
        for kind in [
            ViolationKind::FullscreenExit,
            ViolationKind::TabHidden,
            ViolationKind::WindowBlur,
        ] {
            assert_eq!(ViolationKind::parse(kind.as_str()), Ok(kind));
        }
        for kind in [
            IndicatorKind::FocusApiSpoofed,
            IndicatorKind::FocusLostWithoutBlur,
            IndicatorKind::RenderStalled,
        ] {
            assert_eq!(IndicatorKind::parse(kind.as_str()), Ok(kind));
        }
        assert!(ViolationKind::parse("focus_api_spoofed").is_err());
        assert!(IndicatorKind::parse("window_blur").is_err());
    }
}
