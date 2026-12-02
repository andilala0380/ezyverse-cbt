#!/usr/bin/env bash
# Inisialisasi Garage dev: layout 1 node, key S3, dan bucket dari dev/.env. Aman dijalankan ulang.
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"
set -a; . ./.env; set +a

g() { docker compose exec -T -e RUST_LOG=warn garage /garage "$@"; }

if g status | grep -q "NO ROLE ASSIGNED"; then
  g layout assign -z dc1 -c 10G "$(g node id -q | cut -d@ -f1)" >/dev/null
  g layout apply --version 1 >/dev/null
  echo "garage: layout diterapkan"
fi
g key info "$S3_ACCESS_KEY" >/dev/null 2>&1 \
  || { g key import -n ezcbt-dev --yes "$S3_ACCESS_KEY" "$S3_SECRET_KEY" >/dev/null; echo "garage: key dibuat"; }
g bucket info "$S3_BUCKET" >/dev/null 2>&1 \
  || { g bucket create "$S3_BUCKET" >/dev/null; echo "garage: bucket $S3_BUCKET dibuat"; }
g bucket allow --read --write --owner "$S3_BUCKET" --key "$S3_ACCESS_KEY" >/dev/null
