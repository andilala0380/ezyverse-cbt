# ADR-0014 (ADR-S06) — Reverse proxy dan sertifikat TLS otomatis

Tanggal: 2026-12-25
Tugas: S-06 (verifikasi V-07, tahap a dari Q-141 opsi c)
Mengubah: mengisi pilihan ADR-S06 di ARCHITECTURE-BACKEND.md §19.2 (baris Reverse proxy). Perubahan
dokumen kontrak dilakukan setelah ADR ini `Accepted`.
Versi yang diuji: Caddy 2.11.9 + `caddy-dns/rfc2136`, Nginx Proxy Manager (NPM) 2.17.1, Pebble 2.10.3,
BIND 9.20
Bukti: branch `spike/S-06-reverse-proxy-tls`, folder `spikes/S-06/` (konfigurasi, skrip, `results/`)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Batas bukti

**Belum ada sertifikat dari Let's Encrypt.** Semua sertifikat di sini diterbitkan Pebble, server ACME uji
milik Let's Encrypt, dengan DNS tiruan di satu laptop. Yang terbukti adalah mekanismenya. Kriteria lulus
S-06 baru terpenuhi penuh setelah tahap (b) di bawah. HyperNGX juga belum diuji, karena repo atau
image-nya tidak tersedia (Q-141); NPM publik dipakai sebagai pembanding terdekat.

## Konteks

Tenant memakai `{slug}.goschool.id`, `{slug}.ezyverse.id`, atau domain milik sekolah (PRD 4.3, PLT-07).
Proxy harus menerbitkan sertifikat tanpa langkah manual, meneruskan `Host` untuk resolusi tenant (BE §5.2),
menambahkan IP klien di entri paling kanan `X-Forwarded-For` (Q-053), dan menjaga WebSocket tetap
tersambung selama ujian.

## Opsi

| | Pilihan |
| --- | --- |
| A | Caddy, sertifikat on-demand per host untuk semua domain |
| B | Caddy, wildcard (DNS-01) untuk domain induk; on-demand hanya untuk domain kustom |
| C | NPM, setiap domain didaftarkan lewat API-nya |

## Hasil pengukuran

| Yang diuji | Caddy | NPM |
| --- | --- | --- |
| Sertifikat pertama per host | 1,3–1,4 detik, di dalam handshake pertama | 2,8–3,2 detik per host lewat API, ditambah ±0,3 detik membuat proxy host |
| Wildcard + domain induk lewat DNS-01 | Terbit ±3,5 detik (termasuk jeda propagasi 2 detik); subdomain baru dilayani tanpa penerbitan | Tidak diuji |
| Domain kustom baru | Cukup baris di `tenant_domains`; tanpa reload | Panggilan API + reload nginx |
| Host tidak terdaftar atau belum terverifikasi | Handshake ditolak (6–38 ms); 0 permintaan ke ACME | Handshake ditolak; tidak ada penerbitan otomatis |
| WebSocket 1 jam, 3 koneksi | 0 putus dalam 3.600 detik; RTT maks. 7 ms; sertifikat host itu diperpanjang di tengah uji | 0 putus dalam 3.600 detik; RTT maks. 9 ms; termasuk reload karena host baru dan perpanjangan 4 sertifikat |
| Reload saat WebSocket tersambung | Semua langsung putus (1001). Dengan `stream_close_delay 10m`: putus tepat 10 menit kemudian | Tidak putus, tetapi worker nginx lama tetap hidup sampai koneksinya selesai (`worker_shutdown_timeout` tidak diatur) |
| `X-Forwarded-For` palsu dari klien | API mencatat IP klien asli | API mencatat IP klien asli |
| Resolusi tenant lewat `Host` | Benar di semua host | Benar di semua host |

Temuan lain di Caddy:

- **Perpanjangan on-demand hanya dipicu handshake.** Satu sertifikat uji melewati masa berlakunya tanpa
  percobaan perpanjangan, karena tidak ada koneksi baru. Handshake berikutnya memperbaruinya dalam 1,5
  detik. WebSocket yang sudah tersambung tidak terpengaruh. Bila handshake datang sebelum kedaluwarsa,
  sertifikat lama tetap dipakai (34 ms) dan penggantinya diambil di belakang layar.
- **Pemeriksaan domain dipanggil saat penerbitan, saat perpanjangan, dan pada setiap handshake host yang
  ditolak.** Penolakan tidak di-cache, jadi pemeriksaan ini harus murah.
