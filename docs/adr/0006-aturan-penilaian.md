# ADR-0006 — Aturan penilaian otomatis (porting v1.6)

Tanggal: 2026-12-27
Tugas: F1-12.2
Mengubah: tidak ada (melengkapi ARCHITECTURE-BACKEND.md §13.4)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §13.4 meminta aturan skor PG Kompleks, Benar/Salah Majemuk, dan Menjodohkan diporting apa adanya dari v1.6 dan didokumentasikan di sini. PRD meminta nilai hasil hitung ulang data v1.x sama persis dengan v1.6.

Sumbernya `backend/internal/usecase/exam_scoring.go` pada commit `bddbeec` (v1.7.0, memuat v1.2.0–v1.6.0; lihat F1-09.1). Penyimpanan nilai dan respons submit diputuskan di Q-146 (a).

## Keputusan

Nilai akhir = jumlah skor ÷ jumlah bobot × 100, dibatasi 0–100, `double precision` tanpa pembulatan. Pembulatan hanya di tampilan. Urutan operasi hitung sama dengan v1.6 agar hasilnya sama sampai digit terakhir.

| Tipe | Skor soal berbobot *w* |
| --- | --- |
| Pilihan Ganda, Benar/Salah | *w* bila opsi yang dipilih benar, selain itu 0 |
| PG Kompleks | *w* × (benar dipilih − salah dipilih) ÷ jumlah opsi benar, paling rendah 0 |
| Benar/Salah Majemuk | jawaban pernyataan yang tepat × (*w* ÷ jumlah pernyataan) |
| Menjodohkan | pasangan yang tepat × (*w* ÷ jumlah pasangan) |
| Uraian | 0 sampai dikoreksi guru |

- **Soal yang tidak dijawab atau dikosongkan** bernilai 0, dan bobotnya tetap masuk pembagi.
- **Benar/Salah Majemuk:** pernyataan yang tidak dijawab tidak mendapat skor, walaupun kuncinya "salah".
- **Menjodohkan** membandingkan teks sisi kanan tanpa spasi tepi. Dua sisi kanan yang teksnya sama saling menggantikan.
- **Uraian yang belum dikoreksi** membuat nilai sementara lebih rendah. Cara skor guru dihitung ditetapkan bersama F3-02 (RES-03).
- **Paper tanpa soal** bernilai 0.
- **Soal yang dihitung** adalah soal di paper peserta yang belum dihapus, sama dengan `/paper`.

Yang berbeda dari v1.6 hanya bentuk masukannya: ID opsi dan indeks sisi kanan (Q-145), bukan label dan teks.

## Alternatif

- **PG Kompleks tanpa pengurangan, atau benar semua baru dinilai.** Ditolak: aturan baru, dan nilai migrasi menjadi berbeda.
- **`numeric` dengan dua desimal.** Ditolak: nilai hasil hitung ulang tidak sama persis dengan v1.6.
- **Menjodohkan menurut ID pasangan.** Ditolak: jawaban yang tampak benar bagi siswa dapat dinilai salah bila ada dua sisi kanan berisi sama.

## Konsekuensi

- `domain::scoring` diuji `proptest` terhadap salinan rumus v1.6 dan harus menghasilkan angka yang sama persis.
- Hitung Ulang Nilai (F3-04) dan migrasi data v1.x memakai fungsi yang sama.
- Tampilan harus membulatkan sendiri, misalnya 66,67.

## Status

Accepted — disetujui pemilik produk pada 2026-12-27.
