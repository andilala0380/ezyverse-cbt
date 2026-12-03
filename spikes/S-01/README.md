# Spike S-01 — RLS + `set_config(…, true)` + sqlx + PgBouncer mode transaksi

Prototipe untuk mengambil keputusan (ADR-0005), bukan kode produksi. Branch ini tidak di-merge ke `main`.

## Isi

| Path | Fungsi |
| --- | --- |
| `compose.yml` | PostgreSQL 18.7 dan PgBouncer 1.26.1 (image sama dengan `dev/compose.yaml`) |
| `setup.sql` | Tabel `spike_rows` dengan templat RLS BE §5.3 persis, 100 baris per tenant untuk 2 tenant sintetis |
| `run.sh <s1..s7>` | Satu skenario: menulis `pgbouncer.ini`, menjalankan bootstrap role asli (`crates/migrator/sql/bootstrap.sql`), setup, lalu probe |
| `probe/` | `s01probe`, CLI Rust dengan sqlx 0.9 (workspace sendiri) |
| `results/` | Keluaran mentah: satu baris JSON per run, log PgBouncer |

Data sintetis, tanpa data pribadi. Password dibuat acak di `run/` (di-gitignore).

## Skenario

| # | Jalur | `max_prepared_statements` | Cache statement sqlx | Operasi |
| --- | --- | --- | --- | --- |
| s0 | PgBouncer | 200 | bawaan, `extra_float_digits` bawaan sqlx | koneksi saja (ditolak) dan varian `ignore_startup_parameters` |
| s1 | PgBouncer | 200 | bawaan | 1.000.000 |
| s2 | PgBouncer | 0 | `statement_cache_capacity(0)` | 1.000.000 |
| s3 | PgBouncer | 0 | bawaan (konfigurasi salah) | 20.000 |
| s4 | PgBouncer | 200 | bawaan, `set_config(…, false)` (kontrol negatif) | 20.000 |
| s5 | PostgreSQL langsung | – | bawaan | 1.000.000 |
| s6 | PostgreSQL langsung, transaksi baca tanpa `set_config` (hanya mengukur biayanya) | – | bawaan | 1.000.000 |
| s7 | PgBouncer, transaksi rollback/galat di-drop tanpa `ROLLBACK` eksplisit | 200 | bawaan | 1.000.000 |

s1 juga dijalankan dengan `POOL_SIZE=50` (baris kedua `results/s1.jsonl`).

`default_pool_size` PgBouncer 10 untuk 50 worker, sehingga satu sambungan server dipakai bergantian oleh
banyak klien. `max_app_backends` di hasil adalah jumlah backend `ezcbt_app` tertinggi yang terlihat di
`pg_stat_activity` selama run.

## Campuran operasi per worker

| Porsi | Operasi | Diperiksa |
| --- | --- | --- |
| 85% | `BEGIN`, `set_config` tenant acak, `SELECT tenant_id, count(*) … GROUP BY tenant_id` tanpa filter, `COMMIT` | `rows_foreign` = 0, setiap transaksi melihat tepat 100 baris miliknya |
| 5% | Query tanpa transaksi dan tanpa konteks | `current_setting` kosong dan 0 baris (`noctx_*_leaks` = 0) |
| 5% | `set_config` lalu `ROLLBACK` | Operasi berikutnya tetap bersih |
| 3% | `set_config`, pembagian nol, `ROLLBACK` | Galat 22012 terjadi, operasi berikutnya tetap bersih |
| 2% | `INSERT` dengan `tenant_id` tenant lain | Ditolak 42501 (`insert_allowed` = 0) |

`leaks` = `rows_foreign` + `noctx_setting_leaks` + `noctx_row_leaks` + `insert_allowed`.

## Menjalankan

Butuh Docker. Probe dibangun di kontainer `rust:1.100.1`:

```bash
MSYS_NO_PATHCONV=1 docker run --rm -v "$PWD/probe:/p" -v ezcbt-cargo:/usr/local/cargo/registry \
  -v s01-target:/p/target -w /p rust:1.100.1 cargo build --release
bash run.sh s1        # juga s2..s7; OPS, WORKERS, POOL_SIZE dapat diubah lewat variabel lingkungan
docker compose down -v
```
