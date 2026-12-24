//! Soal enam tipe dalam paket (PRD QB-03, QB-07, QB-12; Q-126 opsi a). Implementasi di
//! `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::identity::UserId;
use domain::media::MediaAssetId;
use domain::question_bank::{
    PassageId, QuestionId, QuestionPackageId, QuestionPartId, QuestionType, QuestionWeight,
};
use domain::question_import::{Duplicate, DuplicateKeys, DuplicateMode, ExistingQuestion};
use domain::tenant::TenantId;
use time::OffsetDateTime;

use crate::ports::audit::AuditEntry;

/// Galat adapter soal; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter soal")]
pub struct QuestionPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl QuestionPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Opsi PG, PG Kompleks, atau Benar/Salah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOption {
    pub id: QuestionPartId,
    pub content: String,
    pub is_correct: bool,
}

/// Pernyataan Benar/Salah Majemuk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionStatement {
    pub id: QuestionPartId,
    pub content: String,
    pub is_true: bool,
}

/// Pasangan Menjodohkan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionPair {
    pub id: QuestionPartId,
    pub left_content: String,
    pub right_content: String,
}

/// Isi soal yang sudah divalidasi; turunan urut `sort_order` (urutan kirim).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionBody {
    /// Wacana paket yang sama (Q-127), opsional.
    pub passage_id: Option<PassageId>,
    pub content: String,
    pub explanation: Option<String>,
    pub weight: QuestionWeight,
    pub options: Vec<QuestionOption>,
    pub statements: Vec<QuestionStatement>,
    pub pairs: Vec<QuestionPair>,
}

impl QuestionBody {
    /// Sidik soal tipe `kind` untuk deteksi duplikat import (QB-09, Q-136).
    pub fn duplicate_keys(&self, kind: QuestionType) -> DuplicateKeys {
        DuplicateKeys::new(
            kind,
            &self.content,
            self.options
                .iter()
                .map(|o| (o.content.as_str(), o.is_correct)),
            self.statements
                .iter()
                .map(|s| (s.content.as_str(), s.is_true)),
            self.pairs
                .iter()
                .map(|p| (p.left_content.as_str(), p.right_content.as_str())),
        )
    }
}

/// Satu soal yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: QuestionId,
    pub package_id: QuestionPackageId,
    /// Posisi di antara soal paket yang belum dihapus menurut `sort_order`, mulai 1 (Q-126).
    pub number: u32,
    /// Tetap sejak soal dibuat; kunci cursor daftar.
    pub sort_order: i32,
    pub kind: QuestionType,
    pub body: QuestionBody,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl Question {
    /// Soal berkunci opsi tanpa satu pun opsi benar (QB-11, Q-135): hanya data lama atau hasil
    /// migrasi, karena soal baru ditolak `missing_answer_key` (QB-07). Adapter menyaring dengan
    /// aturan yang sama.
    pub fn missing_key(&self) -> bool {
        self.kind.keyed_by_options() && !self.body.options.iter().any(|option| option.is_correct)
    }

    /// Soal ini sebagai pembanding duplikat import (QB-09, Q-136).
    pub fn as_existing(&self) -> ExistingQuestion {
        ExistingQuestion {
            id: self.id,
            number: self.number,
            keys: self.body.duplicate_keys(self.kind),
        }
    }
}

/// Halaman soal satu paket, urut `sort_order`. Nomor soal tetap nomor di paket, apa pun saringannya.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QuestionQuery {
    /// Hanya soal dengan `sort_order` lebih besar.
    pub after: Option<i32>,
    pub fetch: u32,
    /// Hanya soal tipe ini.
    pub kind: Option<QuestionType>,
    /// Hanya soal yang [`Question::missing_key`]-nya sama dengan ini.
    pub missing_key: Option<bool>,
}

/// Jumlah soal paket yang belum dihapus, tanpa saringan (QB-11, Q-135).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionSummary {
    pub total: u32,
    pub missing_key: u32,
    /// Keenam tipe, urut [`QuestionType::ALL`], termasuk yang nol.
    pub by_type: Vec<(QuestionType, u32)>,
}

/// Soal baru. `sort_order`-nya ditetapkan adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewQuestion {
    pub id: QuestionId,
    pub package_id: QuestionPackageId,
    pub kind: QuestionType,
    pub body: QuestionBody,
    pub created_by: UserId,
}

/// Hasil [`QuestionStore::create`] dan [`QuestionStore::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionSaved {
    Saved(Box<Question>),
    /// Paket (saat membuat) atau soal (saat menyunting) sudah tidak ada.
    NotFound,
    /// Wacana yang dirujuk sudah dihapus atau bukan milik paket ini saat disimpan.
    PassageUnavailable,
    /// Paket sudah terkunci (QB-12, Q-135).
    Locked,
}

