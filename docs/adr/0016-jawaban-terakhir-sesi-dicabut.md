# ADR-0016 — Jawaban terakhir dari sesi yang digantikan

Tanggal: 2026-12-28
Tugas: F1-13.3
Mengubah: ARCHITECTURE-BACKEND.md §8.3 (pemeriksaan pencabutan sesi oleh `Principal`)
Rujukan: Q-151 (jawaban (a)); PRD STU-06; FE §8

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

PRD STU-06 meminta perangkat yang dikeluarkan mengirim jawaban yang tertunda, paling lama 3 detik. BE §8.3 mencabut sesi lebih dulu, baru mengirim `force_logout`, dan `Principal` menolak setiap request dari sesi yang dicabut. Kiriman itu selalu dijawab 401 `session_revoked`, sehingga jawaban terakhir siswa yang pindah perangkat hilang.

## Keputusan

- Saat sesi dicabut dengan `force_logout`, server juga menulis kunci `t:{tid}:last_answers:{sid}` di Dragonfly dengan TTL 5 detik: 3 detik kiriman klien, ditambah waktu tempuh event dan request.
- Rute berizin `answers:save` (`PUT …/answers/{qid}` dan `POST …/answers/sync`) menerima sesi yang dicabut selama kunci itu ada. Rute lain, termasuk submit dan membuka soal, langsung menolaknya.
- Logout biasa dan pencabutan karena refresh token dipakai ulang tidak menulis kunci itu.
- Bila Dragonfly tidak dapat dibaca atau ditulis, tidak ada kelonggaran.

Aturan lain tidak berubah: izin, kepemilikan peserta, batas waktu, dan versi jawaban tetap diperiksa. Jawaban lama tidak menimpa jawaban perangkat baru yang versinya sama atau lebih tinggi.

## Alternatif

- **Server tidak berubah (Q-151 b).** Jawaban tertinggal di perangkat lama sampai siswa masuk lagi di sana.
- **Pencabutan ditunda 3 detik (Q-151 c).** Semua akses sesi lama tetap terbuka selama itu.

## Konsekuensi

- Pemegang token sesi yang baru dicabut dapat mengubah jawaban siswa itu selama 5 detik, tetapi tidak dapat membaca soal atau mengumpulkan ujian.
- Satu perintah `SET` tambahan per sesi yang dicabut, dan satu `EXISTS` hanya saat sesi yang dicabut mencoba menyimpan jawaban.

## Status

Accepted — disetujui pemilik produk pada 2026-12-28.
