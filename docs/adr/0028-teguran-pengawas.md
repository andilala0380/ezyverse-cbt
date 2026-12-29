# ADR-0028 — Teguran pengawas, preset, dan pengiriman ulangnya

Tanggal: 2026-12-29
Tugas: F2-03.1
Mengubah: PRD 9 (`POST .../participants/:pid/warn` memakai izin `participants:warn`; `GET /admin/exams/:id/participants` dan `GET /student/exams/:id/state` bertambah isi)
Rujukan: Q-165 (jawaban (a)); PRD PRC-03, PRC-12, STU-11, SET-06, 7.3, 8; BE §9.6, §10.4; ADR-0025

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

PRC-03 dan STU-11 meminta teguran dengan pesan preset atau bebas, yang tampil di layar siswa sampai *Saya Mengerti* ditekan dan waktunya tercatat. Event WebSocket hanya terkirim sekali, sehingga di v1.6 siswa yang sedang terputus tidak pernah melihatnya. Preset termasuk pengaturan tenant (SET-06), tetapi rute pengaturan baru dibuat di F3-08 dan tidak terbuka bagi pengawas.

## Keputusan

- **Tabel `exam_warnings`:** `tenant_id`, `id`, `created_at`, `exam_id`, `participant_id`, `message`, `created_by` (staf pelaku), `acknowledged_at`. Tidak dipartisi, sesuai daftar BE §10.4. Aplikasi hanya boleh menyisipkan dan mengisi `acknowledged_at`; teguran tidak bisa diubah atau dihapus.
- **`POST /admin/exams/{id}/participants/{pid}/warn`** dengan body `{message}`. Izin `participants:warn` diperiksa pada `Participant`, lengkap dengan sesi, ruang, dan kelasnya, sehingga penugasan bercakupan berlaku. Peserta dari ujian lain dijawab `not_found` (`participant`). Hasilnya 201 dengan `{id, sent_at}`.
- **Pesan** 1–300 karakter setelah dipangkas; selain itu `validation_failed`.
- **Status** peserta harus `berlangsung` atau `diblokir`; selain itu `invalid_transition` dengan `details.status`. Baris peserta dikunci saat diperiksa, sehingga teguran tidak masuk bersamaan dengan submit.
- **Event `proctor_warning`** ke kanal `user` siswa sesudah commit: `{id, exam_id, message, sent_at}`.
- **`GET /student/exams/{id}/state`** bertambah `warnings`: teguran yang belum dikonfirmasi, terlama lebih dulu, dengan bentuk `{id, message, sent_at}`. Hanya terisi selama `berlangsung` atau `diblokir`, sama dengan `answers`.
- **`POST /student/exams/{id}/warnings/{wid}/ack`** mengisi waktu server dan menjawab 200 dengan `{acknowledged_at}`. Kiriman ulang menjawab waktu pertama tanpa mengubahnya. Tidak ada syarat status, sehingga konfirmasi dari antrean offline tetap tercatat setelah ujian dikumpulkan. Teguran siswa lain dijawab `not_found` (`warning`). Izinnya `exams:take`, sama dengan laporan pelanggaran.
- **Preset** di `tenant_settings.warning_presets` (`text[]`), berisi lima pesan v1.6 sebagai bawaan untuk tenant lama dan baru. `GET /admin/exams/{id}/participants` menyertakan `warning_presets`. Mengubahnya dikerjakan di F3-08.
- **Jejak pelaku** adalah baris `exam_warnings` itu sendiri, yang dibaca Laporan Pelanggaran (AUD-01, F2-08.1); `audit_logs` tidak ditulis lagi, sama dengan perpindahan status peserta.

## Alternatif

- **Preset tetap di frontend (Q-165 b).** Tanpa kolom baru, tetapi dipindah lagi di F3-08.
- **SET-06 penuh sekarang (Q-165 c).** Menambah rute di luar PRD 9.
- **Tanpa pengiriman ulang (Q-165 d).** Siswa yang terputus tidak pernah melihat tegurannya.
- **`Idempotency-Key` pada `warn`.** PRD 9 hanya mewajibkannya untuk submit, aksi massal, import, dan ujian turunan. Klik ganda dicegah dialognya (F2-03.5).

## Konsekuensi

- F2-03.6 menampilkan teguran dari event dan dari `state`, dan mencocokkannya lewat `id` agar tidak tampil dua kali.
- Pengawas belum diberi tahu secara langsung saat siswa menekan *Saya Mengerti*; waktunya terlihat di Laporan Pelanggaran.
- Bila WebSocket siswa mati tetapi halamannya tetap terbuka, teguran baru muncul saat `state` dimuat lagi.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
