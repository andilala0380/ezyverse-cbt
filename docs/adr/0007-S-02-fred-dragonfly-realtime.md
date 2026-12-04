# ADR-0007 (ADR-S02) — `fred` dengan Dragonfly: pub/sub, `seq`, skrip Lua klaim sesi, dan fan-out WebSocket

Tanggal: 2026-12-04
Tugas: S-02 (verifikasi V-02, V-03)
Mengubah: mengisi pilihan [ADR-S02] di ARCHITECTURE-BACKEND.md §3 (baris Dragonfly); mengubah cara
membuat `seq` di §11.4; menambah konfigurasi subscriber di §11.2; menambah aturan `seq` mundur di
ARCHITECTURE-FRONTEND.md §10.3; menegaskan §8.4
Versi yang diuji: Dragonfly v2.1.0 (image sama dengan `dev/compose.yaml`), `fred` 10.1.0, axum 0.8.9,
tokio 1.54.1
Bukti: branch `spike/S-02-dragonfly-realtime`, folder `spikes/S-02/` (prototipe `s02probe`, `run.sh`,
`README.md`, `results/`)

Nomor 0006 tidak dipakai: ARCHITECTURE-BACKEND.md §13 dan TASKLIST F1-12 sudah menyebut ADR-0006 untuk
porting aturan penilaian.

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §11 menyebarkan event lewat Dragonfly. Setiap node berlangganan dengan satu klien subscriber, lalu
meneruskan pesan ke koneksi WebSocket lokal lewat antrean terbatas (penuh → kode 4008). Setiap event
membawa `seq` dari `INCR t:{tid}:seq:{topic}` yang dibuat sebelum `PUBLISH`. Klien yang melihat `seq`
melompat mengambil snapshot REST (FE §10.3). BE §8.4 menjalankan `SessionRegistry.claim` sebagai satu
skrip Lua agar hanya satu perangkat yang aktif, walaupun beberapa node menerima login bersamaan.

BE §20 meminta dua verifikasi:

- **V-02:** `fred` dengan Dragonfly untuk pub/sub, `INCR`, skrip Lua `SessionRegistry.claim`, dan
  reconnect.
- **V-03:** latensi event pada 3 node + Dragonfly dengan 5.000 koneksi.

Kriteria lulus S-02: 5.000 koneksi di 3 node dengan p95 latensi event < 1 detik, dan skrip Lua tetap
atomik saat 3 node login bersamaan (tepat 1 sesi menang).

## Opsi

| | Pilihan yang diuji |
| --- | --- |
| Kapasitas kanal broadcast `fred` (`broadcast_channel_capacity`) | 32 (bawaan) dan 1024 |
| Pembuatan `seq` | (A) `INCR` lalu `PUBLISH` sebagai dua perintah, sesuai BE §11.4; (B) keduanya dalam satu skrip Lua |
| `claim` | Skrip Lua lewat `EVALSHA`. Kontrol negatif: keputusan yang sama dibuat di Rust (`HMGET` + `EXISTS`, lalu `HSET`) |
| Deteksi koneksi mati | Bawaan `fred`, dan `UnresponsiveConfig { max_timeout: 2 s }` |

## Hasil pengukuran

Lingkungan: satu mesin Windows 11, Docker Desktop di WSL2 (16 CPU, 7,4 GB RAM untuk VM). Dragonfly,
3 node `s02probe`, dan loadgen berjalan sebagai kontainer di VM itu, jadi angka sumber daya hanya
indikatif. Data sintetis: 2 tenant, 10 ujian.

### Profil beban

- 4.900 koneksi siswa, masing-masing di kanal `user` dan `exam:{eid}:students`.
- 100 koneksi staf, masing-masing di kanal `staff` dan `exam:{eid}:staff`.
- Koneksi dibagi rata ke 3 node, jadi setiap kanal ujian punya penerima di semua node.
- Event: kanal staf ujian 245/detik total, diterbitkan dari ketiga node; siaran ke 490 siswa per ujian
  tiap 30 detik; kanal user 20/detik.
- Latensi diukur sebagai waktu terima di klien dikurangi waktu sebelum `INCR`.

Profil ini adalah desain uji, bukan angka produk.

### Klaim sesi (`SessionRegistry.claim`)

Di setiap putaran, 3 proses memanggil `claim` untuk user yang sama pada mikrodetik yang sama, masing-masing
dengan perangkat berbeda.

