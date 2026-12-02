---
trigger: always_on
description: Protokol kerja agen Ezyverse CBT v2.0 (isi docs/AGENT.md) ditambah aturan khusus Antigravity untuk artifact dan perintah terminal.
---

# Protokol agen Ezyverse CBT v2.0

## Aturan khusus Antigravity

1. Setiap tugas dari `docs/TASKLIST.md` dikerjakan dalam **Planning Mode**. Implementation Plan wajib memakai templat di workflow `/kerjakan-tugas` dan menunggu persetujuan sebelum mengubah file.
2. Task List artifact memakai ID tugas TASKLIST sebagai judul, misalnya `F0-07 TenantTx + RLS`.
3. Walkthrough wajib memuat bukti uji: perintah yang dijalankan dan ringkasan keluarannya (jumlah tes lulus/gagal), bukan klaim tanpa bukti.
4. Artifact, deskripsi PR, dan pesan ke pengguna ditulis dalam Bahasa Indonesia. Identifier kode, nama tabel, dan pesan commit mengikuti konvensi di bawah.
5. Perintah terminal yang mengubah sesuatu di luar lingkungan pengembangan lokal (misalnya `git push`, deploy, akses database selain kontainer dev) **selalu** meminta persetujuan pengguna, walaupun pengaturan mengizinkan eksekusi otomatis.
6. Satu percakapan agen = satu tugas TASKLIST = satu branch. Jangan memulai tugas kedua di percakapan yang sama.
7. Bila menemukan konflik dokumen atau informasi yang tidak ada, jalankan prosedur `/tanya`, lalu berhenti pada bagian itu.

## Isi lengkap docs/AGENT.md

@[AGENT.md](../../docs/AGENT.md)
