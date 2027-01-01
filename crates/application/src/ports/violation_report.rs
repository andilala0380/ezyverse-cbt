//! Linimasa Laporan Pelanggaran (PRD AUD-01; Q-175 opsi a).

use std::error::Error as StdError;

use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::authz::exam_coverage::ExamCoverage;
use domain::device::{DeviceRequestKind, DeviceRequestStatus};
use domain::exam::ExamId;
use domain::master::ClassId;
use domain::participant::ParticipantStatus;
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::violation_report::TimelineKind;
use time::OffsetDateTime;
use uuid::Uuid;

/// Galat adapter; isinya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("pembacaan laporan pelanggaran gagal")]
pub struct ViolationReportPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl ViolationReportPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineStudent {
    pub id: StudentId,
    pub name: String,
    pub nisn: Option<String>,
    pub class_name: String,
}

/// Pelaku selain siswanya sendiri.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineActor {
    /// Nama staf; username bila profilnya belum bernama.
    Staff {
        name: String,
    },
    System,
}

/// Penanda pelanggaran: kapan dan oleh staf siapa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub at: OffsetDateTime,
    pub by_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineDetail {
    Violation {
        kind: ViolationKind,
        /// Waktu perangkat siswa.
        occurred_at: OffsetDateTime,
        /// *Buka Blokir* atas pelanggaran penyebab blokir.
        unblocked: Option<Mark>,
        /// *Buka Kembali* sesudah pelanggaran ini.
        resolved: Option<Mark>,
    },
    FocusIndicator {
        kind: IndicatorKind,
        /// Waktu perangkat siswa.
        occurred_at: OffsetDateTime,
    },
    Warning {
        message: String,
        acknowledged_at: Option<OffsetDateTime>,
    },
    ForceSubmit {
        previous_status: ParticipantStatus,
        /// Hanya untuk sistem.
        reason: Option<String>,
    },
    TimeExtension {
        minutes: i32,
        reason: Option<String>,
        /// Terisi bila tambahannya untuk semua peserta sesi itu.
        session_slot_name: Option<String>,
    },
    DeviceRequest {
        kind: DeviceRequestKind,
        status: DeviceRequestStatus,
        device_label: Option<String>,
        previous_device_label: Option<String>,
        reason: Option<String>,
        decided_at: Option<OffsetDateTime>,
        used_at: Option<OffsetDateTime>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEntry {
    pub id: Uuid,
    /// Waktu server.
    pub at: OffsetDateTime,
    /// `None` untuk tambahan waktu satu sesi.
    pub student: Option<TimelineStudent>,
    /// `None` bila kejadiannya dari siswa, termasuk permintaan perangkat yang belum diputuskan.
    pub actor: Option<TimelineActor>,
    pub detail: TimelineDetail,
}

/// Kunci urut: waktu server, lalu ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineKey {
    pub at: OffsetDateTime,
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineQuery {
    pub kinds: Vec<TimelineKind>,
    pub class: Option<ClassId>,
    pub student: Option<StudentId>,
    pub after: Option<TimelineKey>,
    pub fetch: u32,
}

pub trait ViolationReportStore: Send + Sync {
    /// Kejadian siswa di `coverage` ujian `exam`, urut [`TimelineKey`], paling banyak `query.fetch`
    /// baris. Dengan cakupan sebagian, saringan kelas, atau saringan siswa, tambahan waktu satu sesi hanya ikut bila ada peserta yang cocok di sesi
    /// itu.
    fn timeline(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        query: &TimelineQuery,
    ) -> impl Future<Output = Result<Vec<TimelineEntry>, ViolationReportPortError>> + Send;
}
