# ADR-0008 — Kunci `session` SessionRegistry yang hilang selagi sesi siswa aktif

Tanggal: 2026-12-05
Tugas: F0-27 (tindak lanjut F0-11)
Mengubah: ARCHITECTURE-BACKEND.md §8.4 (TTL kunci `t:{tid}:session:{uid}`, skrip `claim`, perilaku saat
refresh)
Rujukan: Q-042 (jawaban (c)); PRD AUTH-03; ADR-0007

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Skrip `claim` BE §8.4 menolak login dari perangkat lain hanya bila kunci `t:{tid}:session:{uid}` ada,
perangkatnya berbeda, dan kunci `presence` ada. F0-11 menerapkan skrip itu apa adanya.

Kunci `session` bisa hilang selagi sesi siswa masih aktif:

1. **TTL habis.** TTL kunci = umur refresh token, dipasang sekali saat login. Setiap refresh memperpanjang
   `sessions.expires_at`, tetapi tidak memperpanjang TTL kunci. Siswa yang terus aktif lebih dari 7 hari
   sejak login kehilangan kuncinya.
2. **Data Dragonfly hilang**, misalnya restart tanpa snapshot (ADR-0007). Heartbeat WebSocket (F0-19)
   mengisi lagi kunci `presence` dalam 15 detik, tetapi kunci `session` hanya ditulis saat login.

Selama kunci `session` tidak ada, login dari perangkat lain diterima walaupun perangkat pertama masih
terhubung. Sesi lama tetap dicabut dan menerima `force_logout`, jadi tetap hanya satu sesi aktif, tetapi
siswa yang sedang mengerjakan bisa terputus. Q-042 dijawab (c): tutup kedua kasus.

## Keputusan

1. **Refresh memperpanjang TTL kunci `session`.** Setelah refresh token siswa berhasil dirotasi, TTL kunci
   `t:{tid}:session:{uid}` dihitung ulang menjadi umur refresh token, hanya bila `sid` di kunci itu sama
   dengan sesi yang di-refresh. Pemeriksaan `sid` dan `EXPIRE` dijalankan dalam satu skrip Lua. Kunci yang
   tidak ada tidak dibuat ulang. Langkah ini upaya terbaik: bila Dragonfly gagal, refresh tetap berhasil
   dan kegagalannya dicatat di log.
2. **`claim` memakai kunci `presence` bila kunci `session` tidak ada.** Perangkat yang dianggap aktif adalah
   `session.device_id` bila kunci `session` ada, selain itu isi kunci `presence`. Pada mode `login`,
   perangkat aktif yang berbeda dari perangkat baru, ditambah kunci `presence` yang ada, menghasilkan
   `ACCOUNT_IN_USE`, atau `DEVICE_APPROVAL_PENDING` bila peserta sedang ujian. Ini sama dengan aturan
   saat kunci `session` ada.

Skrip `claim` yang diusulkan untuk BE §8.4:

```text
input: uid, new_device, mode (login | approved_change | approved_reset)
if mode == login:
    cur_device = session.device bila session ada, selain itu isi presence
    if cur_device ada dan cur_device != new_device dan presence ada → return ACCOUNT_IN_USE (atau DEVICE_APPROVAL_PENDING bila peserta sedang ujian)
set session = {new_sid, new_device}
return OK (+ old_sid bila ada, untuk dicabut dan dikirimi force_logout)
```

Kunci `presence` sudah dideklarasikan di `KEYS` skrip `claim` (ADR-0007 keputusan 4), jadi daftar kunci
tidak berubah.

## Alternatif

- **(a) saja, perpanjang TTL saat refresh:** menutup kasus 1, tetapi tidak menutup kasus 2.
- **(d) diterima sebagai batasan:** tidak dipilih (Q-042).
- **Refresh membuat ulang kunci `session` yang hilang dari `sessions.device_id`:** menutup kasus 2 hanya
  untuk siswa yang sempat refresh, dan access token berumur 12 jam. Tidak diperlukan bila keputusan 2
  berlaku.
- **`claim` membaca sesi aktif di PostgreSQL bila kunci `session` tidak ada:** keputusan terbagi antara
  Dragonfly dan PostgreSQL di luar skrip atomik, dan menambah query pada jalur login. Tidak dipilih.

## Konsekuensi

- AUTH-03 tetap ditegakkan setelah kunci `session` hilang, selama perangkat pertama mengirim heartbeat.
- **Masih ada celah singkat setelah data Dragonfly hilang:** sampai heartbeat pertama mengisi kunci
  `presence` (≤ 15 detik), login dari perangkat lain tetap diterima.
- Kunci `presence` menjadi dasar keputusan, sehingga F0-19 wajib menulis `device_id` perangkat yang
  terhubung ke kunci itu. BE §8.4 sudah mensyaratkannya.
- Refresh siswa menambah satu panggilan skrip Lua ke Dragonfly.
- **Pekerjaan lanjutan:** F0-27 (skrip `claim`, perpanjangan TTL saat refresh, dan tesnya). Setelah ADR ini
  `Accepted` dan BE §8.4 diperbarui, Q-042 menjadi `APPLIED` dan F0-27 menjadi `READY`.

## Status

Accepted — disetujui pemilik produk pada 2026-12-05, termasuk ketiga keputusan yang ditandai di PR #34 (`DEVICE_APPROVAL_PENDING` pada kasus baru, perpanjangan TTL sebagai upaya terbaik, kunci yang hilang tidak dibuat ulang).
