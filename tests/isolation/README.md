# Suite isolasi tenant

Suite ini menguji bahwa data satu sekolah tidak terlihat dan tidak bisa diubah oleh sekolah lain
(`docs/ARCHITECTURE-BACKEND.md` §5.3, §5.8). Suite berjalan pada PostgreSQL 18 asli lewat testcontainers,
dengan bootstrap role dan semua migrasi.

```sh
cargo test -p isolation      # butuh Docker
cargo xtask isolation-list   # tanpa Docker: tabel tenant yang belum punya fixture
```

Keduanya juga berjalan di CI.

## Isi

| Berkas | Fungsi |
| --- | --- |
| `tenants.sql` | Dua tenant sintetis, A (`…150a1`) dan B (`…150b1`) |
| `fixtures/<tabel>.sql` | Baris tabel `<tabel>` untuk tenant A **dan** B, dijalankan sebagai superuser setelah `tenants.sql`, urut nama berkas |
| `platform-tables.txt` | Tabel platform BE §5.5 yang dikecualikan meski punya `tenant_id` |
| `tests/isolation.rs` | Pemeriksaan per tabel tenant |

Tabel tenant adalah tabel di skema `public` yang punya kolom `tenant_id` dan tidak tercantum di
`platform-tables.txt`. Untuk setiap tabel tenant, suite memeriksa:

1. Tabel di katalog PostgreSQL sama dengan tabel yang punya fixture, sehingga tidak ada yang terlewat.
2. RLS `ENABLE` dan `FORCE`, dengan policy `tenant_isolation` untuk `ezcbt_app` yang ekspresinya sama persis
   dengan templat BE §5.3, tanpa policy lain untuk `ezcbt_app` atau `public`.
3. `ezcbt_app` tanpa `set_config('app.tenant_id', …)` melihat 0 baris. Ada juga kontrol negatif untuk
   memastikan pemeriksaan ini benar-benar bisa gagal.
4. Lewat `TenantTx`, tenant A hanya melihat barisnya sendiri, dan `UPDATE`/`DELETE` ke baris tenant B
   mengenai 0 baris.

Pemeriksaan lapis rute (BE §5.8 butir 1–3) ditambahkan setelah registri rute dan gateway WebSocket tersedia.

## Menambah tabel tenant

1. Buat migrasi dengan templat RLS BE §5.3 (lihat skill `.agents/skills/tabel-tenant`).
2. Tambahkan `fixtures/<tabel>.sql` yang mengisi minimal satu baris untuk tenant A dan satu untuk tenant B.
   Gunakan ID tenant dari `tenants.sql` dan data sintetis saja. Bila tabel bergantung pada tabel tenant lain,
   beri nama berkas yang terurut setelah induknya, atau isi induknya di berkas yang sama. Bila nama tabel
   terurut sebelum induknya, matikan pemeriksaan kunci asing selama berkas itu seperti `fixtures/answers.sql`.
3. Jalankan `cargo xtask isolation-list` (harus OK) dan `cargo test -p isolation`.

Tabel platform baru hanya masuk `platform-tables.txt` bila BE §5.5 menyebutnya.
