# ADR-0013 — Dependensi `futures-core`

Tanggal: 2026-12-19
Tugas: F1-04.2
Mengubah: ARCHITECTURE-BACKEND.md §3 (baris baru "Aliran byte HTTP")

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §14 meminta media (sampai 100 MB) diunduh lewat `GET /api/v1/media/{media_id}` dengan range request, langsung dari `<img>`, `<audio>`, dan `<video>`. ADR-0003 menetapkan unduhan streaming. Port `ObjectStorage` sudah mengembalikan isi objek sebagai `ByteSource` yang dibaca per chunk.

`crates/api` hanya bergantung pada `axum`. Axum menerima body bertahap lewat `Body::from_stream`, yang meminta trait `futures_core::Stream`, atau lewat `Body::new` dengan trait `http_body::Body` (tipe `Frame` tidak diekspor ulang). Tanpa salah satu crate itu, rute unduh harus memuat seluruh berkas ke memori sebelum mengirimnya. Akibatnya, setiap pemutaran video 100 MB menahan 100 MB memori API, karena browser meminta `bytes=0-` saat mulai memutar.

BE §3 tidak memuat crate aliran, dan AGENT.md §8 serta BE §3 melarang dependensi di luar tabel tanpa ADR.

## Keputusan

Opsi (a) dari Q-124:

- Crate `futures-core` (0.3) diizinkan. Crate ini hanya berisi trait `Stream` dan tidak punya dependensi lain.
- Crate ini hanya dipakai di `crates/api`, dalam adaptor kecil yang mengubah `ByteSource` port storage menjadi `Stream` untuk `Body::from_stream`.
- BE §3 mendapat baris: `| Aliran byte HTTP | futures-core | Body respons unduhan media yang dialirkan (§14); ADR-0013 |`.

## Alternatif

- (b) `futures-util`: menyediakan `stream::unfold`, sehingga adaptor tidak perlu ditulis. Crate-nya jauh lebih besar dan menarik banyak API yang tidak dipakai.
- (c) `http-body` 1: mengimplementasikan `http_body::Body` langsung. Ukurannya setara, tetapi adaptornya lebih panjang (frame, trailer, size hint).
- (d) Tanpa crate baru: berkas dimuat utuh ke memori. Ditolak karena memori API tumbuh sebanding jumlah pemutaran media yang berjalan bersamaan.

## Konsekuensi

- `futures-core` 0.3.34 sudah ada di `Cargo.lock` sebagai dependensi transitif `axum` (MIT/Apache-2.0). Build tidak bertambah crate, dan `cargo deny` tidak berubah.
- Versinya mengikuti `axum` agar tidak ada dua versi di lockfile.
- Adaptor ditulis sendiri dan diuji unit: chunk diteruskan berurutan, aliran berakhir di `None`, dan galat sumber memutus respons.

## Status

Proposed
