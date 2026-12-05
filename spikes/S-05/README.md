# S-05 — Cedar: skema, kebijakan BASE + ABAC-01..05, latensi

Prototipe spike (bukan kode produksi) untuk V-06 (BE §20): evaluasi Cedar p99 < 1 ms dengan PolicySet
bawaan dan 10 peran. Hasil dan keputusan yang diusulkan ada di ADR-0009 (`docs/adr/0009-S-05-cedar.md`).
Semua data sintetis.

## Isi

| Path | Isi |
| --- | --- |
| `policies/schema.cedarschema` | Draf skema BE §9.6 + action izin bernama; action sintetis `synth:*` ditambahkan probe |
| `policies/base.cedar`, `policies/abac/03..05` | Disalin apa adanya dari BE §9.6 |
| `policies/abac/02-ownership.cedar` | Draf ABAC-02 (teks final di F0-14) |
| `policies/abac/06..07` | Draf ABAC-06/07, hanya untuk mengukur mode shadow |
| `src/main.rs` | Probe `s05probe`: `validate`, `correctness`, `bench`, `build` |
| `run.sh` | Menjalankan semuanya dan menulis keluaran mentah ke `results/` |

## Menjalankan

```sh
MSYS_NO_PATHCONV=1 docker run --rm -v "<repo>/spikes/S-05:/w" -v ezcbt-s05-target:/w/target \
  -v ezcbt-cargo:/usr/local/cargo/registry -w /w rust:1.100.1 sh ./run.sh
```

`ITERS` (bawaan 1.000.000) mengatur jumlah panggilan per varian.

## Yang diukur

- **validate:** skema + 7 kebijakan lolos validasi `Strict` tanpa galat/peringatan, untuk 100 dan 300
  action; kontrol negatif (atribut context yang tidak ada) harus ditolak.
- **correctness:** 21 kasus izinkan/tolak beserta ID kebijakan penentu, untuk opsi A dan B, 1 dan 10 peran,
  enforce dan enforce+shadow. ABAC-01 diperiksa di Rust sebelum Cedar. Kontrol: tipe resource yang salah
  ditolak opsi A, tidak oleh opsi B.
- **bench:** setiap panggilan diukur sendiri (`Instant`), histogram HDR, campuran 20 kasus (tanpa ABAC-01):
  - `eval`: `is_authorized` saja, request dan entitas sudah dibangun;
  - `e2e_b`: bangun entitas (peran, user, resource, entitas action yang diminta) + context + request
    tanpa skema (opsi B), lalu evaluasi;
  - `e2e_a`: sama, dengan validasi skema saat membangun entitas dan request (opsi A);
  - `shadow_b`: opsi B + evaluasi enforce dan enforce+shadow, lalu dibandingkan (BE §9.6 langkah 5).
  Matriks: action 100/300 × peran 1/10 × thread 1/`nproc`.
- **build:** biaya parse + validasi PolicySet tenant (BE §9.7) dan parse skema.

## Asumsi

- "10 peran" = 10 entitas `Role` (7 peran sistem BE §9.2 + 3 kustom sintetis); principal terburuk anggota
  semuanya.
- Ukuran katalog izin belum ditetapkan (F0-12, Q-006): 100 dan 300 action sebagai rentang.
- `granted_via_curriculum_branch` di context adalah tambahan draf untuk ABAC-02, bukan kontrak.
- Diukur di laptop pengembang lewat Docker; perangkat keras produksi belum ditetapkan (Q-005).
