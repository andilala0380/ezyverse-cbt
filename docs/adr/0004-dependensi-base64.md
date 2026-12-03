# ADR-0004 — Dependensi `base64` untuk membaca KEK

Tanggal: 2026-12-03
Tugas: F0-09
Mengubah: ARCHITECTURE-BACKEND.md §3 (baris Enkripsi)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §4 menetapkan `EZCBT_KEK_CURRENT` dan `EZCBT_KEK_<versi>` sebagai kunci 32 byte yang ditulis dalam base64. `shared::config` harus men-decode dan memeriksa panjangnya saat startup, agar KEK yang salah menghentikan proses sebelum ada data yang dienkripsi.

Pustaka standar Rust tidak menyediakan decoder base64, dan `base64` tidak ada di BE §3. Dependensi di luar tabel itu memerlukan ADR.

## Keputusan

Opsi (a) dari Q-025:

- Crate `base64` (0.23) diizinkan, hanya di `shared`, untuk men-decode nilai KEK.
- Alfabet standar dengan padding (RFC 4648 §4), sesuai keluaran `openssl rand -base64 32` dan `base64` di shell.
- Nilai yang gagal di-decode atau panjangnya bukan 32 byte ditolak. Pesan galat hanya menyebut nama variabel, tidak pernah nilainya.

## Alternatif

- (b) Decoder base64 buatan sendiri di `shared`. Tidak dipilih: kode sendiri di jalur pembacaan kunci, padahal crate yang matang dan dipakai luas tersedia.
- (c) KEK ditulis dalam hex. Tidak dipilih: bertentangan dengan BE §4 dan butuh revisi dokumen.

## Konsekuensi

- Satu dependensi tambahan, tanpa dependensi transitif.
- Versi `base64` dinaikkan bersama pembaruan dependensi bulanan.
- BE §3 belum ditulis ulang. ADR ini yang berlaku (AGENT.md §1.1) sampai dokumen diperbarui lewat perubahan kontrak.

## Status

Proposed — menunggu keputusan pemilik produk (Q-025 sudah memilih opsi a).