| # | Kasus | Putaran | Hasil |
| --- | --- | --- | --- |
| c2 | Perangkat d0 online; node 0 login ulang dengan d0, node 1–2 dengan perangkat lain | 10.000 | **Tepat 1 `OK` di 10.000 putaran** (d0, mencabut sesi lama); 20.000 `ACCOUNT_IN_USE`; 0 pelanggaran |
| c1 | Belum ada sesi dan presence; 3 perangkat berbeda | 10.000 | Skrip menerima ketiganya berurutan dan mengembalikan `old_sid` setiap kali. Di akhir tepat 1 sesi aktif; **0 sesi yatim**, 0 sesi dicabut dua kali |
| c3 | **Kontrol negatif:** non-atomik, kasus c1 | 10.000 | **9.995 putaran punya sesi yatim** (19.604 sesi yang tetap berlaku tanpa pernah dicabut) |

Sesi yatim adalah sesi yang tidak aktif di kunci `session` dan tidak pernah dikembalikan sebagai `old_sid`.
Akibatnya perangkat kedua tetap berlaku. Kontrol c3 membuktikan detektor ini bisa gagal.

Hasil lain:

- **`INCR` serentak (q1):** 3 × 100.000 `INCR` dari 3 proses menghasilkan nilai akhir 300.000 dan 300.000
  nilai berbeda, ~118.000–132.000 `INCR`/detik per proses.
- **Kunci yang dideklarasikan:** menurut dokumentasi Dragonfly, skrip secara bawaan hanya boleh menyentuh
  kunci yang dideklarasikan di `KEYS`. Skrip `claim` mendeklarasikan `t:{tid}:session:{uid}` dan
  `t:{tid}:presence:{uid}` dan berjalan tanpa galat. Skrip yang melanggar aturan itu tidak diuji.

### Fan-out 5.000 koneksi

| Run | Durasi | p50 / p95 / p99 / maks (ms) | Event hilang | Tiba tidak berurutan | Pesan dibuang `fred` (`Lagged`) |
| --- | --- | --- | --- | --- | --- |
| (A), kapasitas 32 | 600 s | 2,05 / 4,06 / 13,85 / 376,8 | **2.839** | 2.133.484 (14%) | **419** |
| (A), kapasitas 1024 | 600 s | 2,32 / 9,10 / 28,98 / 435,2 | 0 | 2.094.105 (14%) | 0 |
| **(B), kapasitas 1024** | 600 s | 2,30 / 5,30 / 11,90 / **106,6** | 0 | **0** | 0 |
| (A), 1024, + 1 konsumen lambat | 180 s | 2,22 / 4,98 / 16,19 / 124,7 | 0 | 559.666 | 0 |

Setiap run 600 detik berisi ~14,8 juta penerimaan, dengan 5.000 dari 5.000 koneksi tersambung dan 0 galat.

Catatan:

1. **Kriteria latensi terpenuhi di semua run:** p95 < 10 ms, jauh di bawah 1 detik.
2. **Kapasitas bawaan 32 menghilangkan event.** `fred` meneruskan pesan subscriber lewat kanal broadcast
   tokio. Bila loop dispatch tertinggal sesaat, pesan tertua dibuang (`RecvError::Lagged`). Dengan
   kapasitas 1024, tidak ada pesan yang dibuang.
3. **(A) membuat urutan terbalik.** Tiga node menerbitkan ke kanal yang sama, dan urutan nilai `INCR`
   tidak sama dengan urutan `PUBLISH`. Sekitar 14% event tiba sesudah event ber-`seq` lebih besar.
   Celah itu terisi dalam p50 0,38 ms, p99 10,3 ms, maksimum 288 ms. Klien yang mengambil snapshot setiap
   kali `seq` melompat (FE §10.3) akan mengambil snapshot terus-menerus.
4. **(B) menghilangkan urutan terbalik** (0 dari 14,8 juta) dan tidak menambah latensi. Ini hasil ukur
   pada Dragonfly v2.1.0, bukan jaminan tertulis dokumentasi Dragonfly.
5. **Konsumen lambat:** antrean keluar 256 penuh, lalu koneksi ditutup **4008**. Koneksi lain tidak
   terdampak.
6. **Sumber daya puncak** (sampel 30 detik): node ~240 MiB untuk ~1.667 koneksi, CPU 60–120%; Dragonfly
   ~140 MiB, CPU 73–136%.
7. Selisih p95 antar-run (4–9 ms) berada dalam derau mesin bersama. Loadgen memakai 150–440% CPU di VM
   yang sama.

### Gangguan Dragonfly

