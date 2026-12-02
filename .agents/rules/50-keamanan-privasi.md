---
trigger: model_decision
description: Baca sebelum menyentuh password, token, sesi, enkripsi, data pribadi siswa, log, upload file, penyedia AI, atau konfigurasi rahasia.
---

# Aturan keamanan dan privasi

Sumber lengkap: PRD 10.2–10.3 dan `docs/ARCHITECTURE-BACKEND.md` §8, §14, §15, §16, §17.

- Data siswa adalah data pribadi anak (UU PDP). Jangan memakai data siswa nyata di kode, fixture, tes, log, screenshot, atau artifact. Gunakan data sintetis.
- Jangan menulis password, token, kunci API, cookie, password Kartu Login, atau isi jawaban ke log. Tambahkan field baru yang sensitif ke daftar redaksi BE §16.
- Rahasia hanya dari variabel lingkungan BE §4. Jangan membuat file `.env` berisi nilai nyata dan jangan meng-commit-nya.
- Password Kartu Login hanya disimpan terenkripsi (BE §8.6); dekripsi hanya lewat use case dengan izin `credentials:decrypt` dan selalu diaudit.
- Upload: periksa magic bytes, tolak SVG/HTML/XML/skrip, simpan dengan nama acak di prefix tenant (BE §14).
- Ke penyedia AI hanya dikirim teks soal, rubrik, bobot, dan teks jawaban; tanpa nama, NISN, atau identitas lain (BE §15).
- Bila menemukan celah keamanan, hentikan tugas dan laporkan langsung ke pengguna. Jangan menuliskan detail eksploit di issue atau PR publik.
