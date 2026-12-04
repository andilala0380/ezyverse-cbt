# Spike S-02 — `fred` + Dragonfly: pub/sub, `INCR`, skrip Lua klaim sesi, fan-out WS 3 node

Prototipe untuk verifikasi BE §20 V-02 dan V-03. Hasilnya ADR-0007 (ADR-S02). Branch ini tidak
di-merge ke `main`.

Kriteria lulus (TASKLIST S-02): 5.000 koneksi di 3 node, p95 latensi event < 1 detik; skrip Lua
atomik saat 3 node login bersamaan (tepat 1 sesi menang).

## Isi

| Berkas | Isi |
| --- | --- |
| `probe/` | Biner `s02probe` (workspace sendiri). Mode dipilih lewat `PROBE_MODE`. |
| `probe/src/node.rs` | Node API tiruan BE §11.2: 1 `SubscriberClient` per node, `TopicRouter` ber-refcount (`SUBSCRIBE` saat penerima lokal pertama, `UNSUBSCRIBE` saat refcount 0), antrean keluar per koneksi `mpsc` terbatas, penuh → close 4008. Publisher: `INCR t:{tid}:seq:{topic}` lalu `PUBLISH`. |
| `probe/src/loadgen.rs` | 5.000 koneksi WebSocket, latensi (waktu terima − `at`), keutuhan `seq` per kanal per koneksi, konsumen lambat. |
| `probe/src/claim.rs` | `SessionRegistry.claim` BE §8.4 sebagai skrip Lua (`EVALSHA`, muat ulang saat `NOSCRIPT`), uji 3 node serentak, dan kontrol negatif non-atomik. |
| `probe/src/main.rs` | Mode `seq`: `INCR` serentak dari 3 proses. |
| `compose.yml` | Dragonfly v2.1.0 (image sama dengan `dev/compose.yaml`), 3 node, probe sekali jalan. |
| `run.sh` | Menjalankan satu skenario dan menambahkan hasil ke `results/<skenario>.jsonl`. |
| `results/` | Keluaran mentah. `smoke/` = run uji coba sebelum pengukuran; `invalid/` = run yang dibatalkan (lihat di bawah). |

## Profil beban

Desain uji spike, bukan angka produk:

- 2 tenant, 10 ujian, 490 siswa dan 10 staf per ujian.
- 4.900 koneksi siswa: kanal `t:{tid}:user:{uid}` dan `t:{tid}:exam:{eid}:students`.
- 100 koneksi staf: kanal `t:{tid}:staff` dan `t:{tid}:exam:{eid}:staff`.
- Koneksi dibagi rata ke 3 node (round robin), jadi setiap kanal ujian punya penerima di semua node.
- Event: kanal staf ujian 245 event/detik total (24,5 per ujian), diterbitkan dari ketiga node;
  siaran ke siswa tiap 30 detik per ujian; kanal user 20 event/detik total. Amplop BE §11.4 dengan
  `data` 120 karakter; `at` dalam mikrodetik diambil sebelum `INCR`, jadi latensi mencakup `INCR`,
  `PUBLISH`, subscriber, dispatch, dan socket.

## Skenario

| | Isi |
| --- | --- |
| q1 | `INCR` satu kunci dari 3 proses, 100.000 × 3, 32 perintah bersamaan per proses. Setiap nilai dicatat ke set; lulus bila nilai akhir = jumlah nilai berbeda = 300.000. |
| c1 | `claim` Lua, belum ada sesi. 10.000 putaran; di setiap putaran 3 node memanggil `claim` untuk user yang sama pada mikrodetik yang sama, dengan perangkat berbeda. |
| c2 | `claim` Lua, perangkat d0 sudah login dan online (presence ada). Node 0 login ulang dengan d0, node 1–2 dengan perangkat lain. |
| c3 | Kontrol negatif: keputusan yang sama dibuat di Rust (`HMGET` + `EXISTS`, jeda 200 µs, `HSET`). |
| f1 | Fan-out 5.000 koneksi, 600 detik. |
| f2 | f1 + 1 koneksi yang tidak membaca socket, 180 detik. |
| r1 | Fan-out 180 detik; Dragonfly di-kill 90 detik setelah node siap dan dinyalakan 5 detik kemudian (tanpa volume data, jadi semua kunci hilang). |

