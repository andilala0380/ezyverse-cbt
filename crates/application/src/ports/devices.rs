//! Permintaan perangkat siswa di sisi pengawas (PRD PRC-09, AUTH-04..07; Q-158 opsi a).

use std::error::Error as StdError;

use domain::authz::exam_coverage::ExamCoverage;
use domain::device::{DecisionSkip, DeviceRequestId, DeviceRequestKind, DeviceRequestStatus};
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::master::ClassId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use time::OffsetDateTime;

use super::audit::AuditEntry;
use super::authz::UserExamRef;
use super::job_runs::IdempotentRequest;

/// Galat adapter; isinya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("penyimpanan permintaan perangkat gagal")]
pub struct DevicePortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl DevicePortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu baris panel *Siswa Login di Perangkat Lain*.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRequestRow {
    pub id: DeviceRequestId,
    pub kind: DeviceRequestKind,
    pub status: DeviceRequestStatus,
    pub student: StudentId,
    pub student_name: String,
    pub nisn: Option<String>,
    pub class_name: String,
    pub device_label: Option<String>,
    pub previous_device_label: Option<String>,
    pub ip: Option<String>,
    pub requested_at: OffsetDateTime,
    /// Menunggu lebih dari 15 menit.
    pub stale: bool,
    pub decided_at: Option<OffsetDateTime>,
    /// Nama staf yang memutuskan; username bila profilnya belum bernama.
    pub decided_by_name: Option<String>,
    pub reason: Option<String>,
    pub expires_at: Option<OffsetDateTime>,
    pub used_at: Option<OffsetDateTime>,
}

/// Kunci urut: yang menunggu lebih dulu, lalu waktu permintaan, lalu ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceRequestKey {
    pub decided: bool,
    pub requested_at: OffsetDateTime,
    pub id: DeviceRequestId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceRequestQuery {
    pub after: Option<DeviceRequestKey>,
    pub fetch: u32,
}

/// Keputusan yang sudah divalidasi. `requests` tanpa ganda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub exam: ExamId,
    pub requests: Vec<DeviceRequestId>,
    pub approve: bool,
    /// Hanya untuk penolakan.
    pub reason: Option<String>,
}

/// Hasil aksi massal (PRD 9), urut seperti yang dikirim.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decided {
    pub processed: Vec<DeviceRequestId>,
    pub skipped: Vec<(DeviceRequestId, DecisionSkip)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecideOutcome {
    Decided {
        decided: Decided,
        /// Siswa yang permintaannya diproses, tanpa ganda.
        students: Vec<StudentId>,
    },
    /// Kunci yang sama sudah diproses; tidak ada yang berubah.
    Replayed(Decided),
    KeyConflict,
}

/// Akun siswa beserta cakupan pengawasannya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StudentAccount {
    pub user: UserId,
    pub class: ClassId,
    /// Ujian yang sedang dikerjakan; bila tidak ada, ujian hari itu yang belum berakhir (Q-157).
    pub exam: Option<UserExamRef>,
}

pub trait DeviceRequestStore: Send + Sync {
    /// Permintaan siswa di `coverage` ujian `exam`, urut [`DeviceRequestKey`], paling banyak `query.fetch` baris.
    fn list(
        &self,
        tenant: TenantId,
        exam: ExamId,
        coverage: &ExamCoverage,
        query: &DeviceRequestQuery,
    ) -> impl Future<Output = Result<Vec<DeviceRequestRow>, DevicePortError>> + Send;

    /// Dalam satu transaksi: mengunci permintaannya, memutuskan yang masih boleh
    /// ([`domain::device::decidable`]), mencatat `audit` bila ada yang diputuskan (dengan
    /// `details.request_ids`), dan menyimpan jawabannya di kunci idempoten. Permintaan siswa di luar
    /// `coverage` diperlakukan seperti tidak ada.
    fn decide(
        &self,
        tenant: TenantId,
        decision: &Decision,
        coverage: &ExamCoverage,
        request: &IdempotentRequest,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<DecideOutcome, DevicePortError>> + Send;

    /// Akun siswa yang belum dihapus.
    fn student_account(
        &self,
        tenant: TenantId,
        student: StudentId,
    ) -> impl Future<Output = Result<Option<StudentAccount>, DevicePortError>> + Send;
}
