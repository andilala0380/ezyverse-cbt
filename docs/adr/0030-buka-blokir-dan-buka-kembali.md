# ADR-0030 — Buka blokir dan Buka Kembali

Tanggal: 2026-12-30
Tugas: F2-03.3
Mengubah: PRD AC-03 dan BE §13.6 (strike juga dihitung ulang sejak *Buka Kembali*, bukan hanya sejak buka blokir); PRD 9 (body dan respons `participants/:pid/{unblock,reopen}` ditetapkan di sini); Q-130 (`strike_reset_at` juga diisi `reopen`)
Rujukan: Q-167 (jawaban (a)), Q-001, Q-130, Q-146; PRD PRC-05, PRC-06, PRC-12, AC-02, AC-03, 7.2, 7.3, 9; BE §13.2, §13.5, §13.6; ADR-0017, ADR-0023, ADR-0029

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

AC-03 hanya menyebut strike dihitung ulang sejak buka blokir, sedangkan di v1.6 *Buka Kembali* juga mengembalikannya ke 0. Tanpa itu, siswa yang dikumpulkan paksa saat diblokir langsung terblokir lagi pada pelanggaran pertamanya. v1.6 juga hanya memeriksa durasi peserta saat membuka kembali, padahal v2.0 membatasi jawaban dengan tenggat peserta dan jendela sesi (BE §13.2).

## Keputusan

- **`POST /admin/exams/{id}/participants/{pid}/unblock`**, tanpa body. Hanya dari `diblokir`. Sisa waktu tidak diperiksa.
- **`POST /admin/exams/{id}/participants/{pid}/reopen`**, body `{minutes?}` 0–120, bawaan 0. Hanya dari `selesai`. Nilai lain: `validation_failed` (`minutes`: `invalid`).
- **Respons keduanya** 200 `{participant_id, status}`. Status asal yang salah: `invalid_transition` dengan `details.status`. Tanpa `Idempotency-Key`: klik kedua ditolak oleh status, sehingga waktu tidak bertambah dua kali.
- **Izin** `participants:unblock` dan `participants:reopen` diperiksa pada `Participant`, lengkap dengan sesi, ruang, dan kelasnya.
- **Sisa waktu Buka Kembali** = `min(tenggat peserta, akhir jendela sesi) − sekarang`, sesudah semua tambahan waktu termasuk `minutes`. Harus lebih dari 30 detik, batas yang sama dengan v1.6. Bila kurang: `no_time_left` dengan `details.needed_minutes`, yaitu nilai `minutes` terkecil yang cukup. Nilainya bisa melebihi 120; ujian seperti itu tidak dapat dibuka lewat tindakan ini.
- **Siswa tanpa jendela sesi** di ujian itu, misalnya karena sesinya dikosongkan: `exam_not_open`.
- **Satu transaksi** dengan baris peserta terkunci: tambahan waktu (satu baris `exam_time_extensions` untuk peserta itu, tanpa alasan), perpindahan status, penanda pelanggaran, dan jejak.
- **Strike** dihitung ulang dari 0: `strike_reset_at` diisi oleh `unblock` dan `reopen`.
- **Penanda pelanggaran:** `unblock` mengisi `unblocked_at/by` pada pelanggaran terakhir yang belum ditandai, yaitu penyebab blokirnya. `reopen` mengisi `resolved_at/by` pada semua pelanggaran peserta yang belum ditandai. Aplikasi mendapat hak `UPDATE` hanya pada empat kolom itu; pelanggaran tetap tidak bisa dihapus atau diubah isinya.
- **Event sesudah commit:** `unblocked` atau `reopened` dengan data `{exam_id}` ke kanal `user`, dan `participant_status` ke staf ujian. Buka Kembali dengan tambahan waktu juga mengirim `time_extension`. Buka Kembali selalu mengirim `exam_joined` antar node, karena siswa mungkin sudah keluar dari kanal ujian (ADR-0023).
- **Jejak pelaku** ada di `participant_status_history` (PRC-12).

## Alternatif

- **Strike hanya dihitung ulang oleh buka blokir (Q-167 b).** Sesuai bunyi AC-03, tetapi siswa yang dikumpulkan paksa saat diblokir langsung terblokir lagi.
- **Dihitung ulang hanya bila dikumpulkan saat diblokir (Q-167 c).** Perlu mengingat status sebelum dikumpulkan, dan aturannya sulit dijelaskan ke pengawas.
- **Menghapus pelanggaran lama.** Riwayat pelanggaran siswa hilang, padahal tugas ini mensyaratkan riwayatnya tetap ada.
- **Hanya memeriksa durasi peserta seperti v1.6.** Ujian terbuka kembali, tetapi jawabannya langsung ditolak bila jendela sesinya sudah tutup.

## Konsekuensi

- Nilai akhir dan waktu selesai dikosongkan saat dibuka kembali dan dihitung lagi saat dikumpulkan (Q-146).
- Perangkat siswa sudah menghapus salinan ujiannya setelah submit (ADR-0017); jawabannya dimuat dari server.
- Peserta yang diblokir sampai waktunya habis tetap dapat dibuka blokirnya, lalu perlu *Tambah Waktu* sebelum bisa menjawab lagi.
- Buka blokir massal (F2-04.1) memakai aturan yang sama per peserta.
- Dialog *Buka Kembali* (F2-03.5) memakai `needed_minutes` untuk menyarankan tambahan waktu.

## Status

Accepted — disetujui pemilik produk pada 2026-12-30.
