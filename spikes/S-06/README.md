# Spike S-06: reverse proxy dengan TLS on-demand

Tugas S-06 (BE §19.2, V-07, PRD PLT-07), tahap (a) dari Q-141 opsi c. Prototipe ini bukan kode produksi
dan tidak di-merge ke `main`. Keputusannya ada di ADR-S06 (`docs/adr/0014-S-06-reverse-proxy-tls.md`).

**Semua sertifikat diterbitkan Pebble** (server ACME uji dari Let's Encrypt), bukan Let's Encrypt.
Penerbitan sungguhan adalah tahap (b), sebelum ADR `Accepted`. HyperNGX tidak tersedia (Q-141), jadi
pembandingnya Nginx Proxy Manager publik. Data sintetis (tenant seed `sekolah-a`, akun `e2e-*`).

## Susunan

| Kontainer | IP (`172.30.6.0/24`) | Peran |
| --- | --- | --- |
| `bind` | .53 | DNS otoritatif tiruan untuk `goschool.id`, `ezyverse.id`, `sekolah-uji.sch.id`; menerima pembaruan RFC 2136 bertanda TSIG (DNS-01) |
| `pebble` | .10 | ACME uji; memvalidasi lewat `bind` |
| `ask` | .11 | Prototipe `on_demand_tls.ask`: membaca `tenant_domains` (subdomain di bawah domain induk, atau domain kustom dengan `verified_at`) |
| `api` | .12 | `ezcbt-api` dev (binary debug), juga di jaringan `ezcbt-dev_default` |
| `caddy` | .20 | Caddy 2.11.9 + modul `caddy-dns/rfc2136`; `Caddyfile.ondemand` atau `Caddyfile.wildcard` |
| `npm` | .30 | Nginx Proxy Manager 2.17.1; certbot ke Pebble lewat `LE_SERVER` |

DNS: `*` di tiap zona → Caddy (.20); `npm-a.goschool.id`, `npm-c.ezyverse.id`, `npm.sekolah-uji.sch.id`,
dan `npm-baru.*` → NPM (.30).

## Menjalankan

Butuh lingkungan dev yang berjalan (`make dev-up`, migrasi, seed, `dev/e2e-users.sh`) dan binary
`target/debug/ezcbt-api` di volume `ezcbt-target`.

```sh
./run.sh setup                 # kunci TSIG, zona, kata sandi NPM di .run/ (diabaikan git); data uji tenant_domains
./run.sh up ondemand           # atau: up wildcard
./run.sh probe sekolah-a.goschool.id=ok belum.sekolah-uji.sch.id=fail
./run.sh npm-add npm-a.goschool.id
./run.sh xff cbt.sekolah-uji.sch.id e2e-staf
./run.sh soak sekolah-a.goschool.id e2e-siswa 3600
./run.sh down                  # hapus kontainer, volume, dan data uji
```

Masa berlaku sertifikat Pebble: 30 menit untuk Caddy (`pebble-caddy.json`), agar perpanjangan terjadi
selama uji WebSocket 1 jam. NPM memakai Pebble yang sama.

## Hasil mentah (`results/`)

| Berkas | Skenario |
| --- | --- |
| `s1-caddy-ondemand.jsonl` | 1 + 3: on-demand per host di Caddy, percobaan pertama (terbit) dan kedua (cache); host belum terverifikasi dan tidak terdaftar |
| `s1-npm.jsonl`, `s4-npm-add.jsonl` | 1 + 3 + 4: host didaftarkan lewat API NPM. Baris `npm-baru` di `s1-npm.jsonl` keliru terarah ke Caddy (DNS wildcard); penggantinya `s3-npm-unregistered.jsonl` |
| `s2-caddy-wildcard.jsonl`, `s2-caddy-wildcard-log.txt` | 2: wildcard DNS-01 (instance kedua, .21) |
| `s2-caddy-apex.jsonl` | 2: `goschool.id` sebelum dan sesudah ditulis di blok wildcard |
| `s3-ask-calls.txt`, `s3-ask-down.jsonl` | 3: panggilan pemeriksaan domain per host; perilaku saat layanan itu mati |
| `s4-caddy-new-domain.jsonl` | 4: domain kustom baru di `tenant_domains` tanpa reload Caddy |
| `s5-renewal.txt` | 5: perpanjangan selama uji WebSocket |
| `s6-ws-caddy.jsonl` | 6 + 7: WebSocket lewat Caddy, dengan dua reload di menit ke-2 dan ke-3, keduanya dari konfigurasi tanpa `stream_close_delay`; bukan bukti stabil 1 jam |
| `s6-ws-caddy-2.jsonl` | 6: WebSocket lewat Caddy 1 jam tanpa reload |
| `s6-ws-npm.jsonl` | 6 + 7: WebSocket lewat NPM 1 jam, dengan reload nginx karena host baru (menit ke-2) dan perpanjangan 4 sertifikat (menit ke-56) |
| `s7-*` | 7: reload saat WebSocket tersambung; `s7-caddy-delay*` = dengan `stream_close_delay 10m` |
| `s8-xff-*.txt` | 8: `X-Forwarded-For` palsu dari klien |

Baris `syntax error` dan `EXIT=2` di akhir `s6-ws-npm.jsonl` dan `s6-ws-caddy-2.jsonl` berasal dari
`run.sh` yang disunting saat uji masih berjalan. Klien sudah menulis `summary` sebelum itu; hasilnya sah.
`EXIT=1` di `s6-ws-caddy.jsonl` benar: ada koneksi yang putus karena reload.