Arti "tepat 1 sesi menang" di c1–c3:

- c2 (perangkat lama online): hanya login ulang d0 yang `OK` dan mencabut `sid0`; dua lainnya
  `ACCOUNT_IN_USE`.
- c1 (tidak ada sesi, tidak ada presence): skrip BE §8.4 menerima semua login secara berurutan dan
  mengembalikan `old_sid` untuk dicabut. Lulus bila di akhir tepat 1 sesi aktif dan setiap sesi lain
  yang diterbitkan dikembalikan sebagai `old_sid` tepat sekali. Sesi yang tidak aktif dan tidak pernah
  dikembalikan = **sesi yatim** (perangkat kedua yang tetap berlaku).

`claim-verify` memeriksa setiap putaran dari kunci sesi akhir dan baris hasil ketiga node.

## Menjalankan

Semua lewat Docker, dari folder ini (Git Bash):

```bash
docker volume create s02-target
MSYS_NO_PATHCONV=1 docker run --rm -v "$(pwd -W)/probe:/p" -v ezcbt-cargo:/usr/local/cargo/registry \
  -v s02-target:/p/target -w /p rust:1.100.1 cargo build --release
bash run.sh q1        # lalu c1 c2 c3 r0 f1 f2 r1
docker compose --profile tools down
```

Variabel `run.sh`: `CAP` (`broadcast_channel_capacity` fred, bawaan 32), `QUEUE` (antrean keluar,
bawaan 256), `PUBLISH` (`incr` bawaan, atau `lua`), `DF_THREADS` dan `DF_MAXMEMORY` (flag Dragonfly,
0 = otomatis), `UNRESPONSIVE` (r0), `DURATION`, `ROUNDS`, `TAG`. Perintah run yang menghasilkan
tabel di bawah:

```bash
bash run.sh q1; bash run.sh c1; bash run.sh c2; bash run.sh c3
bash run.sh f1                                    # CAP 32
CAP=1024 TAG=cap1024 bash run.sh f1
CAP=1024 TAG=cap1024 bash run.sh f2
CAP=1024 TAG=cap1024 DF_THREADS=4 DF_MAXMEMORY=2gb bash run.sh r1
CAP=1024 TAG=cap1024-lua PUBLISH=lua bash run.sh f1
bash run.sh r0; PARTITION=1 DURATION=60 TAG=partisi bash run.sh r0
ROUNDS=1000 TAG=binari-akhir bash run.sh c1       # juga c2
```

Berkas `results/<run>-stats.txt` dan `-nodes.log` diganti nama per run (`f1-cap32-…`, `f1-cap1024-…`).

Host tidak boleh suspend selama run. Jam monotonik VM Docker berhenti saat host suspend, sedangkan jam
dinding terus berjalan. Loadgen mencatat `max_clock_jump_ms`; run dengan nilai jauh di atas 1.000
tidak sah.

Skenario tambahan selama spike:

| | Isi |
| --- | --- |
| r0 | Diagnostik sambung ulang tanpa beban: 2 klien `ping` (`INCR` + `PUBLISH` tiap 250 ms, subscriber), tanpa dan dengan `UnresponsiveConfig` 2 detik; Dragonfly di-kill pada detik 12, dinyalakan 5 detik kemudian. `PARTITION=1`: jaringan Dragonfly diputus 15 detik. |
| f1 `PUBLISH=lua` | f1 dengan `INCR` dan `PUBLISH` dalam satu skrip Lua (`node.rs`, `PUBLISH_SCRIPT`). |

## Hasil

Lingkungan: satu mesin Windows 11, Docker Desktop di WSL2 (16 CPU, 7,4 GB RAM untuk VM). Dragonfly,
3 node, dan loadgen berbagi VM itu, jadi angka sumber daya hanya indikatif. Hasil mentah ada di
`results/*.jsonl` (baris per proses), sampel `docker stats` tiap 30 detik di `results/*-stats.txt`.

### Klaim sesi dan `INCR`

