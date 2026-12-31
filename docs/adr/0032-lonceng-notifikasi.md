# ADR-0032 — Lonceng notifikasi staf: penyimpanan, rute, dan masa simpan

Tanggal: 2026-12-31
Tugas: F2-07.1
Mengubah: PRD 8 (`notifications` ditemani `notification_reads`), 9 (dua rute baru); BE §12 (`retention_purge` mulai dibangun, hanya untuk notifikasi)
Rujukan: Q-173 (jawaban (a)); PRD NTF-02, NTF-04, NTF-05, NTF-06, PRC-13, 7.3, 8, 10.3; BE §11.3, §12; Q-046, Q-086, Q-105, Q-157, Q-171; ADR-0022

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

NTF-05 meminta lonceng yang persisten per pengguna, tetapi PRD tidak menyebut rute, isi, atau masa simpannya. Di v1.6 lonceng hanya ada di memori browser, sehingga hilang saat halaman dimuat ulang dan kosong bagi staf yang sedang offline. NTF-02 menuntut semua pelanggaran tercatat di lonceng, dan kriteria kinerjanya 200 pelanggaran dalam 10 detik.

## Keputusan

- **Tabel `notifications`**, satu baris per kejadian: `tenant_id`, `id` (UUIDv7, urutan lonceng), `created_at`, `kind`, `exam_id`, `student_id`, `participant_id`, `data` (`jsonb`). Nama siswa, kelas, dan judul ujian tidak disalin; ketiganya dibaca dari tabel asalnya. Tidak dipartisi, sesuai daftar BE §10.4. Aplikasi hanya boleh membaca, menyisipkan, dan menghapus.
- **Tabel `notification_reads`**, satu baris per staf: `read_through`, yaitu `id` notifikasi terakhir yang sudah dibaca. Nilainya hanya bisa maju.
- **Isi.** `kind` memakai nama event-nya, dan isi `data` memakai nama field event yang sama:
  - `violation`: `{type, strikes, strike_limit, blocked}`.
  - `device_event`: `{kind, device_label, previous_device_label}` untuk `account_in_use`, `approval_requested`, `reset_requested`, dan `switched`.
  - `system_notice`: `{kind: "auto_submit", count}`.
  - `decided` (ADR-0022), Indikasi Fokus, perubahan status, dan progres tidak masuk.
- **Penulisan.** Pelanggaran ditulis dalam transaksi pelanggarannya; kiriman ulang tidak menambah baris. Kejadian perangkat dan Tindakan Sistem ditulis sesudah kejadiannya selesai dan sebelum event-nya dikirim. Bila gagal, galatnya dicatat di log, sedangkan login, pengumpulan, dan event-nya tetap berjalan.
- **`GET /admin/notifications?cursor&limit`** menjawab `{items, unread, next_cursor}`, terbaru lebih dulu. Tiap entri: `id`, `kind`, `created_at`, `read`, `exam_id`, `exam_title`, `student_id`, `student_name`, `class_name`, `participant_id`, `data`. `unread` berhenti di 100.
- **`POST /admin/notifications/read`** dengan `{up_to}` menandai semua sampai entri itu sudah dibaca, lalu menjawab 204. `up_to` yang tidak ada di tenant itu dijawab `not_found` (`notification`).
- **Hak.** Kedua rute terbuka bagi sesi dengan minimal satu peran staf aktif, sama dengan kanal `staff` (BE §11.3, Q-086); selain itu `forbidden`. Tidak ada izin katalog baru. Staf tidak melihat notifikasi dari sebelum akunnya dibuat.
- **Tenant ditangguhkan** tetap dapat membaca dan menandai: penandanya milik staf itu sendiri, bukan data sekolah, sehingga ABAC-03 tidak berlaku.
- **Impersonasi** dapat membaca, tetapi tidak menandai: semua entri tampil sudah dibaca, `unread` 0, dan `POST` tidak mengubah apa pun.
- **Masa simpan 30 hari.** Job harian `retention_purge` (19.00 UTC, sejam sesudah `partition_maintenance`) menghapus notifikasi yang lebih tua per tenant, bertahap agar tidak mengunci lama. Catatan asalnya (`exam_violations`, `device_change_requests`, `login_logs`, `exam_force_submits`) tidak disentuh.

## Alternatif

- **Satu baris per staf per kejadian (Q-173 b).** Penanda baca bisa per entri, tetapi 200 pelanggaran di sekolah dengan 100 staf menjadi 20.000 baris, dan penerimanya ditetapkan saat kejadian.
- **Menggabungkan tabel asal saat dibaca (Q-173 c).** Tanpa data ganda, tetapi kuerinya berat dan `login_logs` memuat setiap penolakan.
- **Mengirim `notification_id` di setiap event.** Klien tidak perlu memuat ulang, tetapi bentuk tiga event berubah dan pengiriman event bergantung pada penyimpanannya.

## Konsekuensi

- F2-07.3 memuat ulang lonceng sesudah event `violation`, `device_event`, atau `system_notice`, dan harus menggabungkan pemuatan ulang saat event datang beruntun.
- F2-09.3 cukup menambah syarat cakupan pada satu kueri; cakupan yang berubah langsung berlaku untuk notifikasi lama.
- Penanda baca berlaku untuk semua entri sampai titik itu, bukan per entri. Kejadian yang transaksinya selesai beberapa milidetik sesudah entri yang lebih baru ditandai dapat ikut terhitung sudah dibaca; entrinya tetap ada di lonceng.
- Retensi jawaban, pelanggaran, dan log login (PRD 10.3, AUD-04) tetap belum punya tugas; job yang sama dapat diperluas.

## Status

Accepted — disetujui pemilik produk pada 2026-12-31.
