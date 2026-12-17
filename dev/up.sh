#!/usr/bin/env bash
# F0-03/F0-04: menjalankan lingkungan dev. Aman dijalankan ulang.
set -euo pipefail
export MSYS_NO_PATHCONV=1 # Git Bash di Windows: jangan ubah path di argumen docker
cd "$(dirname "$0")"

rand_hex() { od -vN"$1" -An -tx1 /dev/urandom | tr -d ' \n'; }
rand_b64() { head -c "$1" /dev/urandom | base64 | tr -d '\n'; }

# Secret acak hanya untuk mesin lokal. dev/.env di-gitignore (pola `.env`).
# Variabel yang belum ada ditambahkan, nilai yang sudah ada tidak diubah, sehingga .env lama
# ikut mendapat variabel baru. Port awal bisa diberikan lewat variabel lingkungan, misalnya
# DRAGONFLY_PORT=6380 make dev-up.
[ -f .env ] || { (umask 077; echo "# Dibuat dev/up.sh untuk mesin lokal. Jangan di-commit." > .env); echo "dev/.env dibuat"; }
ensure() { grep -q "^$1=" .env || echo "$1=$2" >> .env; }

ensure POSTGRES_PASSWORD "$(rand_hex 24)"
ensure GARAGE_RPC_SECRET "$(rand_hex 32)"
ensure GARAGE_ADMIN_TOKEN "$(rand_hex 32)"
# Port host. Ubah di .env bila bentrok dengan layanan lain, lalu jalankan make dev-up lagi.
ensure POSTGRES_PORT "${POSTGRES_PORT:-5432}"
ensure PGBOUNCER_PORT "${PGBOUNCER_PORT:-6432}"
ensure DRAGONFLY_PORT "${DRAGONFLY_PORT:-6379}"
ensure S3_PORT "${S3_PORT:-3900}"
ensure MAILPIT_SMTP_PORT "${MAILPIT_SMTP_PORT:-1025}"
ensure MAILPIT_UI_PORT "${MAILPIT_UI_PORT:-8025}"
# Password role database (BE §5.1), diisi ke PostgreSQL oleh db-init.sh.
ensure DEV_DB_PASSWORD_MIGRATOR "$(rand_hex 24)"
ensure DEV_DB_PASSWORD_APP "$(rand_hex 24)"
ensure DEV_DB_PASSWORD_PLATFORM "$(rand_hex 24)"
ensure DEV_DB_PASSWORD_WORKER "$(rand_hex 24)"
# Nama variabel di bawah mengikuti BE §4. Aplikasi lewat PgBouncer; migrator langsung (BE §5.6).
ensure DATABASE_URL 'postgres://ezcbt_app:${DEV_DB_PASSWORD_APP}@127.0.0.1:${PGBOUNCER_PORT}/ezcbt'
ensure DATABASE_PLATFORM_URL 'postgres://ezcbt_platform:${DEV_DB_PASSWORD_PLATFORM}@127.0.0.1:${PGBOUNCER_PORT}/ezcbt'
ensure DATABASE_WORKER_QUEUE_URL 'postgres://ezcbt_worker:${DEV_DB_PASSWORD_WORKER}@127.0.0.1:${PGBOUNCER_PORT}/ezcbt'
ensure DATABASE_MIGRATOR_URL 'postgres://ezcbt_migrator:${DEV_DB_PASSWORD_MIGRATOR}@127.0.0.1:${POSTGRES_PORT}/ezcbt'
ensure S3_ENDPOINT 'http://127.0.0.1:${S3_PORT}'
ensure S3_BUCKET ezcbt-dev
ensure S3_ACCESS_KEY "GK$(rand_hex 12)"
ensure S3_SECRET_KEY "$(rand_hex 32)"
ensure S3_REGION garage
ensure DRAGONFLY_URL 'redis://127.0.0.1:${DRAGONFLY_PORT}'
# Konfigurasi aplikasi (BE §4, F0-09). KEK acak 32 byte dalam base64 (ADR-0004), versi 1 (Q-024).
ensure EZCBT_ENV development
ensure EZCBT_KEK_CURRENT "$(rand_b64 32)"
ensure EZCBT_KEK_CURRENT_VERSION 1
ensure JWT_ACCESS_SECRET "$(rand_hex 32)"
ensure JWT_REFRESH_SECRET "$(rand_hex 32)"
ensure MEDIA_URL_SECRET "$(rand_hex 32)"
# Host konsol platform (Q-002), wajib sejak F0-18.
ensure PLATFORM_CONSOLE_HOST admin.goschool.id
# Password akun sintetis E2E frontend (dev/e2e-users.sh, F0-24).
ensure DEV_USER_PASSWORD "$(rand_hex 16)"

docker compose up -d --wait
bash db-init.sh
bash garage-init.sh
docker compose ps --format 'table {{.Service}}\t{{.Status}}\t{{.Ports}}'