| # | Putaran | Hasil |
| --- | --- | --- |
| q1 | 3 × 100.000 `INCR` | Nilai akhir 300.000, 300.000 nilai berbeda; ~118.000–132.000 `INCR`/detik per proses |
| c1 | 10.000 × 3 node, skrip Lua, belum ada sesi | 3 `OK` per putaran (berurutan); **0 sesi yatim**, 0 sesi dicabut dua kali |
| c2 | 10.000 × 3 node, skrip Lua, d0 online | **Tepat 1 `OK` di 10.000 dari 10.000 putaran** (login ulang d0, mencabut `sid0`), 20.000 `ACCOUNT_IN_USE`; 0 pelanggaran |
| c3 | 10.000 × 3 node, non-atomik (kontrol) | **9.995 putaran punya sesi yatim** (19.604 sesi), 3 sesi dicabut dua kali: detektor terbukti bekerja |
| c1, c2 | 1.000 putaran, binari akhir (`TAG=binari-akhir`) | Sama: 0 sesi yatim, 0 pelanggaran |

Waktu panggil `claim` terburuk 16–23 ms (termasuk jadwal serentak 3 proses).

### Fan-out 5.000 koneksi

`CAP` = `broadcast_channel_capacity` fred. Latensi = waktu terima − `at` (sebelum `INCR`).

| Run | Durasi | p50 / p95 / p99 / maks semua event (ms) | Hilang (`seq` tak pernah tiba) | Urutan terbalik | `Lagged` fred |
| --- | --- | --- | --- | --- | --- |
| f1, `CAP` 32 (bawaan) | 600 s | 2,05 / 4,06 / 13,85 / 376,8 | **2.839** | 2.133.484 | **419** |
| f1, `CAP` 1024 | 600 s | 2,32 / 9,10 / 28,98 / 435,2 | 0 | 2.094.105 | 0 |
| f1, `CAP` 1024, `PUBLISH=lua` | 600 s | 2,30 / 5,30 / 11,90 / 106,6 | 0 | **0** | 0 |
| f2, `CAP` 1024 + konsumen lambat | 180 s | 2,22 / 4,98 / 16,19 / 124,7 | 0 | 559.666 | 0 |
| r1, `CAP` 1024, Dragonfly restart | 180 s | 2,14 / 5,37 / 30,98 / 313,1 | 4 | 417.027 | 0 |

Per kelas (p95, ms):

| Run | Staf ujian (24,5 event/detik per ujian) | Siaran siswa (490 penerima per ujian) | User |
| --- | --- | --- | --- |
| f1, `CAP` 32 | 3,88 | 154,24 | 3,05 |
| f1, `CAP` 1024 | 8,35 | 106,82 | 8,40 |
| f1, `CAP` 1024, `PUBLISH=lua` | 5,10 | 55,87 | 3,98 |

Catatan:

1. **Kriteria latensi terpenuhi di semua run:** p95 < 10 ms, maksimum < 0,5 detik; 5.000 dari 5.000
   koneksi tersambung, tanpa galat dan tanpa close selain yang disengaja.
2. **`Lagged` = event hilang.** fred meneruskan pesan subscriber lewat kanal broadcast tokio
   berkapasitas `broadcast_channel_capacity` (bawaan 32). Saat loop dispatch tertinggal sesaat, pesan
   tertua dibuang. Dengan 32, 419 pesan hilang dalam 10 menit (2.839 celah `seq` di sisi klien).
   Dengan 1024: 0.
3. **Urutan terbalik dengan `INCR` lalu `PUBLISH`.** Tiga node menerbitkan ke kanal yang sama; nilai
   `seq` dari `INCR` tidak menjamin urutan `PUBLISH`. Sekitar 14% event (2,1 juta dari 14,8 juta)
   tiba sesudah event ber-`seq` lebih besar. Celah terisi dalam p50 0,38 ms, p99 10,32 ms, maksimum
   288 ms (`seq.gap_fill`). Klien yang mengambil snapshot setiap kali `seq` melompat (FE §11) akan
   terus-menerus mengambil snapshot.
4. **`PUBLISH=lua` menghilangkan urutan terbalik:** 0 dari 14,8 juta penerimaan, tanpa biaya latensi
   (p95 5,30 ms, maksimum 106,6 ms, lebih rendah dari varian `INCR` lalu `PUBLISH`). `before_first`
   (event yang terbit sebelum event pertama koneksi tetapi tiba sesudahnya) juga 0. Ini hasil ukur pada
   Dragonfly v2.1.0, bukan jaminan yang tertulis di dokumentasi Dragonfly.
