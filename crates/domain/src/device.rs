//! Izin pindah perangkat dan reset login siswa (PRD AUTH-04..06; BE §8.4; Q-157 opsi a, ADR-0021).
//!
//! - **Pindah perangkat**: selama ujiannya berjalan, siswa terkunci ke perangkat sesi terakhirnya.
//!   Login dari perangkat lain otomatis menjadi permintaan izin.
//! - **Reset login**: akun masih terhubung di perangkat lain, dan siswa meminta pengawas
//!   melepasnya.
//!
//! Izin untuk keduanya bekerja sama: satu perangkat, sekali pakai, sampai `expires_at`.

use time::{Duration, OffsetDateTime};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeviceError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

id_type!(
    /// ID permintaan perangkat (`device_change_requests.id`).
    DeviceRequestId
);

text_enum!(DeviceError;
    /// Jenis permintaan (`device_change_requests.kind`).
    DeviceRequestKind, "kind", {
        DeviceChange => "device_change",
        LoginReset => "login_reset",
    }
);

text_enum!(DeviceError;
    /// Keputusan pengawas (`device_change_requests.status`). Izin yang sudah dipakai tetap
    /// `approved` dengan `used_at` terisi.
    DeviceRequestStatus, "status", {
        Pending => "pending",
        Approved => "approved",
        Rejected => "rejected",
    }
);

text_enum!(DeviceError;
    /// Kejadian perangkat siswa untuk staf (`device_event.kind`, PRD 7.3).
    DeviceEventKind, "kind", {
        AccountInUse => "account_in_use",
        ApprovalRequested => "approval_requested",
        ResetRequested => "reset_requested",
        Switched => "switched",
        // Pengawas memutuskan permintaan; hanya untuk staf ujian itu (ADR-0022).
        Decided => "decided",
    }
);

text_enum!(DeviceError;
    /// Alasan sebuah permintaan dilewati saat diputuskan (`skipped[].reason`, PRD 9; Q-158).
    DecisionSkip, "reason", {
        // Tidak ada di ujian itu.
        NotFound => "not_found",
        // Sudah diputuskan, misalnya oleh pengawas lain.
        NotPending => "not_pending",
        // Menunggu lebih dari [`STALE_AFTER`]; hanya bisa disetujui satu per satu.
        Stale => "stale",
    }
);

/// Lama izin berlaku sejak disetujui (AUTH-04).
pub const APPROVAL_VALIDITY: Duration = Duration::minutes(15);

/// Permintaan yang menunggu lebih lama dari ini dilewati setujui massal (PRC-09): halaman login
/// siswanya mungkin sudah lama ditutup.
pub const STALE_AFTER: Duration = Duration::minutes(15);

/// Panjang alasan penolakan setelah dipangkas (Q-158).
pub const REJECT_REASON_MAX_CHARS: usize = 200;

/// Label perangkat yang disimpan di permintaan dan dikirim ke staf, sama dengan v1.6.
pub const DEVICE_LABEL_MAX_CHARS: usize = 200;

/// Permintaan masih menunggu dan sudah lebih lama dari [`STALE_AFTER`].
pub fn is_stale(
    status: DeviceRequestStatus,
    requested_at: OffsetDateTime,
    now: OffsetDateTime,
) -> bool {
    status == DeviceRequestStatus::Pending && now - requested_at > STALE_AFTER
}

/// Apakah permintaan boleh diputuskan sekarang. `alone` = satu-satunya permintaan yang dikirim:
/// pengawas memilihnya sendiri, sehingga yang sudah lama menunggu pun boleh disetujui (Q-158).
/// Penolakan tidak pernah melewati permintaan lama.
pub fn decidable(
    status: DeviceRequestStatus,
    requested_at: OffsetDateTime,
    now: OffsetDateTime,
    approve: bool,
    alone: bool,
) -> Result<(), DecisionSkip> {
    if status != DeviceRequestStatus::Pending {
        Err(DecisionSkip::NotPending)
    } else if approve && !alone && is_stale(status, requested_at, now) {
        Err(DecisionSkip::Stale)
    } else {
        Ok(())
    }
}

/// Permintaan terakhir untuk satu ujian, siswa, dan perangkat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRequest {
    pub id: DeviceRequestId,
    pub status: DeviceRequestStatus,
    /// Izin sudah lewat `expires_at`.
    pub expired: bool,
    /// `used_at` terisi.
    pub used: bool,
    /// Alasan penolakan dari pengawas; boleh kosong.
    pub reason: Option<String>,
}

/// Keadaan permintaan bagi login berikutnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestState {
    /// Tidak ada yang ditunggu atau dipakai: belum pernah meminta, izin terpakai, atau izin
    /// kedaluwarsa.
    None,
    Pending,
    Approved(DeviceRequestId),
    Rejected {
        reason: Option<String>,
    },
}

/// Setara `requestStateOf` v1.5.0: hanya permintaan **terakhir** yang dilihat, apa pun statusnya,
/// sehingga permintaan yang sudah selesai tidak menghalangi permintaan berikutnya.
pub fn request_state_of(latest: Option<&DeviceRequest>) -> RequestState {
    let Some(request) = latest else {
        return RequestState::None;
    };
    match request.status {
        DeviceRequestStatus::Pending => RequestState::Pending,
        DeviceRequestStatus::Approved if request.used || request.expired => RequestState::None,
        DeviceRequestStatus::Approved => RequestState::Approved(request.id),
        DeviceRequestStatus::Rejected => RequestState::Rejected {
            reason: request.reason.clone(),
        },
    }
}

