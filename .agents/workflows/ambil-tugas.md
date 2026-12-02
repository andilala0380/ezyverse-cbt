---
description: Pilih tugas berikutnya yang siap dikerjakan dari docs/TASKLIST.md dan tampilkan ringkasannya untuk disetujui pengguna.
---

# /ambil-tugas

Tujuan: menentukan satu tugas TASKLIST yang boleh dikerjakan sekarang, tanpa mengubah file apa pun.

1. Baca `docs/TASKLIST.md` dan `docs/QUESTIONS.md`.
2. Kumpulkan tugas berstatus `READY`, termasuk spike. Untuk setiap tugas, pastikan semua dependensinya berstatus `DONE` (atau, untuk spike, ADR-nya tidak dibutuhkan). Tugas yang dependensinya belum `DONE` dilewati walaupun tertulis `READY`, dan laporkan ketidaksesuaian itu.
3. Tandai tugas `BLOCKED` yang pertanyaannya di `docs/QUESTIONS.md` sudah berstatus `ANSWERED` atau `APPLIED`: tugas itu kandidat untuk dibuka.
4. Tampilkan ke pengguna tabel maksimal 5 kandidat: ID, judul, dependensi, rujukan dokumen, perkiraan file yang disentuh.
5. Rekomendasikan satu tugas dengan alasan singkat. Urutan prioritas: (a) membuka blokir tugas lain paling banyak, (b) fase paling awal, (c) nomor terkecil.
6. Berhenti dan tunggu pengguna memilih. Jangan mengubah status di TASKLIST pada workflow ini.
7. Setelah pengguna memilih, sarankan menjalankan `/kerjakan-tugas <ID>` di **percakapan baru**.
