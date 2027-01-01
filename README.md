# ezyverse-cbt
Aplikasi CBT Multi Tenant.

## Lingkungan dev

Butuh Docker (Compose v2), `bash`, dan `make`. Di Windows, jalankan dari Git Bash; bila `make` belum ada,
panggil skripnya langsung (`bash dev/up.sh`, `bash dev/seed.sh`).

| Perintah | Fungsi |
| --- | --- |
| `make dev-up` | Menjalankan PostgreSQL 18, PgBouncer (mode transaksi), Dragonfly, Garage 1 node, dan Mailpit; aman diulang |
| `make dev-down` | Menghentikan layanan; data di volume tetap ada |
| `make dev-migrate` | Menjalankan `ezcbt-migrator` dari host dengan `EZCBT_ENV` dan `DATABASE_MIGRATOR_URL` dari `dev/.env`: migrasi lalu sinkronisasi katalog izin ke `permissions` |
| `make dev-seed` | Menjalankan `dev/seed/*.sql` ke database `ezcbt` (setelah `make dev-migrate`), lalu `ezcbt-migrator dev-deks` dan `ezcbt-migrator seed-system-roles`; aman diulang |

`dev/up.sh` membuat `dev/.env` berisi secret acak, port host, dan variabel `DATABASE_*_URL`, `S3_*`,
`DRAGONFLY_URL`, `EZCBT_ENV=development`, KEK acak (`EZCBT_KEK_CURRENT`, versi 1), `JWT_*_SECRET`, serta
`MEDIA_URL_SECRET` (nama sesuai ARCHITECTURE-BACKEND.md §4). Variabel yang belum ada ditambahkan pada setiap
run; nilai yang sudah ada tidak diubah. File ini tidak di-commit. Untuk memakainya di shell:
`set -a; . dev/.env; set +a`. Bila
sebuah port bentrok dengan layanan lain, ubah nilainya di `dev/.env` lalu jalankan `make dev-up` lagi.

| Layanan | Port host bawaan (hanya `127.0.0.1`) |
| --- | --- |
| PostgreSQL (langsung, untuk migrator) | 5432 |
| PgBouncer (untuk aplikasi) | 6432 |
| Dragonfly | 6379 |
| Garage S3 API | 3900 |
| Mailpit SMTP / UI web | 1025 / 8025 |

Menghapus semua data dev: `docker compose -f dev/compose.yaml down -v`.

### Role database

Role `ezcbt_owner`, `ezcbt_migrator`, `ezcbt_app`, `ezcbt_platform`, dan `ezcbt_worker`
(ARCHITECTURE-BACKEND.md §5.1) dibuat oleh skrip `crates/migrator/sql/bootstrap.sql`. Skrip ini dijalankan
superuser sekali per instalasi dan aman diulang; password diisi terpisah dengan `ALTER ROLE … PASSWORD`
(Q-018). Di lingkungan dev, `make dev-up` menjalankan keduanya. Tabel baru tidak memberi hak apa pun ke
role aplikasi: setiap migrasi wajib menulis `GRANT` eksplisit (Q-019).

### Data seed

`make dev-seed` membuat 2 tenant sintetis: `sekolah-a.goschool.id` (SMA, WIB, paket `pro`) dan
`sekolah-b.goschool.id` (SMP, WITA, paket `starter`). NPSN berawalan `T` agar tidak sama dengan sekolah
nyata. File SQL mengisi DEK tiruan (`dek_kek_version = 0`, Q-023). Setelah itu `make dev-seed` menjalankan
`ezcbt-migrator dev-deks`, yang mengganti setiap DEK tiruan dengan DEK acak yang dibungkus KEK dari
`dev/.env` (Q-027). Perintah itu hanya berjalan bila `EZCBT_ENV=development` dan tidak menyentuh DEK asli.
Terakhir, `ezcbt-migrator seed-system-roles` membuat 7 peran sistem (PRD 3.2) di setiap tenant lewat
`DATABASE_URL` (role `ezcbt_app`, Q-057) dan menugaskan setiap pengguna ke peran `users.role`-nya (Q-056).
`dev/.env` lama mendapat variabel baru dengan menjalankan `make dev-up` lagi.

