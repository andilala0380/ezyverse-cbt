# Laporan Gerbang 0 (G0)

Tanggal: 2026-12-18
Tugas: F0-26
Commit yang ditinjau: `main` 9e26deb (merge PR #69)

## Kriteria

Gerbang keluar Fase 0 (TASKLIST §1): uji isolasi lintas tenant lulus 100%, dan setiap rute punya tes izin positif dan negatif. Kriteria selesai F0-26 menambahkan laporan cakupan rute dan pemecahan epic F1 menjadi tugas rinci.

| Kriteria | Hasil | Bukti |
| --- | --- | --- |
| Suite isolasi lintas tenant hijau di CI | Lulus | Run CI [50241464889](https://github.com/andilala0380/ezyverse-cbt/actions/runs/50241464889) di 9e26deb, job Backend sukses: `tests/isolation.rs` 3/3 lulus, unit tes pemindai migrasi lulus |
| Setiap tabel tenant tercakup suite isolasi | Lulus | `cargo xtask isolation-list: OK (17 tabel tenant tercakup)` di run yang sama; 17 fixture di `tests/isolation/fixtures/`; 11 tabel platform terdaftar di `tests/isolation/platform-tables.txt` |
| Setiap rute punya tes izin positif dan negatif | Lulus | `tests/authz/routes.rs` (biner `bins/ezcbt-api/tests/e2e`): tes kelengkapan registri, rute publik/terautentikasi, matriks peran sistem, dan peran platform lulus di run yang sama |
| Laporan cakupan rute | Ada, diperiksa CI | [`tests/authz/COVERAGE.md`](../../tests/authz/COVERAGE.md): 27 rute (publik 4, terautentikasi 5, berizin 13, platform 5). Dihasilkan dari tabel kasus yang sama dengan tes; tes `laporan_cakupan_rute_mutakhir` gagal bila berkas tidak sesuai |
| Epic F1 dipecah menjadi tugas rinci | Selesai | TASKLIST §4.1: 40 tugas `F1-xx.y` dengan rujukan, kriteria selesai, dan dependensi |

Keempat job CI di `main` (Backend, Frontend, Supply chain, SBOM) sukses pada run di atas dan pada run sebelumnya ([50239830860](https://github.com/andilala0380/ezyverse-cbt/actions/runs/50239830860), merge PR #68).

## Cara suite bekerja

- **Isolasi.** Tes `semua_tabel_tenant_tercakup_dan_mengikuti_templat_rls` membandingkan setiap tabel dengan kolom `tenant_id` di skema basis data dengan daftar fixture dan memeriksa kebijakan RLS-nya mengikuti templat. Tes `tanpa_konteks_nol_baris` memastikan koneksi tanpa konteks tenant melihat nol baris, dan `tenant_tx_hanya_melihat_dan_mengubah_tenant_sendiri` memastikan tenant A tidak dapat membaca atau mengubah baris tenant B. `isolation-list` gagal bila tabel tenant baru tidak punya fixture.
- **Otorisasi.** Setiap rute di registri harus punya kasus di `tests/authz/routes.rs`, dan deklarasinya (publik, terautentikasi, izin, atau peran platform) harus sama dengan yang diharapkan. Rute berizin diuji untuk setiap peran sistem: pemegang izin mendapat 2xx, yang lain 403 `forbidden` dan tercatat di `authz_decision_logs`. Rute platform diuji tanpa token (401), dari host tenant (404), dan per peran platform.

## Status spike

| Spike | Status | ADR |
| --- | --- | --- |
| S-01 RLS + PgBouncer | DONE | ADR-0005, Accepted |
| S-02 fred + Dragonfly | DONE | ADR-0007, Accepted |
| S-03 Throughput simpan jawaban | BLOCKED (Q-005) | – |
| S-04 Object storage | DONE | ADR-0003, Accepted |
| S-05 Cedar | DONE | ADR-0009, Accepted |
| S-06 Reverse proxy TLS on-demand | READY | – |
| S-07 HA dan backup PostgreSQL | BLOCKED (Q-005) | – |

S-03 menjadi syarat F1-16 (Gerbang 1). S-06 dan S-07 baru dibutuhkan di F4-06.

## Pertanyaan terbuka yang memengaruhi Fase 1

| Pertanyaan | Tugas F1 yang tertahan |
| --- | --- |
| Q-004 (akses repositori v1.6) | F1-05.5, F1-06.2, F1-09.1, F1-12.2, F1-13.4; turunannya F1-07.1, F1-12.1, F1-13.2, F1-13.3, F1-15.3 |
| Q-001 (batas jendela ujian) | F1-09.1 memakai perilaku v1.6 sampai dijawab |
| Q-005 (perangkat keras target) | F1-16.1 (lewat S-03) |
| Q-109 (rute dan izin guru/staf, MST-08) | F1-03.1, F1-03.2; turunannya F1-15.2 |

Q-043 (rute `/auth/me`) masih OPEN, padahal rute itu sudah dibangun di F0-16. Pemilik produk dapat menutupnya.

## Catatan

- `tests/api_contract` dan `tests/parity` masih kosong. Keduanya bukan kriteria G0 dan mulai terisi di F1 (tes kontrak SEC-001 di F1-11.2, tes paritas v1.6 di F1-09.1 dan F1-12.2).
- Tugas F1 yang tidak tertahan dapat dijadikan READY setelah F0-26 DONE: F1-01.1–F1-01.4 dan F1-04.1.
