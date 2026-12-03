#!/usr/bin/env bash
# Menjalankan dev/seed/*.sql berurutan nama ke database dev (Q-016), lalu mengganti DEK tiruan dengan
# DEK asli lewat ezcbt-migrator dev-deks (Q-027). Butuh skema dari make dev-migrate.
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"

shopt -s nullglob
files=(seed/*.sql)
if [ ${#files[@]} -eq 0 ]; then
  echo "tidak ada seed di dev/seed/"
  exit 0
fi
for f in "${files[@]}"; do
  echo "seed: $f"
  docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -q -U postgres -d ezcbt < "$f"
done
(set -a; . ./.env; set +a; cd .. && cargo run -q -p ezcbt-migrator -- dev-deks)
