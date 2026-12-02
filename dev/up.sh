#!/usr/bin/env bash
# F0-03: menjalankan lingkungan dev. Aman dijalankan ulang.
set -euo pipefail
export MSYS_NO_PATHCONV=1 # Git Bash di Windows: jangan ubah path di argumen docker
cd "$(dirname "$0")"

rand_hex() { od -vN"$1" -An -tx1 /dev/urandom | tr -d ' \n'; }

# Secret acak hanya untuk mesin lokal. dev/.env di-gitignore (pola `.env`).
# Port awal bisa diberikan lewat variabel lingkungan, misalnya DRAGONFLY_PORT=6380 make dev-up.
if [ ! -f .env ]; then
  (
    umask 077
    cat > .env <<ENV
# Dibuat dev/up.sh untuk mesin lokal. Jangan di-commit.
POSTGRES_PASSWORD=$(rand_hex 24)
GARAGE_RPC_SECRET=$(rand_hex 32)
GARAGE_ADMIN_TOKEN=$(rand_hex 32)
# Port host. Ubah di sini bila bentrok dengan layanan lain, lalu jalankan make dev-up lagi.
POSTGRES_PORT=${POSTGRES_PORT:-5432}
PGBOUNCER_PORT=${PGBOUNCER_PORT:-6432}
DRAGONFLY_PORT=${DRAGONFLY_PORT:-6379}
S3_PORT=${S3_PORT:-3900}
MAILPIT_SMTP_PORT=${MAILPIT_SMTP_PORT:-1025}
MAILPIT_UI_PORT=${MAILPIT_UI_PORT:-8025}
# Nama variabel di bawah mengikuti BE §4.
S3_ENDPOINT=http://127.0.0.1:\${S3_PORT}
S3_BUCKET=ezcbt-dev
S3_ACCESS_KEY=GK$(rand_hex 12)
S3_SECRET_KEY=$(rand_hex 32)
S3_REGION=garage
DRAGONFLY_URL=redis://127.0.0.1:\${DRAGONFLY_PORT}
ENV
  )
  echo "dev/.env dibuat"
fi

docker compose up -d --wait
bash garage-init.sh
docker compose ps --format 'table {{.Service}}\t{{.Status}}\t{{.Ports}}'
