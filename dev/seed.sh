#!/usr/bin/env bash
# Menjalankan dev/seed/*.sql berurutan nama ke database dev (Q-016), mengganti DEK tiruan dengan DEK
# asli lewat ezcbt-migrator dev-deks (Q-027), lalu seed peran sistem setiap tenant lewat
# ezcbt-migrator seed-system-roles (Q-057), dan terakhir pengguna platform sintetis (Q-103): 2 Super
# Admin dan 1 Support dengan password DEV_USER_PASSWORD. Butuh skema dan katalog izin dari make dev-migrate.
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
(set -a; . ./.env; set +a; cd .. && cargo run -q -p ezcbt-migrator -- dev-deks \
  && cargo run -q -p ezcbt-migrator -- seed-system-roles)

# Pengguna platform yang belum ada ditambah lewat ezcbt-migrator platform-user (password dari stdin).
for user in platform-super1:super_admin_platform platform-super2:super_admin_platform \
  platform-support:support_platform; do
  name=${user%%:*}
  exists=$(docker compose exec -T postgres psql -qtA -U postgres -d ezcbt -v name="$name" \
    <<< "SELECT count(*) FROM platform_users WHERE username = :'name';")
  if [ "$exists" = "0" ]; then
    (set -a; . ./.env; set +a; cd .. \
      && printf '%s' "$DEV_USER_PASSWORD" | cargo run -q -p ezcbt-migrator -- platform-user add "$name" "${user#*:}")
  fi
done
