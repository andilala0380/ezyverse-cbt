# ADR-0003 (ADR-S04) — Object storage swakelola dan klien Rust

Tanggal: 2026-12-02
Tugas: S-04 (verifikasi V-05)
Mengubah: mengisi pilihan [ADR-S04] di ARCHITECTURE-BACKEND.md §3 (baris Object storage), §14, dan §19.2
(baris Object storage); menambah gateway Garage di host app A/B pada topologi §19.1
Versi yang diuji: Garage v2.3.0, SeaweedFS 4.56, `aws-sdk-s3` 1.163, `rust-s3` 0.37.2
Bukti: branch `spike/S-04-object-storage`, folder `spikes/S-04/` (prototipe, skrip, `results/`)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §14 membutuhkan object storage S3-compatible swakelola untuk media soal, foto, ekspor, impor, dan
tanda tangan, dengan upload streaming lewat backend (media sampai 100 MB) dan unduhan dengan range request.
BE §19.1 menempatkan satu node object storage di setiap host data, sehingga ada **2 node**. Kandidat di
BE §19.2: MinIO, Garage, SeaweedFS. Kandidat klien di BE §3: `aws-sdk-s3` atau `rust-s3`. Aplikasi
mengenal satu alamat object storage (`S3_ENDPOINT`, BE §4).

Kriteria lulus S-04: upload streaming 100 MB, range request, replikasi 2 node, pemulihan 1 node mati,
serta perbandingan lisensi dan pemeliharaan. Atas persetujuan pemilik produk, spike juga menguji
topologi 3 node (node ketiga sebagai saksi) sebagai pembanding.

## Opsi

### Server

| | MinIO (edisi komunitas) | Garage | SeaweedFS |
| --- | --- | --- | --- |
| Lisensi | AGPL-3.0 | AGPL-3.0 | Apache-2.0 |
| Status | Image resmi berhenti Okt 2025; repositori mode pemeliharaan Des 2025, lalu diarsipkan 2026; image `minio/minio` hilang dari Docker Hub Sep 2026 | Aktif; v2.3.0 (Apr 2026); hibah NLnet 2026 untuk keandalan dan kinerja | Aktif; rilis sering (4.56, Nov 2026) |
| Pengembang | MinIO Inc. (fokus ke produk komersial AIStor) | Deuxfleurs (organisasi nirlaba) | Pemelihara utama Chris Lu; ada edisi Enterprise komersial |
| Bentuk | Satu binary | Satu binary Rust | Beberapa proses: master, volume, filer (dengan penyimpanan metadata), gateway S3 |
| Catatan | Tidak ada patch keamanan lagi untuk edisi komunitas | Replikasi per partisi dengan quorum; `bootstrap_peers` wajib diisi; node gateway tanpa kapasitas bisa dipasang di host mana pun | Perbaikan replikasi otomatis (*self-healing*) hanya di edisi Enterprise; edisi komunitas lewat `volume.fix.replication -apply` |

MinIO dinilai dari dokumen saja dan **gugur** karena tidak lagi dipelihara. Garage dan SeaweedFS diuji langsung.

