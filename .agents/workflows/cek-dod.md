---
description: Jalankan semua pemeriksaan Definition of Done (docs/AGENT.md §5) dan laporkan hasilnya per butir.
---

# /cek-dod

Semua perintah di bawah hanya membaca kode dan menjalankan tes lokal, sehingga boleh berjalan tanpa konfirmasi. Lewati bagian frontend bila tidak ada file di `frontend/` yang berubah (cek dengan `git diff --name-only main...HEAD`).

1. Tampilkan file yang berubah terhadap `main`.
// turbo
2. Jalankan `git diff --name-only main...HEAD`

## Backend

// turbo
3. Jalankan `cargo fmt --all --check`
// turbo
4. Jalankan `cargo clippy --all-targets -- -D warnings`
// turbo
5. Jalankan `cargo test --workspace`
// turbo
6. Jalankan `cargo sqlx prepare --workspace --check`
// turbo
7. Jalankan `cargo xtask check-layers`
// turbo
8. Jalankan `cargo xtask check-routes`
// turbo
9. Jalankan `cargo xtask isolation-list`
// turbo
10. Jalankan `cargo xtask check-cedar`

## Frontend

// turbo
11. Jalankan `pnpm --dir frontend lint`
// turbo
12. Jalankan `pnpm --dir frontend typecheck`
// turbo
13. Jalankan `pnpm --dir frontend test --run`
// turbo
14. Jalankan `pnpm --dir frontend build && pnpm --dir frontend size-check`

## Pemeriksaan manual

15. Periksa diff terhadap butir DoD yang tidak bisa diotomasi:
    - Setiap tabel tenant baru: RLS ENABLE + FORCE + `tenant_isolation`, kunci komposit.
    - Setiap rute baru: tes otorisasi positif dan negatif.
    - Tidak ada `unwrap()`/`expect()`/`panic!` di kode non-tes (`git diff main...HEAD -- '*.rs' | grep -nE 'unwrap\(|expect\(|panic!'`).
    - Tidak ada string UI tertanam; kunci i18n ada di `id` dan `en`.
    - Tidak ada dependensi baru di luar daftar BE §3 / FE §2.
    - OpenAPI dan klien TypeScript ter-regenerasi bila API berubah.
    - `docs/TASKLIST.md` sudah diperbarui.
16. Laporkan tabel: butir DoD, status (lulus/gagal/tidak relevan), bukti (ringkasan keluaran perintah).