| Uji | Hasil |
| --- | --- |
| Dragonfly di-kill dan dinyalakan 5 detik kemudian, 5.000 koneksi, tanpa volume data | Setiap node tersambung ulang otomatis (`ReconnectPolicy` bawaan) dan berlangganan ulang 1.655 kanal dalam 1,7–2,9 ms (`resubscribe_all`). Celah event terlama 6,2 detik. Selama Dragonfly mati, 132 publish dan 5–6 `claim` gagal per node. 4 event hilang. |
| Cache skrip setelah restart | Panggilan `EVALSHA` pertama mendapat `NOSCRIPT`. Skrip dimuat ulang dan panggilan diulang. Cache berlaku untuk seluruh server, jadi node lain tidak mendapat `NOSCRIPT` lagi. |
| `seq` setelah data hilang | Semua kunci `seq` mulai lagi dari 1: `seq` mundur di setiap kanal. |
| Restart dengan `maxmemory` otomatis | **Dragonfly menolak start:** `There are 16 threads, so 4.00GiB are required. Exiting...`. `maxmemory` otomatis adalah 80% memori yang tersedia saat start (3,93 GiB, karena proses lain memakai memori), dan Dragonfly mensyaratkan 256 MiB per thread. Realtime tidak kembali sampai Dragonfly dinyalakan dengan konfigurasi lain. |
| Partisi jaringan 15 detik (tanpa FIN/RST), tanpa beban | Tidak ada reconnect. Koneksi TCP yang sama pulih sendiri ~10 detik setelah jaringan kembali (backoff retransmisi TCP). Perintah gagal karena batas waktu perintah (Q-035) selama partisi. |
| `UnresponsiveConfig` | Tidak berpengaruh di kedua uji. Di `fred` 10.1.0, waktunya dihitung sejak **penulisan terakhir**, dan setiap penulisan baru memperbaruinya. Klien yang menulis lebih sering dari `max_timeout` tidak pernah dianggap tidak responsif. Perintah pub/sub tidak diperiksa sama sekali. |

## Keputusan yang diusulkan

1. **`fred` dipakai untuk semua akses Dragonfly** (mengisi [ADR-S02] di BE §3):
   - fitur tambahan di workspace: `i-pubsub`, `i-scripts`, `i-hashes`, `subscriber-client`
     (yang diuji spike ini; `i-keys` sudah ada);
   - klien biasa tetap memakai `infrastructure::dragonfly::connect` (F0-06): `ReconnectPolicy` bawaan dan
     `default_command_timeout` = `DRAGONFLY_COMMAND_TIMEOUT_MS`.
2. **Subscriber per node** (BE §11.2):
   - `SubscriberClient` (`build_subscriber_client`), dengan kebijakan reconnect dan batas waktu yang sama;
   - `broadcast_channel_capacity = 1024`, ditetapkan di kode pembuat subscriber, bukan nilai bawaan 32;
   - `Lagged` tidak diabaikan: jumlahnya dicatat sebagai metrik (pesan yang hilang di node);
   - setelah setiap reconnect: `resubscribe_all`, di bawah kunci yang sama dengan `SUBSCRIBE`/`UNSUBSCRIBE`
     TopicRouter, agar refcount dan langganan di Dragonfly tidak berselisih.
3. **`seq` dibuat dengan opsi (B):** satu skrip Lua menjalankan `INCR t:{tid}:seq:{topic}` lalu `PUBLISH`
   amplop yang sudah berisi nilai itu. Skrip ini menggantikan dua perintah terpisah di BE §11.4. Kunci
   `seq` dideklarasikan di `KEYS`; kanal diteruskan sebagai argumen.
4. **Skrip Lua** (`claim` dan publish):
   - dipanggil dengan `EVALSHA`;
   - saat galat `NOSCRIPT`, skrip dimuat ulang dengan `SCRIPT LOAD` lalu panggilan diulang sekali;
   - semua kunci yang disentuh skrip dideklarasikan di `KEYS`.
5. **`SessionRegistry.claim` BE §8.4 dipertahankan apa adanya** sebagai satu skrip Lua. Pola ini lulus
   tepat 1 pemenang dan 0 sesi yatim di 3 node serentak.
6. **Klien (FE §10.3):**
   - `seq` lebih besar dari `seq` terakhir + 1 → snapshot (tetap);
   - **`seq` ≤ `seq` terakhir → snapshot**, karena artinya data `seq` di Dragonfly hilang (restart tanpa
     persistensi, atau failover ke replika yang tertinggal).

   Dengan opsi (B), kedua kondisi itu hanya muncul saat ada gangguan.
