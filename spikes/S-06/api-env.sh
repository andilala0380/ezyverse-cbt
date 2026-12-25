# Lingkungan ezcbt-api di kontainer spike: dev/.env + URL layanan di jaringan ezcbt-dev_default.
# Tidak memuat rahasia; nilainya dibaca dari dev/.env (dibuat acak oleh dev/up.sh).
set -a; . /w/dev/.env; set +a
export DATABASE_URL="postgres://ezcbt_app:${DEV_DB_PASSWORD_APP}@pgbouncer:6432/ezcbt"
export DATABASE_PLATFORM_URL="postgres://ezcbt_platform:${DEV_DB_PASSWORD_PLATFORM}@pgbouncer:6432/ezcbt"
export DATABASE_WORKER_QUEUE_URL="postgres://ezcbt_worker:${DEV_DB_PASSWORD_WORKER}@pgbouncer:6432/ezcbt"
export DATABASE_MIGRATOR_URL="postgres://ezcbt_migrator:${DEV_DB_PASSWORD_MIGRATOR}@postgres:5432/ezcbt"
export DRAGONFLY_URL="redis://dragonfly:6379"
export S3_ENDPOINT="http://garage:3900"
export API_LISTEN_ADDR="0.0.0.0:8080"
