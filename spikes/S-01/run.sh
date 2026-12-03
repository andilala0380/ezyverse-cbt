#!/usr/bin/env bash
# S-01: run.sh <s1..s7> — menjalankan satu skenario, menulis results/<skenario>.jsonl dan log.
#   s1  PgBouncer, max_prepared_statements=200, cache statement sqlx bawaan, 1 juta operasi
#   s2  PgBouncer, max_prepared_statements=0,   statement_cache_capacity(0), 1 juta operasi
#   s3  PgBouncer, max_prepared_statements=0,   cache bawaan (konfigurasi salah), 20.000 operasi
#   s4  PgBouncer, max_prepared_statements=200, set_config(…, false) (kontrol negatif), 20.000 operasi
#   s5  PostgreSQL langsung, cache bawaan, 1 juta operasi (pembanding)
#   s6  PostgreSQL langsung, transaksi baca tanpa set_config (hanya mengukur biaya set_config), 1 juta operasi
#   s7  PgBouncer seperti s1, transaksi rollback/galat di-drop tanpa ROLLBACK eksplisit, 1 juta operasi
# Variabel opsional: OPS, WORKERS, POOL_SIZE (default_pool_size PgBouncer, bawaan 10),
# IGNORE_STARTUP_PARAMETERS, EXTRA_FLOAT_DIGITS (bawaan `none`: sqlx tidak mengirim extra_float_digits,
# yang ditolak PgBouncer; `default` = bawaan sqlx, lihat results/s0-startup-param.jsonl).
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"
scenario=${1:?skenario: s1..s7}

case $scenario in
  s1) mps=200; cache=default; local=true;  target=pgbouncer; ops=${OPS:-1000000} ;;
  s2) mps=0;   cache=0;       local=true;  target=pgbouncer; ops=${OPS:-1000000} ;;
  s3) mps=0;   cache=default; local=true;  target=pgbouncer; ops=${OPS:-20000} ;;
  s4) mps=200; cache=default; local=false; target=pgbouncer; ops=${OPS:-20000} ;;
  s5) mps=200; cache=default; local=true;  target=postgres;  ops=${OPS:-1000000} ;;
  s6) mps=200; cache=default; local=true;  target=postgres;  ops=${OPS:-1000000}; set_config=false ;;
  s7) mps=200; cache=default; local=true;  target=pgbouncer; ops=${OPS:-1000000}; drop_tx=true ;;
  *) echo "skenario tidak dikenal: $scenario" >&2; exit 2 ;;
esac
workers=${WORKERS:-50}
pool_size=${POOL_SIZE:-10}

mkdir -p run results
rand_hex() { od -vN"$1" -An -tx1 /dev/urandom | tr -d ' \n'; }
[ -f run/secrets.env ] || { umask 077; {
  echo "S01_POSTGRES_PASSWORD=$(rand_hex 16)"
  echo "S01_APP_PASSWORD=$(rand_hex 16)"
} > run/secrets.env; }
set -a; . run/secrets.env; set +a

cat > run/pgbouncer.ini <<INI
[databases]
ezcbt = host=postgres port=5432 dbname=ezcbt

[pgbouncer]
listen_addr = 0.0.0.0
listen_port = 6432
auth_type = scram-sha-256
auth_file = /etc/pgbouncer/userlist.txt
pool_mode = transaction
default_pool_size = $pool_size
max_client_conn = 500
max_prepared_statements = $mps
ignore_startup_parameters = ${IGNORE_STARTUP_PARAMETERS:-}
INI
echo "\"ezcbt_app\" \"$S01_APP_PASSWORD\"" > run/userlist.txt

docker compose up -d --wait postgres >/dev/null
psql_su() { docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -q -U postgres -d ezcbt "$@"; }
psql_su < ../../crates/migrator/sql/bootstrap.sql
psql_su -v pw="$S01_APP_PASSWORD" <<<"ALTER ROLE ezcbt_app PASSWORD :'pw';"
psql_su < setup.sql
docker compose up -d --force-recreate pgbouncer >/dev/null
sleep 2

if [ "$target" = pgbouncer ]; then host=pgbouncer:6432; else host=postgres:5432; fi

# Sampel jumlah backend PostgreSQL milik ezcbt_app selama run: bukti sambungan server dipakai bergantian.
backends=run/backends-$scenario.txt; : > "$backends"
( while :; do psql_su -At -c "SELECT count(*) FROM pg_stat_activity WHERE usename = 'ezcbt_app'" >> "$backends" 2>/dev/null || true; sleep 1; done ) &
sampler=$!
trap 'kill $sampler 2>/dev/null || true' EXIT

line=$(docker run --rm --network s01_default \
  -e PROBE_URL="postgres://ezcbt_app:${S01_APP_PASSWORD}@${host}/ezcbt" \
  -e PROBE_SCENARIO="$scenario" -e PROBE_WORKERS="$workers" -e PROBE_OPS="$ops" \
  -e PROBE_CACHE="$cache" -e PROBE_LOCAL="$local" -e PROBE_EXTRA_FLOAT_DIGITS="${EXTRA_FLOAT_DIGITS:-none}" \
  -e PROBE_SET_CONFIG="${set_config:-true}" -e PROBE_DROP="${drop_tx:-false}" \
  -v s01-target:/t:ro rust:1.100.1 /t/release/s01probe 2>&1 | tail -1)
kill $sampler 2>/dev/null || true
max_backends=$(sort -n "$backends" | tail -1)
pgb=$(docker compose exec -T pgbouncer pgbouncer --version 2>/dev/null | head -1 || echo -)

case $line in \{*) ;; *) line="{\"ok\":false,\"error\":\"${line//\"/\'}\"}" ;; esac
line="{\"target\":\"$target\",\"max_prepared_statements\":$mps,\"default_pool_size\":$pool_size,\"max_app_backends\":${max_backends:-0},\"pgbouncer\":\"$pgb\",${line#\{}"
echo "$line" | tee -a "results/$scenario.jsonl"
docker compose logs --no-color --tail 200 pgbouncer > "results/$scenario-pgbouncer.log" 2>&1 || true
