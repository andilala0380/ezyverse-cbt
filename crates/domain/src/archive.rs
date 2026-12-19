//! Pemeriksaan arsip ZIP dari direktori pusatnya, tanpa mendekompresi isi (BE §14; Q-121).
//! Dipakai untuk ZIP foto massal dan berkas `.xlsx` import siswa (perlindungan zip bomb).

/// Rasio dekompresi terbesar (ukuran asli ÷ ukuran terkompresi), per entri dan total (Q-121).
pub const MAX_COMPRESSION_RATIO: u64 = 100;

/// Satu entri direktori pusat ZIP. Ukurannya adalah yang dinyatakan arsip, belum tentu benar;
/// pembaca entri tetap membatasi byte yang benar-benar didekompresi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntryInfo {
    /// Nama entri apa adanya (jalur dengan `/`).
    pub name: String,
    pub is_dir: bool,
    pub compressed_size: u64,
    pub size: u64,
}

fn exceeds(size: u128, compressed: u128) -> bool {
    size > compressed * u128::from(MAX_COMPRESSION_RATIO)
}

/// `true` bila satu entri, atau jumlah ukuran asli semua entri dibanding ukuran arsip, melewati
/// [`MAX_COMPRESSION_RATIO`]. Total dibandingkan dengan ukuran arsip, bukan jumlah ukuran
/// terkompresi, agar entri yang saling bertumpuk (berbagi data terkompresi yang sama) tertangkap.
/// Entri berisi dengan ukuran terkompresi 0 selalu melewati batas.
pub fn ratio_exceeded(entries: &[ZipEntryInfo], archive_bytes: u64) -> bool {
    let entry_exceeds = entries
        .iter()
        .any(|entry| exceeds(entry.size.into(), entry.compressed_size.into()));
    let total: u128 = entries.iter().map(|entry| u128::from(entry.size)).sum();
    entry_exceeds || exceeds(total, archive_bytes.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(compressed_size: u64, size: u64) -> ZipEntryInfo {
        ZipEntryInfo {
            name: "a.jpg".to_owned(),
            is_dir: false,
            compressed_size,
            size,
        }
    }

    #[test]
    fn rasio_per_entri() {
        assert!(!ratio_exceeded(&[entry(10, 1_000)], 10_000));
        assert!(ratio_exceeded(&[entry(10, 1_001)], 10_000));
        assert!(ratio_exceeded(&[entry(0, 1)], 10_000));
        assert!(!ratio_exceeded(&[entry(0, 0)], 10));
        assert!(!ratio_exceeded(&[entry(u64::MAX, u64::MAX)], u64::MAX));
    }

    #[test]
    fn rasio_total_terhadap_ukuran_arsip() {
        // Entri bertumpuk: tiap entri tampak wajar, tetapi semuanya berbagi 1.000 byte arsip.
        let overlapping = vec![entry(1_000, 50_000); 3];
        assert!(ratio_exceeded(&overlapping, 1_000));
        assert!(!ratio_exceeded(&overlapping, 1_500));
        assert!(!ratio_exceeded(&[], 0));
    }
}