/// Satu soal import beserta entri audit `question:create`-nya.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportItem {
    pub question: NewQuestion,
    pub audit: AuditEntry,
}

/// Hasil [`QuestionStore::import`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportSaved {
    /// `created` soal tersimpan; `skipped` = duplikat yang dilewati (`skip`).
    Saved {
        created: u32,
        skipped: Vec<Duplicate>,
    },
    /// Mode kosong dan ada duplikat: tidak ada yang disimpan.
    Rejected(Vec<Duplicate>),
    /// Paket sudah tidak ada.
    NotFound,
    /// Paket sudah terkunci (QB-12, Q-135).
    Locked,
    /// Wacana soal bernomor `number` (nomor di berkas) sudah dihapus atau bukan milik paket ini.
    PassageUnavailable { number: u32 },
}

/// Hasil [`QuestionStore::delete`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionDeleted {
    Deleted,
    /// Soal sudah tidak ada.
    NotFound,
    /// Paket sudah terkunci (QB-12, Q-135).
    Locked,
}

pub trait QuestionStore: Send + Sync {
    fn list(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        query: &QuestionQuery,
    ) -> impl Future<Output = Result<Vec<Question>, QuestionPortError>> + Send;

    fn summary(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
    ) -> impl Future<Output = Result<QuestionSummary, QuestionPortError>> + Send;

    fn find(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        id: QuestionId,
    ) -> impl Future<Output = Result<Option<Question>, QuestionPortError>> + Send;

    /// Nomor yang akan didapat soal baru di `package`: jumlah soal yang belum dihapus + 1.
    fn next_number(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
    ) -> impl Future<Output = Result<u32, QuestionPortError>> + Send;

    /// Bagian dari `ids` yang bukan media soal (`media_assets` kategori `media`) milik `tenant`
    /// yang belum dihapus.
    fn missing_media(
        &self,
        tenant: TenantId,
        ids: &[MediaAssetId],
    ) -> impl Future<Output = Result<Vec<MediaAssetId>, QuestionPortError>> + Send;

    /// Semua soal `package` yang belum dihapus, urut `sort_order`, beserta nomornya.
    fn all(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
    ) -> impl Future<Output = Result<Vec<Question>, QuestionPortError>> + Send;

    /// Wacana `passage` milik `package` dan belum dihapus.
    fn passage_usable(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        passage: PassageId,
    ) -> impl Future<Output = Result<bool, QuestionPortError>> + Send;

    /// Dalam satu transaksi: paket dikunci `FOR UPDATE` dan ditolak bila terkunci (QB-12), wacana
    /// yang dirujuk dikunci `FOR SHARE` (agar tidak terhapus bersamaan), soal disisipkan dengan
    /// `sort_order` maksimum paket + 1, lalu `audit` dicatat.
    fn create(
        &self,
        tenant: TenantId,
        question: &NewQuestion,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<QuestionSaved, QuestionPortError>> + Send;

    /// Dalam satu transaksi: paket dikunci `FOR UPDATE` dan ditolak bila terkunci (QB-12), wacana
    /// yang dirujuk dikunci `FOR SHARE`, soal dikunci, isinya diganti,
    /// turunan yang ID-nya ada dipertahankan dan diperbarui, yang baru disisipkan, yang tidak
    /// tercantum dihapus, lalu `audit` dicatat. `sort_order` tidak berubah.
    fn update(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        id: QuestionId,
        body: &QuestionBody,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<QuestionSaved, QuestionPortError>> + Send;

    /// Import soal (QB-09, Q-136) dalam satu transaksi: paket dikunci `FOR UPDATE` dan ditolak bila
    /// terkunci (QB-12), duplikat dicek terhadap soal paket saat itu dengan
    /// [`domain::question_import::plan_import`] menurut `mode`, lalu soal yang lolos disisipkan
    /// urut berkas seperti [`QuestionStore::create`], masing-masing dengan auditnya. Semua `items`
    /// milik `package`.
    fn import(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        items: &[ImportItem],
        mode: DuplicateMode,
    ) -> impl Future<Output = Result<ImportSaved, QuestionPortError>> + Send;

    /// Dalam satu transaksi: paket dikunci `FOR UPDATE` dan ditolak bila terkunci (QB-12), lalu
    /// soft delete beserta `audit`.
    fn delete(
        &self,
        tenant: TenantId,
        package: QuestionPackageId,
        id: QuestionId,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<QuestionDeleted, QuestionPortError>> + Send;
}
