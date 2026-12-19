# ADR-0011 — Dependensi `sha2` dan `hmac`

Tanggal: 2026-12-19
Tugas: F1-02.2
Mengubah: ARCHITECTURE-BACKEND.md §3 (baris baru "Hash dan HMAC")

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Q-115 (a) menetapkan header `Idempotency-Key` untuk `POST /admin/students/import`. Tabel `idempotency_keys` menyimpan `request_hash`. Kunci yang sama dengan isi yang sama mengembalikan jawaban yang sama, sedangkan kunci yang sama dengan isi berbeda ditolak dengan `409 idempotency_conflict`.

`request_hash` disimpan di database selama 24 jam. Karena itu fungsinya harus stabil antarversi Rust dan antarproses, dan tabrakan tidak boleh terjadi dalam praktik. Hash bawaan Rust (`std::hash::DefaultHasher`) tidak dijamin stabil antarversi, dan BE §3 tidak memuat crate hash kriptografis.

BE §14 juga meminta URL media bertanda tangan HMAC-SHA256 (`MEDIA_URL_SECRET`) untuk F1-04.2, dan untuk itu belum ada crate di BE §3.

AGENT.md §8 dan BE §3 melarang dependensi di luar tabel tanpa ADR.

## Keputusan

Opsi (a) dari Q-119:

- Crate `sha2` (0.11) diizinkan. `request_hash` = SHA-256 atas rute dan isi berkas yang diunggah, disimpan sebagai 32 byte.
- Crate `hmac` (0.13) diizinkan untuk tanda tangan URL media BE §14 (HMAC-SHA256). Pemakaiannya dikerjakan di F1-04.2.
- Keduanya dipakai lewat lapisan `application` atau `infrastructure`, tidak di `domain`.
- BE §3 mendapat baris: `| Hash dan HMAC | sha2, hmac | request_hash idempotensi, URL media bertanda tangan (§14); ADR-0011 |`.

## Alternatif

- (b) `request_hash` = ukuran berkas + ETag object storage. Ini tidak butuh crate baru, tetapi ETag bergantung pada cara upload (satu bagian atau multipart) dan pada implementasi object storage. URL media BE §14 tetap membutuhkan HMAC.
- (c) Tanpa `request_hash`: kunci yang sama selalu mengembalikan jawaban pertama. Ini menyimpang dari Q-115 (a) karena tidak ada lagi `409 idempotency_conflict`.
- Menulis SHA-256 sendiri. Ditolak karena kode kriptografi buatan sendiri berisiko dan sulit diaudit.

## Konsekuensi

- `sha2` 0.11.3 dan `hmac` 0.13.0 sudah ada di `Cargo.lock` sebagai dependensi transitif `aws-sdk-s3` (RustCrypto, MIT/Apache-2.0). Build tidak bertambah crate, dan `cargo deny` tidak berubah.
- Pembaruan versi mengikuti `aws-sdk-s3` agar tidak ada dua versi di lockfile.
- F1-04.2 dapat memakai `hmac` tanpa ADR tambahan.

## Status

Proposed
