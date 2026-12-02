#!/usr/bin/env bash
# Uji ulang terfokus: baca 100 MB lewat g2 segera setelah g1 dimatikan, lalu
# diulang setelah 30 dan 60 detik. Argumen: 2n atau 3n (bawaan). Hasil: results/garage-<sk>-readstall.jsonl
set -u
cd "$(dirname "$0")"
SC=${1:-3n}
SETUP_ONLY=1 bash run.sh $SC >/dev/null 2>&1
source ../lib.sh
SCENARIO=garage-$SC-readstall; NET=s04-garage_net; RESULTS="$RESULTS_DIR/$SCENARIO.jsonl"; : > "$RESULTS"
g() { local n=$1; shift; docker exec "s04-garage-$n-1" /garage "$@" 2>/dev/null; }
INFO=$(g g1 key info spike-key --show-secret)
export S3_ACCESS_KEY=$(echo "$INFO" | awk -F': *' '/Key ID/{print $2}')
export S3_SECRET_KEY=$(echo "$INFO" | awk -F': *' '/Secret key/{print $2}')
export S3_BUCKET=spike
STEP=upload probe $NET http://g1:3900 garage aws required upload big 100 >/dev/null
docker compose --profile witness --profile gateway stop g1 >/dev/null 2>&1
for wait in 0 30 60; do
  sleep $wait
  STEP="g1-down+${wait}s" probe $NET http://g2:3900 garage aws required verify big 100
done
[ "$SC" = 3n ] && STEP=g1-down-via-g3 probe $NET http://g3:3900 garage aws required verify big 100
docker compose --profile witness --profile gateway down -v >/dev/null 2>&1
