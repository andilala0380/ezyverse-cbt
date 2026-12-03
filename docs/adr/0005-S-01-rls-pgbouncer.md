# ADR-0005 (ADR-S01) — Konteks tenant RLS, sqlx, dan PgBouncer mode transaksi

Tanggal: 2026-12-03
Tugas: S-01 (verifikasi V-01)
Mengubah: mengisi pilihan [ADR-S01] di ARCHITECTURE-BACKEND.md §5.6 (konfigurasi sqlx untuk PgBouncer);
menegaskan §5.3–5.4
Versi yang diuji: PostgreSQL 18.7, PgBouncer 1.26.1 (image `edoburu/pgbouncer:v1.26.1-p0`, sama dengan
`dev/compose.yaml`), sqlx 0.9.1
Bukti: branch `spike/S-01-rls-pgbouncer`, folder `spikes/S-01/` (prototipe `s01probe`, skrip, `results/`)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §5.3 mengisolasi tenant dengan RLS yang membaca `current_setting('app.tenant_id', true)`. BE §5.4 mengisi
nilai itu dengan `set_config('app.tenant_id', $1, true)` di awal setiap transaksi `TenantTx`. BE §5.6
menempatkan PgBouncer mode transaksi di depan PostgreSQL, sehingga satu sambungan server dipakai
bergantian oleh banyak klien. Ada dua risiko:

1. **Konteks bocor.** Nilai `app.tenant_id` dari satu transaksi terbawa ke transaksi klien lain di
   sambungan server yang sama.
2. **Prepared statement.** sqlx memakai prepared statement bernama (`sqlx_s_N`) yang disimpan per
   sambungan. Di mode transaksi, klien bisa mendapat sambungan server lain di transaksi berikutnya.
   BE §5.6 menyerahkan konfigurasi sqlx ke ADR ini.

Kriteria lulus S-01: 50 worker paralel, 2 tenant, 1 juta query, 0 baris tenant lain terbaca, dan
konfigurasi sqlx untuk PgBouncer tercatat.

## Opsi

| | (A) Prepared statement dikelola PgBouncer | (B) Tanpa prepared statement bernama |
| --- | --- | --- |
| PgBouncer | `max_prepared_statements` > 0: PgBouncer melacak statement bernama milik klien dan menyiapkannya ulang di sambungan server mana pun | `max_prepared_statements = 0` |
| sqlx | Cache statement bawaan (named, `sqlx_s_N`) | `statement_cache_capacity(0)`: sqlx memakai *unnamed statement* (dicek di `sqlx-postgres` 0.9.1, `connection/executor.rs`) |

Kombinasi `max_prepared_statements = 0` dengan cache sqlx bawaan diuji sebagai contoh konfigurasi salah.

## Hasil pengukuran

Lingkungan: satu mesin Windows 11, Docker Desktop di WSL2 (16 CPU, 7,4 GB RAM untuk VM), PostgreSQL,
PgBouncer, dan probe sebagai kontainer. Data sintetis: tabel `spike_rows` dengan templat RLS BE §5.3 persis,
100 baris per tenant, 2 tenant. Probe terhubung sebagai `ezcbt_app` dari bootstrap asli
(`crates/migrator/sql/bootstrap.sql`).

Setiap worker menjalankan campuran operasi:

| Porsi | Operasi | Kebocoran yang dicari |
| --- | --- | --- |
| 85% | `BEGIN`, `set_config` tenant acak, `SELECT tenant_id, count(*) … GROUP BY tenant_id` **tanpa** filter tenant, `COMMIT` | Baris tenant lain |
| 5% | Query tanpa transaksi dan tanpa konteks | `current_setting` tidak kosong, atau ada baris terbaca |
| 5% | `set_config`, lalu `ROLLBACK` | (operasi berikutnya di sambungan yang sama) |
| 3% | `set_config`, pembagian nol (22012), lalu `ROLLBACK` | (operasi berikutnya di sambungan yang sama) |
| 2% | `INSERT` dengan `tenant_id` tenant lain | `INSERT` diterima, bukan 42501 |

Kecuali s1 baris kedua, `default_pool_size` PgBouncer 10 untuk 50 klien, sehingga setiap sambungan server
dipakai bergantian (`pg_stat_activity` menunjukkan paling banyak 10 backend `ezcbt_app`).

### Kebocoran konteks

