//! Lonceng notifikasi staf (PRD NTF-02, NTF-05, NTF-06; ADR-0032). Implementasi di
//! `infrastructure`.

use std::future::Future;

use domain::authz::exam_coverage::ExamCoverage;
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::notification::{Notice, NotificationId};
use domain::participant::ParticipantId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use time::OffsetDateTime;

use super::authz::ExamRef;
use super::identity::PortError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNotification {
    pub exam: Option<ExamId>,
    pub student: Option<StudentId>,
    pub participant: Option<ParticipantId>,
    pub notice: Notice,
}

/// Mencatat kejadian yang transaksinya sudah selesai. Pelanggaran tidak lewat sini: adapter
/// pesertanya menulis dalam transaksi pelanggaran itu sendiri.
pub trait NotificationLog: Send + Sync {
    /// Upaya terbaik: kegagalan dicatat adapter dan tidak menggagalkan kejadiannya.
    fn record(
        &self,
        tenant: TenantId,
        notification: &NewNotification,
    ) -> impl Future<Output = ()> + Send;
}

/// Pembaca lonceng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    /// Melihat kejadian sejak akunnya dibuat, dengan penanda bacanya sendiri.
    Staff(UserId),
    /// Staf platform yang sedang impersonasi: melihat semuanya sebagai sudah dibaca.
    Impersonator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: NotificationId,
    pub created_at: OffsetDateTime,
    pub read: bool,
    pub exam: Option<ExamId>,
    pub exam_title: Option<String>,
    pub student: Option<StudentId>,
    pub student_name: Option<String>,
    pub class_name: Option<String>,
    pub participant: Option<ParticipantId>,
    pub notice: Notice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationQuery {
    /// Hanya yang lebih lama dari ini.
    pub before: Option<NotificationId>,
    pub fetch: u32,
}

/// Kejadian yang boleh dilihat pembaca, menurut siswa yang diawasinya (ADR-0036).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Visibility {
    /// Termasuk kejadian tanpa ujian.
    pub school: bool,
    /// Kejadian tanpa siswa hanya terlihat bila ujiannya dicakup seluruhnya.
    pub exams: Vec<(ExamId, ExamCoverage)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inbox {
    /// Terbaru lebih dulu.
    pub items: Vec<Notification>,
    /// Paling besar [`domain::notification::UNREAD_CAP`].
    pub unread: u32,
}

pub trait NotificationInbox: Send + Sync {
    /// Ujian yang punya notifikasi dan belum dihapus.
    fn exams(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<ExamRef>, PortError>> + Send;

    fn list(
        &self,
        tenant: TenantId,
        viewer: Viewer,
        visibility: &Visibility,
        query: NotificationQuery,
    ) -> impl Future<Output = Result<Inbox, PortError>> + Send;

    /// Menandai semua sampai `up_to` sudah dibaca `user`; penandanya tidak pernah mundur. `false`
    /// bila `up_to` tidak ada di tenant itu.
    fn mark_read(
        &self,
        tenant: TenantId,
        user: UserId,
        up_to: NotificationId,
    ) -> impl Future<Output = Result<bool, PortError>> + Send;
}

pub trait NotificationRetention: Send + Sync {
    /// Semua tenant yang belum dihentikan.
    fn tenants(&self) -> impl Future<Output = Result<Vec<TenantId>, PortError>> + Send;

    /// Menghapus yang lebih tua dari [`domain::notification::RETENTION`], paling banyak satu
    /// kelompok per transaksi; mengembalikan jumlahnya.
    fn purge(&self, tenant: TenantId) -> impl Future<Output = Result<u64, PortError>> + Send;
}
