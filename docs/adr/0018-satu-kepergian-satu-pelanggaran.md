# ADR-0018 — Satu kepergian dihitung satu pelanggaran

Tanggal: 2026-12-28
Tugas: F1-14.2
Mengubah: ARCHITECTURE-FRONTEND.md §11.5 (kapan pelanggaran dicatat), §11.1 (layar penuh)
Rujukan: Q-152 (jawaban (a)); Q-134 (jawaban (a)); PRD AC-01, AC-02, AC-04, AC-05

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

FE §11.5 mencatat pelanggaran untuk `fullscreenchange`, `visibilitychange`, dan `blur` masing-masing. Browser memicu beberapa sinyal itu sekaligus: satu kali pindah tab menghasilkan `blur` dan `visibilitychange`. Dengan batas bawaan 5, siswa terblokir setelah 3 kali pindah tab. Di v1.6 satu kali pindah tab dihitung satu.

## Keputusan

**Hitungan**
- Sinyal dalam 1 detik sejak sinyal pertama digabung menjadi satu pelanggaran dengan jenis paling spesifik: `tab_hidden`, `fullscreen_exit`, lalu `window_blur`.
- Pelanggaran berikutnya baru dihitung setelah halaman terlihat dan berfokus lagi.
- Memuat ulang atau menutup halaman tidak dihitung, begitu juga kejadian saat ujian sedang dikumpulkan atau sesi diakhiri server.

**Layar penuh**
- Diminta setelah *Mulai Ujian* berhasil. Bila belum aktif, misalnya setelah halaman dimuat ulang, soal tertutup sampai siswa menekan *Lanjutkan Ujian*.
- Browser tanpa layar penuh (iPhone) dan Safe Exam Browser tidak dimintai. Deteksi lain tetap berjalan.

**Laporan**
- Jawaban yang tertunda dikirim sebelum pelanggaran, karena pelanggaran terakhir dapat memblokir peserta.
- Setelah peserta diblokir, laporan yang masih menunggu dibuang. Bila dikirim setelah blokir dibuka, laporan itu menjadi strike baru.

**Pintasan dan klik kanan** ditahan tanpa dihitung pelanggaran.

**Daftar ujian** dimuat ulang tiap 15 detik selama ada ujian yang diblokir, karena server tidak mengirim event ke siswa saat blokir dibuka.

## Alternatif

- **Setiap sinyal dihitung sendiri (Q-152 b).** Sesuai bunyi FE §11.5, tetapi satu kejadian menghabiskan dua strike.
- **Pintasan tetap dihitung strike seperti v1.6 (Q-152 c).** Membutuhkan jenis pelanggaran baru di server dan migrasi.

## Konsekuensi

- Siswa yang keluar ke aplikasi lain selama 10 menit mendapat satu strike, sama dengan yang keluar 2 detik. Lamanya tidak dicatat, tetapi `render_stalled` memberi tanda kepada pengawas bila halaman tidak dirender lebih dari 5 detik.
- Layar ponsel yang dimatikan siswa dihitung pelanggaran, karena browser tidak membedakannya dari pindah aplikasi. Wake lock mencegah layar padam sendiri di browser yang mendukungnya.
- Penutup setelah muat ulang dapat dipakai untuk pergi tanpa strike: siswa memuat ulang, lalu pindah tab sebelum menekan *Lanjutkan Ujian*. Soalnya tidak terlihat, dan waktunya tetap berjalan.

## Status

Accepted — disetujui pemilik produk pada 2026-12-28.
