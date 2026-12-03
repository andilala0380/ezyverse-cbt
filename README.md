# ezyverse-cbt
Aplikasi CBT Multi Tenant.

## Lingkungan dev

Butuh Docker (Compose v2), `bash`, dan `make`. Di Windows, jalankan dari Git Bash; bila `make` belum ada,
panggil skripnya langsung (`bash dev/up.sh`, `bash dev/seed.sh`).

| Perintah | Fungsi |
| --- | --- |
| `make dev-up` | Menjalankan PostgreSQL 18, PgBouncer (mode transaksi), Dragonfly, Garage 1 node, dan Mailpit; aman diulang |
| `make dev-down` | Menghentikan layanan; data di volume tetap ada |
| `make dev-migrate` | Menjalankan `ezcbt-migrator` dari host dengan `DATABASE_MIGRATOR_URL` dari `dev/.env` |
| `make dev-seed` | Menjalankan `dev/seed/*.sql` ke database `ezcbt` |

`dev/up.sh` membuat `dev/.env` berisi secret acak, port host, dan variabel `DATABASE_*_URL`, `S3_*`, serta
`DRAGONFLY_URL` (nama sesuai ARCHITECTURE-BACKEND.md §4). Variabel yang belum ada ditambahkan pada setiap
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