5. **Konsumen lambat (f2):** antrean 256 penuh setelah 729 pesan terbaca (antrean + buffer socket),
   koneksi ditutup **4008**. Koneksi lain tidak terdampak (0 hilang, p95 4,98 ms).
6. **Selisih p95 antar-run** (4–9 ms) berada dalam derau mesin bersama: loadgen memakai 150–440% CPU
   di VM yang sama. Yang dibandingkan antar-run adalah kehilangan, urutan, dan maksimum, bukan p95.
7. **Sumber daya puncak (sampel 30 detik):** node ~240 MiB dengan ~1.667 koneksi, CPU 60–120%;
   Dragonfly 140 MiB, CPU 73–136%.

### Dragonfly restart (r0, r1)

| | Hasil |
| --- | --- |
| r0 (tanpa beban) | IP Dragonfly sama sebelum dan sesudah. Klien biasa dan subscriber tersambung ulang otomatis 5,9 detik setelah kill (1 detik setelah start); `resubscribe_all` memulihkan langganan. Dengan dan tanpa `UnresponsiveConfig`: hasil sama. |
| r0 `PARTITION=1` (tanpa beban) | Jaringan Dragonfly diputus 15 detik (`docker network disconnect`, tanpa FIN/RST), 60 detik total. Tidak ada reconnect: koneksi TCP yang sama pulih sendiri, ~10 detik setelah jaringan kembali (backoff retransmisi TCP); gagal 11,6–38,3 detik. Subscriber menerima semua 134 pesan yang terbit. Dengan dan tanpa `UnresponsiveConfig` 2 detik: hasil sama. |
| r1 (5.000 koneksi) | Setiap node 1× reconnect; `resubscribe_all` 1.655 kanal dalam 1,7–2,9 ms. Celah terlama kanal staf ujian 6,2 detik. Gagal selama Dragonfly mati: 132 publish dan 5–6 `claim` per node. 4 event hilang: `seq`-nya terbit tetapi pesannya tidak pernah tiba (penyebabnya, misalnya `PUBLISH` saat subscriber belum kembali, tidak dibedakan di spike ini). |
| `NOSCRIPT` | Cache skrip hilang saat restart. Node pertama yang memanggil `claim` mendapat `NOSCRIPT`, memuat ulang, dan berhasil; node lain tidak lagi mendapat `NOSCRIPT` karena cache skrip berlaku untuk seluruh server. |
| `seq` setelah data hilang | Tanpa persistensi, semua kunci `seq` hilang dan mulai lagi dari 1: 100 reset besar (kanal staf ujian) dan 13.819 `seq` mundur kecil di kanal bervolume rendah (siswa, user) yang tidak bisa dibedakan dari duplikat. |

**`UnresponsiveConfig` fred tidak membantu klien yang sibuk.** Di fred 10.1.0
(`router/types.rs`, `protocol/connection.rs`), koneksi dinyatakan tidak responsif bila tidak ada
balasan selama `max_timeout` sejak **penulisan terakhir**, dan setiap penulisan baru memperbarui waktu
itu. Klien yang menulis lebih sering dari `max_timeout` (node API) tidak pernah terdeteksi. Perintah
pub/sub tidak diperiksa sama sekali (`!command.kind.is_pubsub()`).

**Run r1 pertama tidak sah** (`results/invalid/dragonfly-exit-*`). Dragonfly tidak pernah kembali:
dengan `maxmemory` otomatis (80% memori tersedia saat start = 3,93 GiB, karena loadgen dan node memakai
~1,4 GB) dan 16 thread, Dragonfly menolak start: `There are 16 threads, so 4.00GiB are required.
Exiting...`. Run ulang memakai `--proactor_threads=4 --maxmemory=2gb`.

### Run yang dibatalkan

- `results/invalid/suspend-*`: host suspend ~6,5 menit di tengah f1. Sejak itu `sleep_until_us`
  mengikuti jam dinding dan loadgen mencatat `max_clock_jump_ms` (semua run sah ≤ 1.037 ms).
- `results/invalid/dragonfly-exit-*`: lihat di atas.
