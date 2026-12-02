# ezyverse-cbt
Aplikasi CBT Multi Tenant.

## Lingkungan dev

Butuh Docker (Compose v2), `bash`, dan `make`. Di Windows, jalankan dari Git Bash; bila `make` belum ada,
panggil skripnya langsung (`bash dev/up.sh`, `bash dev/seed.sh`).

| Perintah | Fungsi |
| --- | --- |
| `make dev-up` | Menjalankan PostgreSQL 18, PgBouncer (mode transaksi), Dragonfly, Garage 1 node, dan Mailpit; aman diulang |
| `make dev-down` | Menghentikan layanan; data di volume tetap ada |
| `make dev-seed` | Menjalankan `dev/seed/*.sql` ke database `ezcbt` |

Saat pertama kali dijalankan, `dev/up.sh` membuat `dev/.env` berisi secret acak, port host, dan variabel
`S3_*` serta `DRAGONFLY_URL` (nama sesuai ARCHITECTURE-BACKEND.md §4). File ini tidak di-commit. Bila
sebuah port bentrok dengan layanan lain, ubah nilainya di `dev/.env` lalu jalankan `make dev-up` lagi.

| Layanan | Port host bawaan (hanya `127.0.0.1`) |
| --- | --- |
| PostgreSQL (langsung, untuk migrator) | 5432 |
| PgBouncer (untuk aplikasi) | 6432 |
| Dragonfly | 6379 |
| Garage S3 API | 3900 |
| Mailpit SMTP / UI web | 1025 / 8025 |

Menghapus semua data dev: `docker compose -f dev/compose.yaml down -v`.