/// Jawaban aturan izin untuk satu percobaan login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Permit {
    /// Izin berlaku; login memakainya.
    Granted(DeviceRequestId),
    /// Permintaan masih menunggu pengawas.
    Waiting,
    /// Buat permintaan baru, lalu tunggu.
    Ask,
    /// Pengawas menolak permintaan yang sedang ditunggu.
    Rejected { reason: Option<String> },
    /// Tidak ada izin dan siswa belum memintanya: akun dijawab sedang dipakai.
    NotAsked,
}

/// `wants` = login ini meminta izin; `auto_retry` = percobaan ulang otomatis halaman tunggu
/// (AUTH-06). Percobaan ulang tidak pernah membuat permintaan, dan hanya percobaan ulang yang
/// diberi tahu penolakan: login manual sesudahnya boleh meminta lagi.
pub fn permit(latest: Option<&DeviceRequest>, wants: bool, auto_retry: bool) -> Permit {
    match request_state_of(latest) {
        RequestState::Approved(id) => Permit::Granted(id),
        RequestState::Pending => Permit::Waiting,
        RequestState::Rejected { reason } if auto_retry => Permit::Rejected { reason },
        _ if wants && !auto_retry => Permit::Ask,
        _ => Permit::NotAsked,
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    const ID: DeviceRequestId = DeviceRequestId::from_uuid(Uuid::from_u128(7));

    fn request(status: DeviceRequestStatus) -> DeviceRequest {
        DeviceRequest {
            id: ID,
            status,
            expired: false,
            used: false,
            reason: None,
        }
    }

    #[test]
    fn keadaan_permintaan_terakhir() {
        assert_eq!(request_state_of(None), RequestState::None);
        assert_eq!(
            request_state_of(Some(&request(DeviceRequestStatus::Pending))),
            RequestState::Pending
        );
        let approved = request(DeviceRequestStatus::Approved);
        assert_eq!(
            request_state_of(Some(&approved)),
            RequestState::Approved(ID)
        );
        for spent in [
            DeviceRequest {
                used: true,
                ..approved.clone()
            },
            DeviceRequest {
                expired: true,
                ..approved
            },
        ] {
            assert_eq!(request_state_of(Some(&spent)), RequestState::None);
        }
        let rejected = DeviceRequest {
            reason: Some("Kembali ke komputer 12".to_owned()),
            ..request(DeviceRequestStatus::Rejected)
        };
        assert_eq!(
            request_state_of(Some(&rejected)),
            RequestState::Rejected {
                reason: rejected.reason.clone()
            }
        );
    }

    #[test]
    fn izin_berlaku_dan_menunggu_tidak_bergantung_cara_login() {
        for (wants, auto_retry) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(
                permit(
                    Some(&request(DeviceRequestStatus::Approved)),
                    wants,
                    auto_retry
                ),
                Permit::Granted(ID)
            );
            assert_eq!(
                permit(
                    Some(&request(DeviceRequestStatus::Pending)),
                    wants,
                    auto_retry
                ),
                Permit::Waiting
            );
        }
    }

    #[test]
    fn percobaan_ulang_tidak_pernah_meminta_izin() {
        let used = DeviceRequest {
            used: true,
            ..request(DeviceRequestStatus::Approved)
        };
        for latest in [None, Some(&used)] {
            assert_eq!(permit(latest, true, false), Permit::Ask);
            assert_eq!(permit(latest, true, true), Permit::NotAsked);
            assert_eq!(permit(latest, false, false), Permit::NotAsked);
        }
    }

    #[test]
    fn penolakan_hanya_untuk_halaman_yang_menunggu() {
        let rejected = request(DeviceRequestStatus::Rejected);
        assert_eq!(
            permit(Some(&rejected), false, true),
            Permit::Rejected { reason: None }
        );
        assert_eq!(permit(Some(&rejected), true, false), Permit::Ask);
        assert_eq!(permit(Some(&rejected), false, false), Permit::NotAsked);
    }

    #[test]
    fn teks_bolak_balik() {
        for kind in [
            DeviceRequestKind::DeviceChange,
            DeviceRequestKind::LoginReset,
        ] {
            assert_eq!(DeviceRequestKind::parse(kind.as_str()), Ok(kind));
        }
        for status in [
            DeviceRequestStatus::Pending,
            DeviceRequestStatus::Approved,
            DeviceRequestStatus::Rejected,
        ] {
            assert_eq!(DeviceRequestStatus::parse(status.as_str()), Ok(status));
        }
        assert!(DeviceRequestStatus::parse("used").is_err());
    }

    #[test]
    fn setujui_massal_melewati_yang_lebih_dari_15_menit() {
        use DeviceRequestStatus::{Approved, Pending, Rejected};

        let now = OffsetDateTime::UNIX_EPOCH + Duration::days(1);
        let fresh = now - STALE_AFTER;
        let old = fresh - Duration::seconds(1);
        assert!(!is_stale(Pending, fresh, now));
        assert!(is_stale(Pending, old, now));
        assert!(!is_stale(Rejected, old, now));

        assert_eq!(decidable(Pending, fresh, now, true, false), Ok(()));
        assert_eq!(
            decidable(Pending, old, now, true, false),
            Err(DecisionSkip::Stale)
        );
        assert_eq!(decidable(Pending, old, now, true, true), Ok(()));
        assert_eq!(decidable(Pending, old, now, false, false), Ok(()));
        for status in [Approved, Rejected] {
            assert_eq!(
                decidable(status, old, now, true, true),
                Err(DecisionSkip::NotPending)
            );
        }
    }
}
