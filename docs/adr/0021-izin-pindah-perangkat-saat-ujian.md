# ADR-0021 — Izin pindah perangkat saat ujian

Tanggal: 2026-12-29
Tugas: F2-11.1
Mengubah: ARCHITECTURE-BACKEND.md §8.1 langkah 5 dan §8.4 (skrip `claim`)
Rujukan: Q-157 (jawaban (a)); PRD AUTH-03..07; ADR-0008

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

PRD AUTH-04 meminta izin pengawas setiap kali siswa pindah perangkat saat ujian. Skrip `claim` di BE §8.4 hanya memintanya selama perangkat lama terhubung. Siswa yang memutus jaringan 45 detik dapat pindah tanpa diketahui pengawas.

Baris `exam_participants` baru dibuat saat siswa menekan *Mulai*. Siswa yang mengajukan reset login sebelum mulai belum punya `participant_id`.

## Keputusan

- **Kunci perangkat ujian.** Selama siswa punya ujian berstatus `berlangsung` atau `diblokir` yang masih menerima pengumpulan (sampai 15 menit sesudah jendela sesinya berakhir), login dari perangkat selain perangkat ujiannya butuh izin, juga saat perangkat lama offline. Sesudah batas itu, ujian yang tidak pernah dikumpulkan tidak lagi mengunci siswa.
- **Perangkat ujian** adalah perangkat sesi terakhir siswa di PostgreSQL. Keluar akun sendiri tidak melepasnya. *Keluarkan sesi lama* oleh staf melepasnya lewat kolom baru `sessions.device_released_at`.
- **Keputusan dibuat di PostgreSQL**, di dalam transaksi `create_exclusive` yang mengunci baris pengguna. Skrip `claim` tidak lagi menerima status ujian dan tidak lagi mengembalikan `DEVICE_APPROVAL_PENDING`; ia hanya menjaga aturan perangkat yang terhubung (`ACCOUNT_IN_USE`).
- **Permintaan** dibuat, atau ditandai terpakai (`used_at`), di transaksi yang sama. Penolakan yang membuat permintaan tetap di-commit, tanpa sesi baru.
- **`device_change_requests`** merujuk `exam_id` dan `student_id`, bukan `participant_id`. Paling banyak satu permintaan `pending` per ujian, siswa, dan perangkat.

## Alternatif

- **Tetap mengikuti skrip BE §8.4 (Q-157 b).** Siswa dapat menghindari izin dengan memutus jaringan.
- **Kunci tanpa batas waktu, seperti v1.6.** Ujian lama yang tidak pernah dikumpulkan mengunci siswa pada ujian berikutnya, dan permintaannya muncul di halaman ujian lama yang tidak lagi dipantau.

## Konsekuensi

- Siswa yang perangkatnya rusak saat ujian harus menunggu izin pengawas.
- Setiap login siswa menambah paling banyak tiga pembacaan kecil di PostgreSQL.
- Izin tetap berlaku saat Dragonfly kehilangan data, karena perangkat ujian dibaca dari PostgreSQL.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