7. **Dragonfly dijalankan dengan `--proactor_threads` dan `--maxmemory` eksplisit** di setiap lingkungan,
   dengan syarat `maxmemory` ≥ 256 MiB × `proactor_threads`. Nilai produksi ditentukan bersama ukuran
   perangkat keras (S-03, Q-005).
8. **`UnresponsiveConfig` tidak dipakai.** Batas waktu perintah (Q-035) tetap menjadi pengaman untuk
   koneksi setengah terbuka.

## Alternatif

- **Kapasitas broadcast bawaan (32):** kehilangan event terukur pada beban uji. Klien memang bisa menutup
  celah lewat snapshot, tetapi pengawas akan sering melihat snapshot ulang tanpa sebab yang jelas.
- **Opsi (A), dengan klien yang menunda snapshot sampai celah terisi:** bisa bekerja, karena celah terisi
  dalam p99 10 ms dan maksimum 288 ms. Tetapi:
  - klien butuh jendela tunggu yang angkanya hanya berasal dari satu mesin uji;
  - `seq` mundur menjadi kejadian normal, sehingga klien tidak bisa membedakannya dari data `seq` yang
    hilang;
  - (B) tidak lebih lambat.
- **Satu node penerbit per kanal:** urutan terjaga tanpa Lua, tetapi event ujian berasal dari node mana pun
  yang menerima request, jadi perlu penerusan antar-node.
- **`claim` non-atomik:** gagal di 9.995 dari 10.000 putaran (c3).
- **`UnresponsiveConfig`:** tidak mendeteksi apa pun pada klien yang sibuk (lihat hasil).

## Konsekuensi

- **Tugas yang terdampak:**
  - **F0-11** (`SessionRegistry`): skrip `claim` dengan `EVALSHA` + muat ulang `NOSCRIPT`, kedua kunci
    dideklarasikan, dan fitur `fred` di butir 1;
  - **F0-19** (gateway WebSocket): `SubscriberClient` dengan kapasitas 1024, metrik `Lagged`,
    `resubscribe_all` setelah reconnect, publish lewat skrip Lua, dan tes realtime 2 node (BE §18) yang
    memeriksa `seq` berurutan dan 4008;
  - **frontend:** aturan `seq` mundur.
- **`dev/compose.yaml`** belum memasang `--proactor_threads` dan `--maxmemory`. Di mesin dengan banyak CPU
  dan memori terbatas, Dragonfly dev bisa menolak start setelah restart. Nilai eksplisit dipasang di tugas
  pertama yang menyentuh realtime (F0-11 atau F0-19).
- **Dragonfly tidak tersedia:**
  - `claim` gagal, jadi login siswa ikut gagal selama gangguan (uji: 5–6 panggilan per node dalam ~7
    detik);
  - PRD 7.4 hanya mengatur simpan jawaban dan submit saat Dragonfly tidak tersedia. Perilaku login saat
    itu tidak diputuskan di ADR ini, tetapi ditanyakan di Q-040 (F0-11 menunggu jawabannya).
- **Event bisa hilang saat Dragonfly restart** (4 dalam uji). Hal ini sesuai PRD 7.4 dan BE §11.6: klien
  menutup celah lewat `seq` + snapshot, dan state penting selalu dibaca dari PostgreSQL.
- **Failover ke replika** (BE §19) bisa membuat `seq` mundur, karena replikasi asinkron. Aturan klien di
  butir 6 menangani kasus ini.
- **Urutan pada opsi (B)** adalah hasil ukur Dragonfly v2.1.0. Tes realtime F0-19 harus menjaganya,
  agar regresi saat versi Dragonfly naik ketahuan.
- **Belum diverifikasi:**
  - partisi jaringan lebih lama dari 15 detik, dan partisi sepihak (hanya subscriber satu node yang
    terputus, sementara node lain tetap menerbitkan);
  - keepalive TCP sebagai pendeteksi koneksi mati;
  - Dragonfly dengan replika dan failover (F4);
  - beban dan perangkat keras produksi (S-03, Q-005);
  - penggabungan `participant_progress` dan `progress_batch` (BE §11.5). Profil uji menerbitkan event
    mentah tanpa penggabungan, jadi lebih berat dari rencana produk.
- BE §11.2, §11.4, dan FE §10.3 belum ditulis ulang. ADR ini yang berlaku setelah `Accepted`
  (AGENT.md §1.1) sampai dokumen diperbarui lewat perubahan kontrak.

## Status

Accepted — disetujui pemilik produk pada 2026-12-04.
