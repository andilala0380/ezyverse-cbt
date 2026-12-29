//! Paket soal (PRD QB-01, QB-02, QB-15; Q-125 opsi a). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::identity::UserId;
use domain::master::{ExamTypeId, SubjectId};
use domain::question_bank::{PackageGrade, PackageName, QuestionPackageId, ShareMode};
use domain::tenant::TenantId;
use time::OffsetDateTime;

use crate::ports::audit::AuditEntry;
use crate::ports::staff::StaffKey;

/// Galat adapter paket soal; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter paket soal")]
pub struct QuestionPackagePortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl QuestionPackagePortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu penerima berbagi (QB-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageShare {
    pub user_id: UserId,
    pub mode: ShareMode,
}

/// Guru yang dapat dipilih sebagai penerima berbagi (ADR-0020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareRecipient {
    pub user_id: UserId,
    /// `staff_profiles.name`; `None` bila akunnya tanpa profil.
    pub name: Option<String>,
    pub username: String,
}

/// Halaman `GET /admin/question-packages/{id}/share-recipients` (ADR-0020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientQuery {
    /// Pemilik paket, yang tidak dapat menjadi penerima.
    pub owner: UserId,
    pub after: Option<StaffKey>,
    /// Jumlah baris yang diambil (halaman + 1).
    pub fetch: u32,
}

/// Hasil [`QuestionPackageStore::delete`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageDeleted {
    Deleted,
    NotFound,
    /// Masih dipakai ujian yang belum dihapus (Q-128).
    InUse,
}

/// Satu paket soal yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionPackage {
    pub id: QuestionPackageId,
    /// `MAPEL-TINGKAT-JENIS-NNN`, tetap sejak paket dibuat.
    pub code: String,
    pub name: String,
    pub subject_id: SubjectId,
    pub grade_level: u8,
    pub exam_type_id: ExamTypeId,
    pub owner_id: UserId,
    pub owner_username: String,
    /// `staff_profiles.name` pemilik; `None` bila akunnya tanpa profil (Q-125, Q-142).
    pub owner_name: Option<String>,
    /// Urut ID pengguna.
    pub shares: Vec<PackageShare>,
    /// Sudah dikerjakan peserta: soal dan wacananya tidak dapat diubah lagi (QB-12, Q-135).
    pub locked: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl QuestionPackage {
    /// Mode berbagi untuk `user`, bila paket dibagikan kepadanya.
    pub fn share_of(&self, user: UserId) -> Option<ShareMode> {
        self.shares
            .iter()
            .find(|share| share.user_id == user)
            .map(|share| share.mode)
    }

    /// Terlihat oleh pemiliknya dan penerima berbagi (QB-02, QB-15).
    pub fn visible_to(&self, user: UserId) -> bool {
        self.owner_id == user || self.share_of(user).is_some()
    }
}

/// Saringan dan halaman `GET /admin/question-packages` (Q-125).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageQuery {
    /// `Some(user)` = hanya paket milik `user` atau yang dibagikan kepadanya; `None` = semua.
    pub viewer: Option<UserId>,
    /// Dicari di kode dan nama, tanpa membedakan huruf besar/kecil.
    pub search: Option<String>,
    /// Kode paket terakhir halaman sebelumnya (urut kode).
    pub after: Option<String>,
    /// Jumlah baris yang diambil (halaman + 1).
    pub fetch: u32,
}

/// Data baru untuk [`QuestionPackageStore::create`]. Kode dibentuk store dari kode mapel dan jenis
/// ujian yang berlaku saat itu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPackage {
    pub id: QuestionPackageId,
    pub name: PackageName,
    pub subject_id: SubjectId,
    pub grade: PackageGrade,
    pub exam_type_id: ExamTypeId,
    pub owner_id: UserId,
    /// Paket sumber salinan: soal yang belum dihapus beserta opsi, pernyataan, dan pasangannya
    /// ikut tersalin dalam transaksi yang sama dengan ID baru dan urutan sama (Q-126).
    pub copy_from: Option<QuestionPackageId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreatePackageOutcome {
    Created(Box<QuestionPackage>),
    /// Mapel atau jenis ujian tidak ada atau sudah dihapus.
    Missing {
        subject: bool,
        exam_type: bool,
    },
}

/// Paket soal tenant. Store menulis entri audit dalam transaksi yang sama dengan perubahannya.
pub trait QuestionPackageStore: Send + Sync {
    /// Tingkat yang berlaku di tenant (PRD 4.6), sama dengan untuk kelas.
    fn grade_levels(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<u8>, QuestionPackagePortError>> + Send;

    /// Paket yang belum dihapus, urut kode.
    fn list(
        &self,
        tenant: TenantId,
        query: &PackageQuery,
    ) -> impl Future<Output = Result<Vec<QuestionPackage>, QuestionPackagePortError>> + Send;

    fn find(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
    ) -> impl Future<Output = Result<Option<QuestionPackage>, QuestionPackagePortError>> + Send;

    /// Paket baru dengan NNN berikutnya untuk awalannya; dua pembuatan bersamaan tidak pernah
    /// mendapat nomor sama.
    fn create(
        &self,
        tenant: TenantId,
        package: &NewPackage,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<CreatePackageOutcome, QuestionPackagePortError>> + Send;

    /// `None` bila paket tidak ada atau sudah dihapus.
    fn rename(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
        name: &PackageName,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<Option<QuestionPackage>, QuestionPackagePortError>> + Send;

    /// Dalam satu transaksi: paket dikunci `FOR UPDATE`, ditolak bila masih dipakai ujian yang
    /// belum dihapus (Q-128), selain itu soft delete (BE §10.5) beserta `audit`.
    fn delete(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<PackageDeleted, QuestionPackagePortError>> + Send;

    /// Dari `users`, yang boleh menerima berbagi: akun aktif berperan `guru` (Q-125).
    fn eligible_recipients(
        &self,
        tenant: TenantId,
        users: &[UserId],
    ) -> impl Future<Output = Result<Vec<UserId>, QuestionPackagePortError>> + Send;

    /// Semua yang lolos [`Self::eligible_recipients`] selain pemilik, urut seperti [`StaffKey`].
    fn list_recipients(
        &self,
        tenant: TenantId,
        query: &RecipientQuery,
    ) -> impl Future<Output = Result<Vec<ShareRecipient>, QuestionPackagePortError>> + Send;

    /// Mengganti seluruh daftar berbagi; `None` bila paket tidak ada atau sudah dihapus.
    fn replace_shares(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
        shares: &[PackageShare],
        by: UserId,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<Option<QuestionPackage>, QuestionPackagePortError>> + Send;
}