### Query sqlx

Query `query!` dicek saat kompilasi dari cache `.sqlx/` (`SQLX_OFFLINE=true`). Setelah mengubah query atau
migrasi, jalankan `make dev-migrate`, lalu `cargo sqlx prepare --workspace` dengan `DATABASE_URL` ke
PostgreSQL dev, dan commit `.sqlx/`. CI menolak cache yang tidak cocok.

### Menjalankan API

Setelah `make dev-up`, `make dev-migrate`, dan `make dev-seed`:

```bash
set -a; . dev/.env; set +a
cargo run -p ezcbt-api
curl -H 'Host: sekolah-a.goschool.id' http://127.0.0.1:8080/api/v1/bootstrap
```

Server mendengar di `API_LISTEN_ADDR` (bawaan `127.0.0.1:8080`, Q-034). Tenant ditentukan dari header
`Host`: subdomain seed menghasilkan `kind` `tenant`, `goschool.id` (`PLATFORM_PRIMARY_DOMAIN`) menghasilkan
`signup`, `PLATFORM_CONSOLE_HOST` menghasilkan `platform`, dan host lain dijawab 404. Hasil resolusi
disimpan di Dragonfly sebagai `host:{host}` selama `TENANT_HOST_CACHE_TTL_SECS` (bawaan 300 detik, Q-032);
setelah mengubah `tenant_domains` atau `tenants` langsung di database, hapus kunci itu atau tunggu TTL habis.
Perintah Dragonfly yang melewati `DRAGONFLY_COMMAND_TIMEOUT_MS` (bawaan 500, Q-035) dianggap gagal dan
resolusi jatuh ke PostgreSQL. Bila `ezcbt-api` menolak start karena `S3_*` kosong, `dev/.env` dibuat versi
lama: jalankan `make dev-up` lagi.

### Login