| # | Jalur dan konfigurasi | Operasi | Baris tenant lain | Konteks/baris tanpa konteks | `INSERT` lintas tenant diterima | Galat tak terduga |
| --- | --- | --- | --- | --- | --- | --- |
| s1 | PgBouncer, (A) `max_prepared_statements = 200` | 1.000.000 | **0** | **0** dari 50.305 | **0** dari 19.965 | 0 |
| s1 | sama, `default_pool_size = 50` | 1.000.000 | **0** | **0** dari 50.305 | **0** dari 19.965 | 0 |
| s7 | sama dengan s1, transaksi rollback dan galat di-*drop* tanpa `ROLLBACK` eksplisit | 1.000.000 | **0** | **0** dari 50.305 | **0** dari 19.965 | 0 |
| s2 | PgBouncer, (B) cache 0, `max_prepared_statements = 0` | 1.000.000 | **0** | **0** dari 8.461 yang berhasil | **0** dari 19.965 | **41.844** |
| s5 | PostgreSQL langsung, cache bawaan | 1.000.000 | **0** | **0** dari 50.305 | **0** dari 19.965 | 0 |
| s4 | **Kontrol negatif:** PgBouncer, `set_config(…, false)` | 20.000 | 0 | **971 dari 971 bocor** | 0 dari 378 | 0 |
| s3 | **Konfigurasi salah:** PgBouncer, `max_prepared_statements = 0`, cache bawaan | 20.000 | 0 | 0 dari 42 yang berhasil | 0 | ribuan, 26 dari 50 worker panic |

Catatan:

1. **Kontrol negatif s4** membuktikan detektor bekerja. Dengan `set_config(…, false)`, nilai bertahan di
   sambungan server dan terbaca oleh klien lain: semua 971 query tanpa konteks melihat setting dan baris.
   Tanpa kontrol ini, angka nol di s1 tidak berarti apa-apa.
2. **Kriteria lulus terpenuhi di s1**: 1 juta operasi dengan 50 worker dan 2 tenant, 849.613 transaksi baca,
   0 baris tenant lain. Setiap transaksi melihat tepat 100 baris miliknya.
3. **s7**: `sqlx::Transaction` yang di-*drop* (misalnya `TenantTx` keluar lewat `?`) mengirim `ROLLBACK`
   sebelum koneksi dipakai lagi, sehingga konteks tidak tertinggal.
4. **(B) gagal di luar transaksi (s2).** Semua 41.844 galat berjenis
   `26000: unnamed prepared statement does not exist`, dan semuanya terjadi pada query tanpa transaksi
   (8.461 + 41.844 = 50.305). sqlx mengirim Parse dan Bind/Execute dalam dua round trip. Di luar transaksi,
   PgBouncer melepas sambungan server di antara keduanya, sehingga Bind sampai ke sambungan lain. Di dalam
   transaksi, opsi (B) berjalan tanpa galat.
5. **Konfigurasi salah (s3) mengeksekusi statement yang keliru.** Nama `sqlx_s_N` di satu sambungan server
   bisa milik klien lain dengan query berbeda. Hasilnya:
   - galat `does not exist`, `already exists`, jumlah parameter tidak cocok, dan decode kolom;
   - 9 query pembagian nol **tidak** gagal, dan 42 query tanpa konteks tidak mengembalikan baris. Artinya
     statement lain yang dijalankan dengan parameter kita;
   - 26 dari 50 worker panic di dalam sqlx (`message/data_row.rs`).

   Dalam uji ini tidak ada baris tenant lain yang terbaca, karena RLS tetap berlaku pada statement apa pun.
   Meski begitu, menjalankan statement yang salah tidak dapat diterima.

### Parameter startup

sqlx mengirim `extra_float_digits=2` saat koneksi dibuka. PgBouncer menolaknya:
`unsupported startup parameter: extra_float_digits` (s0). Dua jalan keluar sama-sama berhasil:

- di sisi sqlx: `PgConnectOptions::extra_float_digits(None)`;
- di sisi PgBouncer: `ignore_startup_parameters = extra_float_digits`.

Lingkungan dev saat ini hanya berjalan karena image edoburu memasang
`ignore_startup_parameters = extra_float_digits` sebagai bawaannya, bukan karena konfigurasi kita.
Parameter startup lain dari sqlx (`DateStyle`, `client_encoding`, `TimeZone`) diterima PgBouncer.

### Throughput dan latensi

Angka di bawah hanya indikatif. PgBouncer, PostgreSQL, dan probe berbagi satu VM di laptop; perangkat keras
produksi masih menunggu Q-005, dan uji beban adalah S-03.

| # | Jalur | ops/detik | p50 (ms) | p95 (ms) | p99 (ms) |
| --- | --- | --- | --- | --- | --- |
| s1 | PgBouncer (A), pool 10 | 4.701 | 10,3 | 13,2 | 15,8 |
| s1 | PgBouncer (A), pool 50 | 4.865 | 10,0 | 13,8 | 18,3 |
| s7 | PgBouncer (A), pool 10, transaksi di-drop | 4.694 | 10,3 | 13,4 | 16,4 |
| s2 | PgBouncer (B), pool 10 | 3.880 | 12,2 | 18,6 | 22,5 |
| s5 | PostgreSQL langsung, 50 backend | 21.427 | 2,1 | 4,2 | 5,7 |
| s6 | PostgreSQL langsung, transaksi baca **tanpa** `set_config` | 28.639 | 1,5 | 3,3 | 4,8 |

