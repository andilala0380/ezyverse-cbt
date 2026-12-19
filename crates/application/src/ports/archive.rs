//! Pembaca arsip ZIP (ADR-0012; Q-121). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;
use std::sync::Arc;

use domain::archive::ZipEntryInfo;

/// Galat membuka atau membaca arsip.
#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    /// Bukan arsip ZIP yang dapat dibaca.
    #[error("berkas bukan arsip zip yang dapat dibaca")]
    Unreadable(#[source] Box<dyn StdError + Send + Sync>),
    /// Galat lain (mis. tugas pembaca gagal); detailnya hanya untuk log.
    #[error("pembacaan arsip gagal")]
    Failed(#[source] Box<dyn StdError + Send + Sync>),
}

/// Hasil membaca satu entri.
#[derive(Debug, PartialEq, Eq)]
pub enum EntryRead {
    /// Seluruh isi entri, paling banyak batas pemanggil.
    Data(Vec<u8>),
    /// Isi melebihi batas pemanggil; pembacaan berhenti tepat setelah batas.
    TooLarge,
    /// Entri terenkripsi, metode kompresinya tidak didukung, atau datanya rusak.
    Unreadable,
}

/// Membuka arsip ZIP di memori. Hanya direktori pusat yang dibaca saat membuka.
pub trait ArchiveReader: Send + Sync {
    type Archive: Archive;

    fn open(
        &self,
        bytes: Arc<[u8]>,
    ) -> impl Future<Output = Result<Self::Archive, ArchiveError>> + Send;
}

/// Arsip yang sudah dibuka.
pub trait Archive: Send + Sync {
    /// Entri direktori pusat, berurutan.
    fn entries(&self) -> &[ZipEntryInfo];

    /// Isi entri ke-`index` setelah dekompresi, paling banyak `max_bytes` byte. Batas dihitung dari
    /// byte yang benar-benar terbaca, bukan dari ukuran yang dinyatakan arsip.
    fn read(
        &self,
        index: usize,
        max_bytes: u64,
    ) -> impl Future<Output = Result<EntryRead, ArchiveError>> + Send;
}
