# Lingkungan dev (F0-03, F0-04). Rincian di dev/compose.yaml.
.PHONY: dev-up dev-down dev-seed dev-migrate

dev-up:
	bash dev/up.sh

dev-down:
	docker compose -f dev/compose.yaml down

dev-seed:
	bash dev/seed.sh

# Menjalankan ezcbt-migrator dari host dengan EZCBT_ENV dan DATABASE_MIGRATOR_URL dari dev/.env.
dev-migrate:
	bash -c 'set -a; . dev/.env; set +a; cargo run -q -p ezcbt-migrator'
