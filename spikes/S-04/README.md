# Spike S-04 — object storage swakelola dan klien Rust

Prototipe untuk mengambil keputusan (ADR-0003), bukan kode produksi. Branch ini tidak di-merge ke `main`.

## Isi

| Path | Fungsi |
| --- | --- |
| `probe/` | `s3probe`, CLI Rust yang menguji upload streaming, unduh, range request, serta tulis/baca objek kecil dengan `aws-sdk-s3` atau `rust-s3` |
| `lib.sh` | Fungsi bersama skrip uji (menjalankan `s3probe` di kontainer, menunggu kondisi) |
| `garage/` | Compose 2/3 node Garage v2.3.0 dan node gateway `gw`, `run.sh <2n\|2n-dangerous\|3n\|2n-gw>`, `readstall.sh <2n\|3n>` |
| `seaweedfs/` | Compose 2/3 host SeaweedFS 4.56, `run.sh <2n\|3n>` |
| `summarize.js`, `table.js` | Ringkasan dan tabel dari `results/*.jsonl` |
| `results/` | Keluaran mentah: satu baris JSON per langkah, log, log peering |

Data uji sintetis dan deterministik (SHA-256 mode counter dengan seed), tanpa data pribadi. Secret
Garage dan kredensial S3 dibuat acak setiap run di folder `run/` yang di-gitignore.

## Menjalankan

Butuh Docker. `s3probe` dibangun di kontainer `rust:1.100.1`:

```bash
MSYS_NO_PATHCONV=1 docker run --rm -v "$PWD/probe:/p" -v ezcbt-cargo:/usr/local/cargo/registry \
  -v s04-target:/p/target -w /p rust:1.100.1 cargo build --release
bash garage/run.sh 2n          # juga: 2n-dangerous, 3n, 2n-gw
RPC_TIMEOUT_MSEC=30000 bash garage/run.sh 2n-gw   # gateway dengan rpc_timeout_msec diturunkan
bash garage/readstall.sh 3n    # uji ulang macet baca setelah node mati
bash seaweedfs/run.sh 2n       # juga: 3n
node summarize.js results/garage-2n.jsonl
node table.js
```

## Langkah setiap skenario

1. Upload streaming 100 MB (multipart 8 MiB) per klien, unduh ulang dan cocokkan SHA-256, tiga range request.
2. Node 1 dimatikan: baca objek lewat node 2 (bukti replikasi).
3. Node 2 dimatikan: baca dan tulis lewat node 1.
4. Node 2 dihidupkan: waktu sampai tulis pulih, sinkron ulang pasif (batas 660 detik), lalu perbaikan
   manual bila perlu.
5. Node 1 dimatikan: baca lewat node 2 data yang ditulis saat node 2 mati.

Keterbatasan: semua node berjalan di satu mesin Docker. Angka throughput hanya indikatif; yang dinilai
adalah perilaku fungsional dan ketersediaan.
