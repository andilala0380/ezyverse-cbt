# ADR-0012 — Dependensi `zip`

Tanggal: 2026-12-19
Tugas: F1-02.3
Mengubah: ARCHITECTURE-BACKEND.md §3 (baris baru "Arsip ZIP")

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

PRD MST-03 meminta upload ZIP foto massal dengan perlindungan zip bomb, dan BE §14 meminta batas rasio dekompresi untuk ZIP foto. Q-121 (a) menetapkan aturannya:

- saat upload, direktori pusat ZIP dibaca tanpa mendekompresi isinya, lalu ukuran, jumlah entri, dan rasio dekompresi diperiksa;
- di worker, tiap entri didekompresi dengan batas `PHOTO_MAX_BYTES` yang dihitung dari byte yang benar-benar terbaca;
- pemeriksaan rasio yang sama juga dipakai untuk berkas `.xlsx` import siswa.

Untuk semua itu dibutuhkan pustaka pembaca ZIP. BE §3 tidak memuat pustaka ZIP, dan AGENT.md §8 serta BE §3 melarang dependensi di luar tabel tanpa ADR.

## Keputusan

Opsi (a) dari Q-122:

- Crate `zip` (9.x) diizinkan, hanya untuk membaca, dengan `default-features = false` dan fitur `deflate`. Entri dengan metode kompresi lain atau entri terenkripsi tidak dibaca dan dilaporkan sebagai entri yang ditolak.
- `zip` hanya dipakai di lapisan `infrastructure`, di belakang port `application`.
- BE §3 mendapat baris: `| Arsip ZIP | zip (baca) | ZIP foto massal dan pemeriksaan rasio dekompresi berkas import (§14); ADR-0012 |`.

## Alternatif

- (b) `async_zip`: membaca langsung dari stream async. Crate ini belum ada di `Cargo.lock`, sehingga menambah rantai pasok. Arsip sudah berada di memori dalam batas 100 MB, jadi pembacaan stream tidak memberi keuntungan berarti.
- (c) Parser ZIP buatan sendiri. Ditolak karena rawan celah (zip bomb, entri bertumpuk, header lokal yang tidak cocok dengan direktori pusat) dan sulit diaudit.

## Konsekuensi

- `zip` 9.10.0 sudah ada di `Cargo.lock` sebagai dependensi transitif `calamine` (MIT). Build tidak bertambah crate, dan `cargo deny` tidak berubah.
- Versinya mengikuti `calamine` agar tidak ada dua versi di lockfile.
- Pembacaan ZIP bersifat sinkron, sehingga dijalankan lewat `spawn_blocking` di `infrastructure`.

## Status

Proposed
