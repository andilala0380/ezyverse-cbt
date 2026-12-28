# ADR-0019 — Lingkup ukuran soal dan gambar offline

Tanggal: 2026-12-28
Tugas: F1-13.4
Mengubah: ARCHITECTURE-FRONTEND.md §11.6 (elemen yang diskalakan, lingkup pintasan), §11.4 (penghapusan gambar)
Rujukan: Q-153 (jawaban (a)); Q-150 (jawaban (a)); PRD STU-07, STU-08, STU-09

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

FE §11.6 menyebut hanya kartu soal yang diskalakan, dan zoom browser hanya ditahan di dalam kartu itu. Di v2 wacana ditampilkan di luar kartu soal, sehingga siswa yang butuh huruf besar tidak akan terbantu saat membaca wacana. Tombol keyboard juga tidak punya posisi: setelah menekan *Berikutnya*, fokus siswa ada di luar kartu.

FE §11.4 menetapkan gambar diunduh ke Cache API, tetapi tidak menyebut cara menampilkannya dan kapan gambar itu dihapus.

## Keputusan

**Ukuran soal**
- Soal dan wacana diskalakan bersama. Tajuk, timer, dan panel nomor tidak berubah.
- `Ctrl` + `+`/`-`/`0` ditahan di seluruh halaman pengerjaan. `Ctrl` + scroll dan cubit dua jari hanya ditahan di atas soal dan wacana.
- Cubitan touchpad dijumlahkan sampai setara satu takik roda mouse. Di v1.6 setiap event kecil menjadi satu langkah 10%.
- Ukuran disimpan per siswa. Selama siswa belum memilih, pilihan v1.6 di browser yang sama dipakai.

**Gambar offline**
- Halaman membaca gambar dari Cache API dan menampilkannya lewat alamat `blob:`, tanpa bergantung pada Service Worker. FE §12 melarang Service Worker menyimpan respons API.
- Paling banyak 3 gambar diunduh sekaligus. Yang gagal diulang tiap 10 detik dan saat koneksi pulih.
- Bila Cache API tidak tersedia, penuh, atau tidak menjawab dalam 3 detik, gambar tetap dipakai dari memori selama halaman terbuka.
- Gambar peserta lain dihapus saat sebuah ujian dibuka. Semua gambar dihapus saat daftar ujian atau halaman hasil dimuat dan tidak ada ujian yang berlangsung atau diblokir.

**Audio dan video** tidak diunduh di awal. Bila gagal dimuat, pemutar diganti pesan dengan tombol *Coba lagi*, dan dicoba lagi sendiri saat koneksi pulih.

## Alternatif

- **Audio ikut diunduh (Q-153 b).** Soal listening tetap berjalan saat koneksi putus, tetapi unduhan awal satu kelas dapat memenuhi jaringan sekolah.
- **Gambar disajikan Service Worker.** Tidak berfungsi pada kunjungan pertama, sebelum Service Worker aktif.
- **Hanya kartu soal yang diskalakan.** Sesuai bunyi FE §11.6, tetapi wacana tetap kecil.

## Konsekuensi

- Siswa tidak dapat memakai `Ctrl` + `+` untuk memperbesar seluruh halaman. Zoom lewat menu browser tetap berfungsi.
- Gambar soal tersimpan tanpa enkripsi di browser selama ujian berlangsung, sama seperti jawaban (ADR-0017).
- Bila siswa mengerjakan dua ujian bergantian, gambarnya diunduh ulang setiap kali berpindah ujian.
- Soal audio dan video membutuhkan koneksi saat diputar.

## Status

Accepted — disetujui pemilik produk pada 2026-12-28.