- (B) lebih lambat dari (A) sekitar 17%, karena setiap query di-*parse* ulang.
- Pool 10 dan pool 50 hampir sama, jadi batasnya di proses PgBouncer itu sendiri, bukan antrean
  `default_pool_size`. PgBouncer berjalan satu thread per proses. Setiap operasi s1 berisi sekitar 4
  statement (`BEGIN`, `set_config`, query, `COMMIT`), sehingga ~4.800 operasi/detik setara ~19.000
  statement/detik di VM ini.
- Biaya round trip `set_config` di jalur langsung kira-kira +0,6 ms pada p50 (s5 dibanding s6).

## Keputusan yang diusulkan

1. **Opsi (A).**
   - **PgBouncer:**
     - mode `transaction`;
     - `max_prepared_statements = 200` (nilai yang diuji, juga bawaan PgBouncer 1.26.1), ditulis
       eksplisit di konfigurasi;
     - aplikasi tidak bergantung pada `ignore_startup_parameters`. Image edoburu tetap memasang
       `extra_float_digits` di sana, karena variabel kosong jatuh ke bawaan (`${IGNORE_STARTUP_PARAMETERS:-extra_float_digits}`),
       dan itu tidak berpengaruh bila sqlx tidak mengirim parameter tersebut.
   - **sqlx:**
     - cache statement bawaan;
     - `PgConnectOptions::extra_float_digits(None)` di semua pool yang lewat PgBouncer.

     Pengaturan ini dipasang di satu tempat, yaitu pembuat pool di `infrastructure::postgres`. Dengan
     `None`, server memakai bawaannya (`extra_float_digits = 1` sejak PostgreSQL 12, keluaran float
     presisi penuh terpendek), dan tidak ada parameter yang diam-diam diabaikan proxy.
2. **Larangan,** melengkapi BE §5.6:
   - `max_prepared_statements = 0` di PgBouncer, karena terbukti mengeksekusi statement yang salah (s3).
   - `statement_cache_capacity(0)` untuk pool yang lewat PgBouncer, karena gagal untuk query di luar
     transaksi (s2).
   - `set_config(…, false)`, `SET`, dan `SET SESSION` untuk konteks, karena bocor ke klien lain (s4).
3. **Pola `TenantTx` BE §5.4 dipertahankan apa adanya:** `set_config('app.tenant_id', $1, true)` sebagai
   statement pertama di transaksi. Pola ini lulus dengan 0 kebocoran, termasuk saat transaksi di-drop
   tanpa `ROLLBACK` eksplisit.

## Konsekuensi

- **Arti larangan BE §5.6 "prepared statement bernama yang bergantung pada sesi".** Dengan
  `max_prepared_statements` > 0, statement bernama sqlx tidak lagi bergantung pada sesi server, karena
  PgBouncer menyiapkannya ulang di sambungan mana pun. Larangan itu tetap berlaku untuk `PREPARE` SQL
  tingkat sesi yang ditulis tangan.
- **Lingkungan dev** (`dev/compose.yaml`) perlu menulis `max_prepared_statements` secara eksplisit
  (variabel `MAX_PREPARED_STATEMENTS` image edoburu), agar tidak bergantung pada bawaan PgBouncer yang bisa
  berubah antarversi. Perubahan ini masuk tugas pertama yang membuat pool aplikasi lewat PgBouncer (F0-07,
  `TenantTx`).
- **Pool aplikasi** (`ezcbt_app`, `ezcbt_platform`, `ezcbt_worker`) dibuat lewat satu fungsi di
  `infrastructure::postgres` yang memasang `extra_float_digits(None)`, agar tidak ada pool yang lupa.
- **Tes isolasi F0-07** dapat memakai pola probe ini: transaksi baca tanpa filter `tenant_id`, query tanpa
  konteks, dan kontrol negatif. Dengan begitu tes membuktikan bahwa detektornya benar-benar bisa gagal.
- **`max_prepared_statements` adalah batas per sambungan server.** Jumlah query berbeda di aplikasi akan
  jauh lebih besar dari 7 statement di spike ini. Bila melebihi 200, PgBouncer membuang statement terlama
  dan menyiapkannya ulang saat dipakai lagi. Hasilnya tetap benar, hanya ada biaya parse tambahan. Nilai
  produksi ditinjau di S-03.
- **Throughput satu proses PgBouncer** perlu diukur di perangkat keras produksi (S-03, Q-005). Bila menjadi
  batas, PgBouncer mendukung beberapa proses di port yang sama (`so_reuseport`). Hal ini belum diuji dan di
  luar lingkup ADR ini.
- **Belum diverifikasi:**
  - perilaku saat PgBouncer atau PostgreSQL di-restart di tengah transaksi (F4, HA, S-07);
  - jalur `ezcbt_platform` dan `ezcbt_worker` lewat PgBouncer (pola koneksinya sama, tetapi tidak diuji
    terpisah);
  - `LISTEN/NOTIFY` dan advisory lock (sudah dilarang atau dibatasi BE §5.6).
- BE §5.6 belum ditulis ulang. ADR ini yang berlaku setelah `Accepted` (AGENT.md §1.1) sampai dokumen
  diperbarui lewat perubahan kontrak.

## Status

Accepted — disetujui pemilik produk pada 2026-12-03.
