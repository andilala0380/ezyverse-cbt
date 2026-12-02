# Lingkungan dev (F0-03). Rincian di dev/compose.yaml.
.PHONY: dev-up dev-down dev-seed

dev-up:
	bash dev/up.sh

dev-down:
	docker compose -f dev/compose.yaml down

dev-seed:
	bash dev/seed.sh
