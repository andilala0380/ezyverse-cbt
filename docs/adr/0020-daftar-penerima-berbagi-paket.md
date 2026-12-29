# ADR-0020 — Daftar guru penerima untuk berbagi paket soal

Tanggal: 2026-12-29
Tugas: F1-15.6
Mengubah: PRD 9 (endpoint baru pada baris *Bank soal*)
Rujukan: PRD QB-15, 3.3, ABAC-02; Q-125 (jawaban (a)); Q-154 (jawaban (a)); Q-156 (jawaban (a))

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

`PUT /admin/question-packages/{id}/shares` (Q-125) menerima `user_id` guru penerima, tetapi Guru tidak punya cara mendapatkan ID itu. Satu-satunya daftar staf, `GET /admin/system-users`, membutuhkan `users:view` yang tidak dimiliki Guru, dan memuat peran serta status seluruh staf.

Daftar berbagi yang tersimpan juga hanya berisi `user_id`, sehingga nama penerima saat ini tidak dapat ditampilkan. Bila akun penerima kemudian dinonaktifkan, dihapus, atau tidak lagi berperan `guru`, barisnya tetap ada, dan `PUT` yang menyertakannya ditolak `validation_failed`.

## Keputusan

**Endpoint:** `GET /api/v1/admin/question-packages/{id}/share-recipients`

- **Isi:** akun aktif berperan `guru` di tenant yang sama, selain pemilik paket. Syaratnya sama dengan yang diperiksa `PUT .../shares`, sehingga setiap orang di daftar pasti diterima.
- **Respons:** `{ items: [{ user_id, name, username }], next_cursor }`, urut nama lalu username. `name` bernilai `null` bila akun belum punya nama. Peran, status, dan data lain tidak dikirim.
- **Parameter:** `cursor` dan `limit` (1–200, bawaan 50), seperti daftar lain.
- **Izin:** `questions:update` pada paket itu, sama dengan izin mengatur berbagi. Jadi hanya pemilik paket serta Koordinator Kurikulum, Operator, dan Admin Sekolah yang dapat memanggilnya; penerima berbagi mendapat `forbidden`, dan paket yang tidak terlihat dijawab `not_found`.
- **Tidak ada** izin baru, tabel baru, kode galat baru, atau catatan audit. Perubahan daftar berbagi tetap dicatat sebagai `question_package.shared`.

**Penerima yang tidak lagi memenuhi syarat** ditampilkan di dialog sebagai *Akun tidak aktif* tanpa nama, dan dilepas dari daftar saat pengguna menyimpan. Dialog memberitahukannya sebelum disimpan.

## Alternatif

- **Memberi Guru izin `users:view`.** Tanpa endpoint baru, tetapi membuka peran dan status semua staf serta halaman Guru & Staf.
- **Mengetik username penerima.** Daftar guru tidak terbuka, tetapi salah ketik dapat membagikan paket kepada orang lain dan nama penerima tetap tidak dapat ditampilkan.
- **`GET /admin/teachers` untuk semua pemegang `questions:view`.** Dapat dipakai fitur lain, tetapi terbuka bagi orang yang tidak punya paket untuk dibagikan, dan belum ada fitur yang membutuhkannya.
- **Username dikirim hanya bila nama kosong atau kembar.** Lebih sedikit data, tetapi isi `cursor` tetap membutuhkan username dan arti field-nya menjadi bergantung pada data lain.

## Konsekuensi

- Setiap guru yang memiliki paket dapat melihat nama dan username semua guru aktif di sekolahnya. Username dipakai untuk login, tetapi password tetap diperlukan.
- Penerima dengan mode *Lihat* tetap dapat mengekspor paket ke Word (Q-156), lalu mengimpornya sebagai paket sendiri. Dialog berbagi menyebutkan bahwa mode *Lihat* sudah mencakup isi soal, kunci, dan export.
- Akun yang diaktifkan kembali setelah dilepas dari daftar perlu ditambahkan lagi.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
