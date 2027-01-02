//! Profil sekolah (PRD SET-01; Q-184). Implementasi di `infrastructure`.

use std::future::Future;

use domain::media::MediaAssetId;
use domain::school_profile::{ProfileImage, ProfileText};
use domain::tenant::TenantId;

use super::audit::AuditEntry;
use super::identity::PortError;
use super::storage::NewMediaAsset;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchoolProfile {
    /// `name` berisi nama yang terdaftar di platform selama sekolah belum menyimpan nama lain.
    pub text: ProfileText,
    pub logo: Option<MediaAssetId>,
    pub signature: Option<MediaAssetId>,
}

/// Setiap perubahan ditulis ke `audit` dalam transaksi yang sama; tanpa perubahan tidak ada audit.
pub trait SchoolProfileStore: Send + Sync {
    fn get(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<SchoolProfile, PortError>> + Send;

    /// Mengganti semua isian teks. Nama yang sama dengan nama terdaftar disimpan sebagai
    /// "mengikuti nama terdaftar". Auditnya `{from, to}` per isian yang berubah.
    fn save_text(
        &self,
        tenant: TenantId,
        text: &ProfileText,
        audit: AuditEntry,
    ) -> impl Future<Output = Result<SchoolProfile, PortError>> + Send;

    /// Memasang `asset` yang objeknya sudah tersimpan, atau melepas gambarnya bila `None`. Gambar
    /// lama di-soft-delete. Auditnya hanya `changed` atau `removed`.
    fn set_image(
        &self,
        tenant: TenantId,
        image: ProfileImage,
        asset: Option<&NewMediaAsset>,
        audit: AuditEntry,
    ) -> impl Future<Output = Result<SchoolProfile, PortError>> + Send;
}
