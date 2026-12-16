# Lingkungan dev (F0-03, F0-04). Rincian di dev/compose.yaml.
.PHONY: dev-up dev-down dev-seed dev-migrate dev-users dev-api

dev-up:
	bash dev/up.sh

dev-down:
	docker compose -f dev/compose.yaml down

dev-seed:
	bash dev/seed.sh

# Menjalankan ezcbt-migrator dari host dengan EZCBT_ENV dan DATABASE_MIGRATOR_URL dari dev/.env.
dev-migrate:
	bash -c 'set -a; . dev/.env; set +a; cargo run -q -p ezcbt-migrator'

# Akun sintetis E2E frontend (F0-24); butuh dev-migrate dan dev-seed lebih dulu.
dev-users:
	bash dev/e2e-users.sh

# Menjalankan ezcbt-api dengan dev/.env di 127.0.0.1:8080 (API_LISTEN_ADDR), untuk pnpm dev dan pnpm e2e.
dev-api:
	bash -c 'set -a; . dev/.env; set +a; cargo run -q -p ezcbt-api'
