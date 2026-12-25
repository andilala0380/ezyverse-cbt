//! Pembacaan berkas import `.xlsx` (Q-115, Q-143). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::sheet_import::{RawRow, SheetColumn};

/// Galat membaca berkas import.
#[derive(Debug, thiserror::Error)]
pub enum SheetError {
    /// Bukan berkas `.xlsx` yang dapat dibaca, atau tanpa sheet.
    #[error("berkas bukan xlsx yang dapat dibaca")]
    Unreadable(#[source] Box<dyn StdError + Send + Sync>),
    /// Baris data melebihi batas pemanggil.
    #[error("baris data melebihi batas")]
    TooManyRows,
    /// Rasio dekompresi arsip melebihi batas (Q-121); isinya tidak dibaca.
    #[error("rasio dekompresi berkas melebihi batas")]
    CompressionRatio,
    /// Galat lain (mis. tugas pembaca gagal).
    #[error("pembacaan berkas import gagal")]
    Failed(#[source] Box<dyn StdError + Send + Sync>),
}

/// Pembaca berkas import dengan kolom `C`: sheet pertama, baris 1 header, hanya kolom yang dikenali
/// [`domain::sheet_import::Header`]. Baris yang semua selnya kosong dilewati. CPU-berat, sehingga
/// adapter menjalankannya di luar executor async.
pub trait SheetReader<C: SheetColumn>: Send + Sync {
    /// Baris data urut nomor baris; `TooManyRows` begitu jumlahnya melewati `max_rows`.
    fn read(
        &self,
        bytes: Vec<u8>,
        max_rows: usize,
    ) -> impl Future<Output = Result<Vec<RawRow<C>>, SheetError>> + Send;
}