`POST /api/v1/auth/login`, `/refresh`, dan `/logout` ada di host tenant dan di host konsol platform
(lihat [Konsol platform](#konsol-platform)). Di host tenant:

```bash
curl -i -H 'Host: sekolah-a.goschool.id' -H 'Content-Type: application/json' \
  -d '{"username":"siswa-a","password":"<password>","device_id":"perangkat-1"}' \
  http://127.0.0.1:8080/api/v1/auth/login
```

Login berhasil menjawab `{access_token, token_type, expires_in, user}` dan memasang refresh token di
cookie `ezcbt_refresh` (`HttpOnly; Secure; SameSite=Strict; Path=/api/v1/auth`). Karena `Secure`, browser
hanya mengirim cookie itu lewat HTTPS. `POST /refresh` menukar cookie dengan token baru;
cookie lama yang dipakai lagi mencabut sesinya. `POST /logout` memakai header
`Authorization: Bearer <access_token>`. Lima login gagal dalam 15 menit mengunci username itu selama
15 menit (`account_locked`). Seed dev belum berisi pengguna tenant; akun admin sekolah dibuat lewat
provisioning konsol platform.
Hash password memakai argon2id dengan parameter `PASSWORD_HASH_*` (Q-030); hash bcrypt v1.6 diganti
argon2id saat login berhasil.

Siswa wajib mengirim `device_id`. Satu siswa hanya punya satu sesi aktif (BE §8.4): login baru mencabut
sesi lain dan mengirim `force_logout` ke kanal `t:{tid}:user:{uid}`. Selama perangkat lama terhubung
(kunci `t:{tid}:presence:{uid}`, diisi heartbeat WebSocket di F0-19), login dari perangkat lain ditolak
`account_in_use`, juga bila kunci `t:{tid}:session:{uid}` sudah hilang (ADR-0008). Setiap refresh sesi siswa
menghitung ulang TTL kunci itu menjadi umur refresh token. Saat Dragonfly tidak tersedia, login siswa
ditolak (`internal_error`, Q-040); login staf tetap berjalan. Dragonfly dev berjalan dengan
`--proactor_threads=4 --maxmemory=2gb` (ADR-0007).

### Konsol platform

Host `PLATFORM_CONSOLE_HOST` (dev: `admin.goschool.id`, Q-002) melayani pengguna platform (Q-099):
login lewat `POST /api/v1/auth/login` yang sama, dengan akun dari `make dev-seed`
(`platform-super1`, `platform-super2`, `platform-support`, password `DEV_USER_PASSWORD`). Rute
`/api/v1/platform/*` hanya dilayani di host itu (Q-100): Super Admin mengelola paket, daftar, provisioning, dan
perubahan tenant; Support (juga Super Admin) memulai impersonasi read-only selama 60 menit dengan alasan wajib
(Q-101). Provisioning menjawab password admin sekolah satu kali saja (Q-102). Pengguna platform dikelola
lewat `ezcbt-migrator platform-user add|set-role|deactivate` dengan `DATABASE_PLATFORM_URL` (Q-103):

```bash
set -a; . dev/.env; set +a
printf '%s' '<password>' | cargo run -q -p ezcbt-migrator -- platform-user add ops1 super_admin_platform
cargo run -q -p ezcbt-migrator -- platform-user deactivate ops1
```

Minimal 2 Super Admin aktif harus tersisa (`cardinality_min_active`).

Bila sebuah sekolah mengunci pengawasnya sendiri, satu kebijakan ABAC-05 s.d. 07 dapat dikembalikan ke
`shadow` tanpa deploy (ADR-0037). Berlaku pada permintaan berikutnya dan tercatat di audit sekolah itu:

```bash
cargo run -q -p ezcbt-migrator -- policy-shadow <tenant_id> ABAC-05
```

### Menjalankan worker

`ezcbt-worker` menjalankan job latar dari tabel `jobs` dan membuat job dari `job_schedules` (BE §12):

```bash
set -a; . dev/.env; set +a
METRICS_LISTEN_ADDR=127.0.0.1:9465 cargo run -p ezcbt-worker
```

Worker mengambil job sebagai `ezcbt_worker` lewat `DATABASE_WORKER_QUEUE_URL`, menjalankan pekerjaan tenant
sebagai `ezcbt_app` lewat `DATABASE_URL`, dan mengirim event realtime lewat `DRAGONFLY_URL`; ketiganya wajib.
Job import siswa juga membaca berkas dari object storage (`S3_*`) serta meng-hash dan mengenkripsi password
Kartu Login (`PASSWORD_HASH_*`, `EZCBT_KEK_*`), jadi variabel itu juga wajib untuk worker. Job
`import_photos_zip` (upload ZIP foto siswa) menolak foto yang setelah dekompresi lebih besar dari
`PHOTO_MAX_BYTES` (bawaan 2097152 = 2 MB, paling besar 100 MB; Q-121).
`METRICS_LISTEN_ADDR` perlu
diganti bila `ezcbt-api` berjalan di host yang sama, karena bawaan keduanya `127.0.0.1:9464`. Angka antrean
bisa diatur: `WORKER_POLL_INTERVAL_MS` (bawaan 1000), `WORKER_BATCH_SIZE` (job yang berjalan bersamaan per
proses, bawaan 10), dan `WORKER_LEASE_SECS` (bawaan 300). Job gagal dicoba lagi dengan jeda
`min(30 detik × 2^(percobaan−1), 1 jam)` sampai `max_attempts` (bawaan 5), lalu berstatus `failed` dan
menaikkan metrik `jobs_failed_total{kind}` (Q-048). Beberapa worker boleh berjalan bersamaan.

Kolom `cron` memakai cron 5 kolom yang dihitung dalam UTC (Q-049). Job `partition_maintenance` berjalan
tiap hari pukul 18.00 UTC (01.00 WIB), dan sekali sesaat setelah migrasi 0004. Job ini membuat partisi
`<tabel>_pYYYYMM` untuk bulan berjalan dan 3 bulan berikutnya bagi setiap tabel `PARTITION BY RANGE
(created_at)`, lewat fungsi `ensure_monthly_partitions` milik `ezcbt_owner` (Q-045). Tabel berpartisi baru
tidak perlu didaftarkan di mana pun. Job `assignment_expiry` berjalan tiap 5 menit: tenant yang punya penugasan
peran mulai atau berakhir sejak pemeriksaan sebelumnya dinaikkan `authz_epoch`-nya dan menerima event
`authz_changed` (Q-047, Q-064, Q-068).

### Kebijakan Cedar

Skema dan kebijakan otorisasi ada di `policies/` (BE §9.6–9.7, ADR-0009): `base.cedar`, `abac/*.cedar`, mode
bawaan di `defaults.toml`, dan `schema.cedarschema` yang dihasilkan dari katalog izin. Setelah mengubah katalog
(`crates/domain/src/authz/catalog.rs`) atau grup action, jalankan `cargo xtask gen-cedar-schema` dan commit
hasilnya. `cargo xtask check-cedar` (juga di CI) memastikan skema sama dengan katalog, berkas kebijakan sama
dengan yang ditanam di biner, dan semuanya lolos validasi `Strict`. Kebijakan baru ditambahkan ke
`POLICY_FILES` di `crates/infrastructure/src/cedar/library.rs` dan diberi tes di `cedar/decision.rs`.

### Isolasi tenant

Tabel milik satu sekolah wajib memakai templat RLS BE §5.3 dan punya fixture di `tests/isolation/fixtures/`.
`cargo xtask isolation-list` menolak tabel tenant yang belum tercakup, dan `cargo test -p isolation` menjalankan
suite-nya (butuh Docker). Rinciannya ada di [tests/isolation/README.md](tests/isolation/README.md).

## Frontend

Kode frontend ada di `frontend/` (React 19, Vite 8, TypeScript strict, Tailwind v4, shadcn/ui Base UI, shell
TailAdmin 2.5.1). Butuh Node 26 dan pnpm 12 (`corepack enable`). Semua perintah dijalankan dari `frontend/`:

| Perintah | Fungsi |
| --- | --- |
| `pnpm install` | Memasang dependensi sesuai `pnpm-lock.yaml` |
| `pnpm dev` | Server dev Vite |
| `pnpm gen:api` | Membuat `src/shared/types/api.d.ts` dari `openapi.json` |
| `pnpm lint` | ESLint (aturan FE §20), Prettier, dan pemeriksaan kunci i18n |
| `pnpm typecheck` / `pnpm test --run` | TypeScript dan Vitest |
| `pnpm build` lalu `pnpm size-check` | Build produksi, lalu anggaran gzip FE §4 (`/exam` < 250 KB, `/admin` < 450 KB) |

Kontrak API mengalir satu arah: setelah mengubah handler atau skema di `crates/api`, jalankan
`cargo xtask gen-openapi` di root, lalu `pnpm gen:api`, dan commit `openapi.json` serta `api.d.ts`. CI
menolak keduanya bila tidak cocok. Teks galat `frontend/src/shared/i18n/{id,en}/errors.json` berasal dari
katalog Rust: setelah mengubah `crates/api/src/error/messages.rs`, jalankan
`EZCBT_UPDATE_FE_I18N=1 cargo test -p api frontend_catalog`.

Aplikasi memanggil API di origin yang sama (`/api/v1`, `/ws`) dan memilih area dari `kind` di
`GET /api/v1/bootstrap`: `tenant` (`/login`, `/exam`, `/admin`), `platform` (`/platform`), atau `signup`
(`/daftar`). Server dev belum memasang proxy ke `ezcbt-api`. Komponen Base UI hanya boleh diimpor di
`src/shared/ui`, dan build gagal bila TailAdmin atau pustaka berat masuk chunk `/exam` (ADR-0010).
