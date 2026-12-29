#!/usr/bin/env bash
# F0-24, F1-13.3: akun dan data ujian sintetis untuk E2E Playwright frontend (dev/e2e/*.sql). Password dari
# DEV_USER_PASSWORD di dev/.env (dibuat acak oleh up.sh); hanya hash argon2id yang masuk database.
# Butuh make dev-up, make dev-migrate, dan make dev-seed. Aman dijalankan ulang.
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"

hash=$(set -a; . ./.env; set +a; cd .. && cargo run -q -p ezcbt-migrator -- dev-password-hash)
docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -q -U postgres -d ezcbt -v hash="$hash" \
  < e2e/users.sql
docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -q -U postgres -d ezcbt < e2e/exam.sql
# Penugasan peran sistem sesuai users.role untuk akun yang baru dibuat (Q-057).
(set -a; . ./.env; set +a; cd .. && cargo run -q -p ezcbt-migrator -- seed-system-roles)
echo "akun E2E siap: e2e-siswa, e2e-siswa-b, e2e-staf, e2e-admin, e2e-guru, e2e-pengawas (password = DEV_USER_PASSWORD di dev/.env)"
