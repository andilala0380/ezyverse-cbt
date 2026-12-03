#!/usr/bin/env bash
# Bootstrap role database (BE §5.1, Q-018) dan password dari dev/.env. Aman dijalankan ulang.
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"
set -a; . ./.env; set +a

psql_su() { docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -q -U postgres -d ezcbt "$@"; }

psql_su < ../crates/migrator/sql/bootstrap.sql
psql_su -v pw_migrator="$DEV_DB_PASSWORD_MIGRATOR" -v pw_app="$DEV_DB_PASSWORD_APP" \
  -v pw_platform="$DEV_DB_PASSWORD_PLATFORM" -v pw_worker="$DEV_DB_PASSWORD_WORKER" <<'SQL'
ALTER ROLE ezcbt_migrator PASSWORD :'pw_migrator';
ALTER ROLE ezcbt_app PASSWORD :'pw_app';
ALTER ROLE ezcbt_platform PASSWORD :'pw_platform';
ALTER ROLE ezcbt_worker PASSWORD :'pw_worker';
SQL
echo "postgres: role database siap"
