//! Pembaca arsip ZIP dengan crate `zip` (ADR-0012; Q-121).
//!
//! Membuka arsip hanya membaca direktori pusatnya. Isi entri dibaca satu per satu dan dibatasi
//! dari byte yang benar-benar terdekompresi (`Read::take`), bukan dari ukuran yang dinyatakan arsip;
//! memori tidak dipesan dari ukuran itu. Entri terenkripsi, bermetode kompresi selain stored/deflate,
//! atau rusak menjadi [`EntryRead::Unreadable`]. Pembacaan berjalan di thread blocking.

use std::io::{Cursor, Read};
use std::sync::Arc;

use application::ports::archive::{Archive, ArchiveError, ArchiveReader, EntryRead};
use domain::archive::ZipEntryInfo;
use zip::ZipArchive;
use zip::result::ZipResult;

type Inner = ZipArchive<Cursor<Arc<[u8]>>>;

fn failed(error: tokio::task::JoinError) -> ArchiveError {
    ArchiveError::Failed(Box::new(error))
}

/// Entri direktori pusat dari arsip yang sudah dibuka.
pub fn entry_infos<R: Read + std::io::Seek>(
    archive: &ZipArchive<R>,
) -> ZipResult<Vec<ZipEntryInfo>> {
    (0..archive.len())
        .map(|index| {
            let entry = archive.by_index_data(index)?;
            let name = match entry.name() {
                Ok(name) => name.into_owned(),
                Err(_) => String::from_utf8_lossy(entry.name_raw()).into_owned(),
            };
            Ok(ZipEntryInfo {
                name,
                is_dir: entry.is_dir(),
                compressed_size: entry.compressed_size(),
                size: entry.size(),
            })
        })
        .collect()
}

fn open_blocking(bytes: Arc<[u8]>) -> Result<ZipFiles, ArchiveError> {
    let unreadable = |error: zip::result::ZipError| ArchiveError::Unreadable(Box::new(error));
    let inner = ZipArchive::new(Cursor::new(bytes)).map_err(unreadable)?;
    let entries = entry_infos(&inner).map_err(unreadable)?;
    Ok(ZipFiles { inner, entries })
}

fn read_blocking(mut inner: Inner, index: usize, max_bytes: u64) -> EntryRead {
    let Ok(file) = inner.by_index(index) else {
        return EntryRead::Unreadable;
    };
    let mut data = Vec::new();
    match file
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut data)
    {
        Err(_) => EntryRead::Unreadable,
        Ok(_) if data.len() as u64 > max_bytes => EntryRead::TooLarge,
        Ok(_) => EntryRead::Data(data),
    }
}

/// [`ArchiveReader`] dengan crate `zip`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ZipArchives;

impl ArchiveReader for ZipArchives {
    type Archive = ZipFiles;

    async fn open(&self, bytes: Arc<[u8]>) -> Result<ZipFiles, ArchiveError> {
        tokio::task::spawn_blocking(move || open_blocking(bytes))
            .await
            .map_err(failed)?
    }
}

/// Arsip yang sudah dibuka; salinannya berbagi direktori pusat dan isi arsip.
pub struct ZipFiles {
    inner: Inner,
    entries: Vec<ZipEntryInfo>,
}

impl Archive for ZipFiles {
    fn entries(&self) -> &[ZipEntryInfo] {
        &self.entries
    }

    async fn read(&self, index: usize, max_bytes: u64) -> Result<EntryRead, ArchiveError> {
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || read_blocking(inner, index, max_bytes))
            .await
            .map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;

    fn zip_of(files: &[(&str, &[u8], CompressionMethod)]) -> Arc<[u8]> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data, method) in files {
            let options = SimpleFileOptions::default().compression_method(*method);
            if name.ends_with('/') {
                writer.add_directory(*name, options).unwrap();
            } else {
                writer.start_file(*name, options).unwrap();
                writer.write_all(data).unwrap();
            }
        }
        Arc::from(writer.finish().unwrap().into_inner())
    }

    #[tokio::test]
    async fn direktori_pusat_dan_isi_entri() {
        let zeros = vec![0u8; 10_000];
        let bytes = zip_of(&[
            ("foto/", b"", CompressionMethod::Stored),
            ("foto/budi.png", b"isi-budi", CompressionMethod::Stored),
            ("nol.bin", &zeros, CompressionMethod::Deflated),
        ]);
        let archive = ZipArchives.open(bytes).await.expect("terbuka");
        let entries = archive.entries();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].name, "foto/");
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].name, "foto/budi.png");
        assert!(!entries[1].is_dir);
        assert_eq!((entries[1].compressed_size, entries[1].size), (8, 8));
        assert_eq!(entries[2].size, 10_000);
        assert!(entries[2].compressed_size < 1_000);

        assert_eq!(
            archive.read(1, 8).await.unwrap(),
            EntryRead::Data(b"isi-budi".to_vec())
        );
        assert_eq!(archive.read(1, 7).await.unwrap(), EntryRead::TooLarge);
        assert_eq!(
            archive.read(2, 10_000).await.unwrap(),
            EntryRead::Data(zeros)
        );
        assert_eq!(archive.read(2, 9_999).await.unwrap(), EntryRead::TooLarge);
        assert_eq!(archive.read(9, 10).await.unwrap(), EntryRead::Unreadable);
    }

    #[tokio::test]
    async fn bukan_zip_tidak_terbaca() {
        let result = ZipArchives
            .open(Arc::from(&b"PK\x03\x04bukan-zip"[..]))
            .await;
        assert!(matches!(result, Err(ArchiveError::Unreadable(_))));
    }

    #[tokio::test]
    async fn ukuran_yang_berbohong_tetap_dibatasi() {
        // Ukuran asli di header dan direktori pusat diubah menjadi 1 byte; isi sebenarnya 5.000.
        let data = vec![7u8; 5_000];
        let bytes = zip_of(&[("budi.png", &data, CompressionMethod::Deflated)]);
        let mut patched = bytes.to_vec();
        for signature in [&b"PK\x03\x04"[..], b"PK\x01\x02"] {
            let at = patched
                .windows(4)
                .position(|window| window == signature)
                .unwrap();
            // Offset ukuran asli: header lokal 22, direktori pusat 24.
            let offset = at + if signature == b"PK\x03\x04" { 22 } else { 24 };
            patched[offset..offset + 4].copy_from_slice(&1u32.to_le_bytes());
        }
        let archive = ZipArchives.open(Arc::from(patched)).await.expect("terbuka");
        assert_eq!(archive.entries()[0].size, 1);
        match archive.read(0, 100).await.unwrap() {
            EntryRead::Data(data) => assert!(data.len() <= 100),
            EntryRead::TooLarge | EntryRead::Unreadable => {}
        }
    }
}