Sumber: [pinggy](https://pinggy.io/blog/minio_archived_self_hosted_s3_alternatives/),
[StableBuild](https://www.stablebuild.com/blog/minio-images-disappeared-from-docker-hub),
[Vegard IT](https://vegardit.com/en/blog/minio-alternatives/),
[konfigurasi Garage](https://garagehq.deuxfleurs.fr/documentation/reference-manual/configuration/),
[hibah NLnet Garage](https://garagehq.deuxfleurs.fr/blog/2026-04-performance-reliability/),
[LWN tentang Garage](https://lwn.net/Articles/1077739/),
[README SeaweedFS](https://raw.githubusercontent.com/chrislusf/seaweedfs/master/README.md).
Teks bantuan SeaweedFS 4.56 sendiri menyebut *self-healing storage* sebagai fitur Enterprise.

### Klien Rust

| | `aws-sdk-s3` 1.163 | `rust-s3` 0.37.2 |
| --- | --- | --- |
| Pemeliharaan | SDK resmi AWS, dibangkitkan dari model Smithy, rilis rutin | Satu pemelihara; pernah terkena advisory RustSec lewat dependensi transitif |
| Jumlah crate (Linux, tanpa TLS) | 139 (dengan `aws-smithy-http-client`) | 125 |
| Crate TLS/kripto pada konfigurasi HTTP | tidak ada (`aws-lc`, `ring`, `rustls` tidak tertarik) | tidak ada |
| Lisensi semua crate | sesuai allowlist Q-008 | sesuai allowlist Q-008 |
| Upload streaming | Multipart manual: bagian 8 MiB dikirim berurutan | `put_object_stream` mengirim sampai 100 bagian 8 MiB sekaligus sesuai RAM tersedia |

## Hasil pengukuran

Lingkungan: satu mesin Windows 11, Docker Desktop (16 CPU, 7,4 GB RAM untuk VM), semua node sebagai
kontainer dengan volume terpisah. Data uji sintetis dan deterministik. Semua angka berasal dari **satu
klien tanpa beban bersamaan**. Throughput hanya indikatif dan bukan dasar keputusan; perilaku di bawah
beban diuji di Gerbang 1 (F1-16, PRD 10.1).

### Uji 1–2: upload streaming 100 MB dan range request

Semua kombinasi lulus: SHA-256 hasil unduh cocok dengan sumber, dan tiga range request (awal, tengah tidak
sejajar blok, 1000 byte terakhir) mengembalikan `Content-Range` dan isi yang benar.

| Skenario | Klien | Upload MB/s | Memori puncak klien saat upload (MiB) | Unduh MB/s |
| --- | --- | --- | --- | --- |
| Garage 2 node | `aws-sdk-s3` (checksum bawaan) | 62,5 | 25 | 248 |
| Garage 2 node | `aws-sdk-s3` (checksum `WhenRequired`) | 64,9 | 24 | 252 |
| Garage 2 node | `rust-s3` | 85,5 | **207** | 265 |
| Garage 2 node lewat gateway | `aws-sdk-s3` (checksum `WhenRequired`) | 49,7 | 24 | — |
| Garage 3 node | `aws-sdk-s3` (checksum bawaan) | 65,3 | 25 | 276 |
| Garage 3 node | `rust-s3` | 82,8 | **207** | 265 |
| SeaweedFS 2 node | `aws-sdk-s3` (checksum bawaan) | 106,4 | 25 | 1417 |
| SeaweedFS 2 node | `aws-sdk-s3` (checksum `WhenRequired`) | 114,8 | 24 | 1440 |
| SeaweedFS 2 node | `rust-s3` | 128,0 | **207** | 1262 |
| SeaweedFS 3 node | `aws-sdk-s3` (checksum bawaan) | 79,5 | 25 | 1092 |
| SeaweedFS 3 node | `rust-s3` | 100,0 | **207** | 1470 |

Tabel lengkap (termasuk Garage mode `dangerous`): `spikes/S-04/results/tabel-streaming.md`.
Checksum bawaan `aws-sdk-s3` maupun `WhenRequired` diterima kedua server.

### Uji 3–4: replikasi dan pemulihan saat 1 node mati

| Skenario | Baca saat node 1 mati | Tulis saat 1 node mati | Tulis pulih setelah node kembali | Data yang ditulis saat outage sampai ke node yang tadi mati |
| --- | --- | --- | --- | --- |
| Garage 2 node, `consistent` | ya (100 MB, 250 MB/s) | **tidak** (503, quorum) | 12–15 detik | Tidak ada tulis yang diterima; lihat catatan 2 |
| Garage 2 node, `dangerous` | ya | ya | 1 detik | **Tidak** dalam 660 detik tanpa tindakan; setelah `garage repair tables` + `blocks`: 2 detik |
| Garage 3 node, rf 3 | ya; lihat catatan 3 | ya | 0–1 detik | **Tidak** dalam 660 detik tanpa tindakan; setelah `garage repair`: 1 detik (run pertama) |
| SeaweedFS 2 node (master di host 1) | ya, meski master mati (79 MB/s) | **tidak** (500), baik host 1 maupun host 2 yang mati | 2 detik lewat host 2; 14 detik lewat host 1 | Tidak ada tulis yang diterima |
| SeaweedFS 3 node (master raft) | ya | ya; tulis pertama saat host 1 mati 21 detik (pergantian master); upload 10 MB saat host 2 mati 8 detik | 1–10 detik | Ya, tanpa tindakan (0 volume kurang replika setelah 15 detik) |

### Uji 5: jalur failover lewat gateway Garage

Uji 3–4 memakai alamat node yang hidup. Dengan satu `S3_ENDPOINT`, aplikasi butuh satu alamat yang tetap
bekerja saat salah satu node data mati. Uji ini memasang node gateway Garage (`layout assign -g`, tanpa
kapasitas) yang mewakili host app; klien hanya berbicara ke gateway. Klaster sama dengan Garage 2 node
`consistent`.

| Langkah | Node 1 mati | Node 2 mati |
| --- | --- | --- |
| Baca 100 MB segera setelah node mati | benar, tetapi **300,8 detik** | 0,72 detik |
| Baca objek kecil segera setelah node mati | 0,004 detik | 0,002 detik |
| Tulis | 503 (quorum) | 503 (quorum) |
| Baca 100 MB 30 detik kemudian | 0,68 detik | 0,72 detik |
| Tulis pulih setelah node kembali | 12 detik | 10 detik |

Penyebab macet diuji dengan menjalankan ulang uji 5 memakai `rpc_timeout_msec = 30000`
(`results/garage-2n-gw-rpc30000ms.jsonl`). Timeout RPC bawaan di kode Garage adalah 300 detik, cocok dengan
300,8 detik di atas.

- Baca 100 MB segera setelah node 1 mati tidak lagi menunggu 300 detik, tetapi **gagal**: aliran data berhenti
  total, lalu perlindungan *stalled stream* bawaan `aws-sdk-s3` memutus unduhan.
- Baca objek kecil berikutnya berhasil setelah tepat 30,0 detik.
- Baca 30 detik kemudian normal (0,70 detik), node 2 mati tidak menimbulkan jeda, dan tulis pulih 12 dan
  23 detik setelah node kembali.

Kesimpulan: selama gateway belum menganggap node mati, request yang diarahkan ke node itu menunggu sampai
`rpc_timeout_msec` habis. Menurunkan nilainya memperpendek jendela itu, tetapi request yang sedang berjalan
bisa gagal dan harus diulang oleh aplikasi.

Catatan:

1. **Garage butuh `bootstrap_peers`.** Pada run pertama tanpa itu, node yang di-restart sebelum daftar peer
   tersimpan tidak pernah menyambung kembali, sehingga klaster 2 node tetap tidak bisa ditulis lebih dari
   180 detik setelah kedua node hidup (`results/tanpa-bootstrap-*`). Dengan `bootstrap_peers`, tulis pulih
   dalam 12–15 detik.
2. **Galat tulis bukan jaminan tidak tertulis.** Di Garage 2 node, `PUT` objek kecil yang dibalas 503 saat
   node 2 mati tetap tersimpan dan muncul di node 2 setelah sinkron (terlihat di dua run).
3. **Garage: baca besar macet sekitar 300 detik.** Terlihat dua kali: (a) 3 node, baca 100 MB lewat node 2
   yang dimulai sekitar 30 detik setelah node 1 mati (bisa direproduksi, `results/garage-3n-readstall.jsonl`);
   (b) gateway, baca 100 MB yang dimulai segera setelah node 1 mati (uji 5). Isi tetap benar. Baca langsung
   ke node yang hidup di klaster 2 node tidak pernah macet.
4. Satu run Garage 2 node terganggu crash Docker Desktop dan diulang
   (`results/gagal-docker-crash-garage-2n.jsonl`). Pada rerun Garage 3 node, waktu sinkron setelah repair
   tercatat 816 detik, melebihi batas tunggu 300 detik. Ini menandakan pemeriksaan ukuran data sendiri
   sangat lambat saat itu, sehingga angka itu tidak dipakai.

## Keputusan yang diusulkan

1. **Server: Garage v2.x** (diuji v2.3.0), **2 node** sesuai BE §19.1, `replication_factor = 2`,
   `consistency_mode = "consistent"`, `db_engine = "lmdb"`, `bootstrap_peers` berisi semua node, hanya di
   jaringan privat (BE §19.3).
   - Alasan: lulus keempat uji, satu binary dengan sedikit komponen untuk dioperasikan, dan proyeknya aktif.
     Dengan 2 host data, Garage dan SeaweedFS berperilaku sama: baca tetap jalan, tulis berhenti. Garage
     lebih sederhana dan tidak punya titik gagal tunggal di master.
   - Mode `dangerous` tidak dipakai, karena data yang ditulis saat outage hanya ada di satu node sampai
     perbaikan manual.
   - Topologi 3 node Garage tidak diusulkan sekarang. Dengan 2 host data, node ketiga berarti host tambahan.
2. **Jalur akses: node gateway Garage di host app A dan B.** Setiap host app menjalankan satu node Garage
   tanpa kapasitas, dan `S3_ENDPOINT` menunjuk ke gateway lokal di host itu. Gateway meneruskan request ke
   node data yang hidup, sehingga tidak perlu load balancer atau logika failover di aplikasi (uji 5).
   - Sesaat setelah node data mati ada jendela tunggu sepanjang `rpc_timeout_msec` (uji 5). Nilai bawaan
     300 detik terlalu lama untuk unduhan media saat ujian, jadi `rpc_timeout_msec` diturunkan. Spike hanya
     menguji 30000; nilai produksi ditetapkan dan diuji di F4, karena nilai yang terlalu kecil bisa memutus
     RPC normal di bawah beban.
   - Aplikasi memasang timeout di klien S3 dan mengulang baca yang gagal karena timeout atau aliran terhenti.
3. **Klien: `aws-sdk-s3`** dengan `default-features = false` (fitur `rt-tokio`, `behavior-version-latest`) dan
   `aws-smithy-http-client` tanpa TLS, `force_path_style(true)`, serta upload multipart 8 MiB yang dikirim
   berurutan dari stream request. Upload multipart yang gagal di tengah diakhiri dengan
   `AbortMultipartUpload` agar bagian yang sudah terkirim tidak tertinggal di storage.
   - Alasan: memori per upload konstan (sekitar 25 MiB untuk 100 MB) dan SDK dipelihara resmi.
   - `rust-s3` tidak dipilih: satu upload 100 MB memakai 207 MiB, dan pemakaian itu bertambah dengan jumlah
     upload yang berjalan bersamaan.
4. MinIO tidak dipakai.

## Konsekuensi

- **Upload berhenti selama satu host data mati.** Baca (media soal saat ujian) tetap dilayani dari node
  yang hidup, tetapi tulis gagal sampai node kembali. Yang terdampak:
  - Persiapan ujian oleh staf: upload media dan gambar soal (QB-04, QB-06), ZIP foto peserta (MST-03),
    impor, serta logo dan tanda tangan di profil sekolah (SET-01).
  - Job worker yang menulis file: `export_results` dan `export_tenant_data` (BE §12). Job ini perlu bisa
    diulang setelah storage pulih.
  - Pengerjaan ujian oleh siswa dan pengisian Berita Acara (ADM-04) tidak menulis ke object storage.

  Ini perlu diterima pemilik produk. Bila tidak bisa diterima, alternatifnya adalah SeaweedFS 3 host (master
  raft dan volume server di host ketiga), yang dalam uji ini tetap bisa ditulis saat 1 node mati tanpa
  perbaikan manual. Harganya: host ketiga dengan disk sekitar 2/3 ukuran data, lebih banyak komponen, dan
  perbaikan replika permanen yang manual di edisi komunitas.
- **Kapasitas:** dengan `replication_factor = 2` pada 2 node, setiap node menyimpan 100% data. Disk tiap
  host data harus muat seluruh file semua tenant ditambah ruang tumbuh.
- **Replikasi bukan backup.** Penghapusan atau kerusakan ikut tereplikasi ke kedua node. Backup object
  storage ke lokasi kedua (BE §19.1) belum punya pemilik tugas dan target: **Q-015**.
- **Objek yatim.** Karena `PUT` yang gagal bisa tetap tersimpan (catatan 2), baris `media` hanya dibuat
  setelah upload berhasil, dan pembersihan objek tanpa baris diperlukan. Rinciannya ditentukan di tugas
  media, bukan di ADR ini.
- **Operasional** (runbook deploy F4):
  - `bootstrap_peers` wajib diisi di semua node, termasuk gateway.
  - Setelah node kembali dari mati, jalankan `garage repair -a --yes tables` dan `garage repair -a --yes blocks`.
  - Pantau status klaster.
- **Lisensi AGPL-3.0:** Garage dijalankan sebagai layanan terpisah tanpa modifikasi, sehingga kode Ezyverse
  tidak terikat AGPL. Bila Garage dimodifikasi, sumber modifikasi wajib ditawarkan. Q-008 hanya mengatur
  dependensi Rust, jadi penerimaan lisensi server ini keputusan tersendiri yang diambil lewat ADR ini.
- **Klien di jaringan privat tanpa TLS.** Bila object storage dipindah ke luar jaringan privat, TLS
  memerlukan fitur klien tambahan dan pemeriksaan lisensi ulang (`aws-lc`).
- **Belum diverifikasi** dan perlu dicek sebelum produksi:
  - throughput dan memori di bawah beban bersamaan (Gerbang 1, F1-16),
  - throughput di 2 mesin fisik dan perilaku saat host benar-benar mati, bukan kontainer dihentikan (F4),
  - nilai `rpc_timeout_msec` produksi dan pengaruhnya di bawah beban (F4),
  - opsi `rpc_ping_timeout_msec` untuk deteksi node mati, yang belum diuji.
- BE §3, §14, §19.1, dan §19.2 belum ditulis ulang. ADR ini yang berlaku setelah `Accepted` (AGENT.md §1.1)
  sampai dokumen diperbarui lewat perubahan kontrak.

## Status

Accepted — disetujui pemilik produk pada 2026-12-02 (sebelum F0-03).