- **Bila layanan pemeriksaan domain mati,** host dengan sertifikat yang masih berlaku tetap dilayani.
  Host tanpa sertifikat atau dengan sertifikat kedaluwarsa gagal TLS setelah 3–6 detik, lalu pulih
  sendiri begitu layanan hidup lagi.
- **`*.goschool.id` tidak mencakup `goschool.id`.** Tanpa didaftarkan sendiri, halaman pendaftaran gagal
  TLS. Domain induk harus ditulis di samping wildcard-nya.
- Dengan sertifikat uji 30 menit, Caddy langsung memperpanjang 1–2 kali setelah terbit. Penyebabnya masa
  berlaku yang sangat pendek, jadi jumlah penerbitan di uji ini tidak mewakili produksi.

## Keputusan yang diusulkan

1. **Caddy dengan opsi B.** Blok wildcard memuat `goschool.id, *.goschool.id` dan
   `ezyverse.id, *.ezyverse.id`. On-demand hanya untuk domain kustom.
2. **Alasan tidak memakai opsi A:** Let's Encrypt membatasi 50 sertifikat baru per domain terdaftar per 7
   hari ([rate limits](https://letsencrypt.org/docs/rate-limits/)). Sertifikat per subdomain membatasi
   penambahan sekolah di bawah `goschool.id` menjadi sekitar 50 per minggu. Opsi B memakai satu
   sertifikat wildcard per domain induk.
3. **Pemeriksaan domain (`on_demand_tls.ask`)** dilayani `ezcbt-api`. Usulan bentuk, belum dibuat:
   - `GET /internal/tls/allow?domain=<host>`: 200 bila boleh, 404 bila tidak;
   - boleh hanya bila `tenant_domains.kind = 'custom'`, `verified_at` terisi, dan status tenant bukan
     `terminated`;
   - hanya bisa dijangkau dari proxy lewat jaringan privat (BE §19.3), tidak diteruskan dari internet.

   Rute ini belum ada di BE. Menyetujui butir ini berarti menambahkannya ke dokumen kontrak.
4. **Tanpa `trusted_proxies`** selama Caddy menerima koneksi langsung dari internet.
5. **`stream_close_delay` dipasang, dan konfigurasi Caddy tidak dimuat ulang saat ada ujian berlangsung.**
   Opsi itu hanya menunda pemutusan. Penambahan tenant dan domain tidak butuh reload.

## Alternatif

- **Opsi A.** Paling sederhana dan tidak butuh akses DNS, tetapi terkena batas penerbitan di atas.
- **Opsi C (NPM).** Berfungsi dan reload-nya tidak memutus WebSocket. Tidak dipilih karena setiap domain
  butuh panggilan API dan reload, sehingga backend harus menyimpan kredensial admin NPM dan menjaga dua
  daftar domain tetap sama.
- **HyperNGX.** Belum bisa dinilai. Bila punya penerbitan otomatis dengan pemeriksaan domain, bandingkan
  dengan skenario yang sama sebelum `Accepted`.

## Konsekuensi

- Caddy perlu dirakit dengan modul DNS penyedia yang dipakai. Penyedia DNS `goschool.id` dan `ezyverse.id`
  belum tercatat di dokumen. Token API-nya menjadi rahasia baru di host proxy (BE §19.3).
- Penyimpanan sertifikat Caddy harus persisten. Bila proxy lebih dari satu, penyimpanannya harus dipakai
  bersama; ini belum diuji dan masuk F4-06.
- Domain kustom yang lama tidak dikunjungi bisa kedaluwarsa dan baru diperbarui saat ada pengunjung.
  Pengunjung pertama menunggu lebih lama.
- Belum diuji: beban ribuan koneksi, HTTP/3, dan proxy ganda.

## Tahap (b): verifikasi sebelum `Accepted`

Butuh dari pemilik produk: host publik dengan port 80/443, akses DNS kedua domain induk (nama penyedia dan
token API lewat variabel lingkungan), dan satu domain kustom uji.

- [ ] Let's Encrypt staging: `goschool.id` + `*.goschool.id`, `ezyverse.id` + `*.ezyverse.id` lewat DNS-01.
- [ ] Let's Encrypt staging: domain kustom lewat on-demand; domain yang belum terverifikasi ditolak.
- [ ] Ulangi keduanya dengan Let's Encrypt produksi, dan periksa sertifikatnya di browser.
- [ ] WebSocket 1 jam lewat host publik.
- [ ] HyperNGX diuji dengan skenario yang sama, atau dinyatakan tidak dipakai.

## Status

Proposed
