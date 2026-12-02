# Fungsi bersama skrip uji S-04. Dipakai lewat `source`.
export MSYS_NO_PATHCONV=1
RESULTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/results"

# probe <jaringan> <endpoint> <region> <klien> <checksum> <perintah> <key> [mb]
# Menjalankan s3probe di kontainer pada jaringan klaster; menulis satu baris JSON ke $RESULTS
# dengan tambahan field scenario dan step.
probe() {
  local net=$1 endpoint=$2 region=$3 client=$4 checksum=$5 cmd=$6 key=$7 mb=${8:-0}
  local line
  line=$(docker run --rm --network "$net" \
    -e S3_ENDPOINT="$endpoint" -e S3_REGION="$region" -e S3_BUCKET="$S3_BUCKET" \
    -e S3_ACCESS_KEY="$S3_ACCESS_KEY" -e S3_SECRET_KEY="$S3_SECRET_KEY" -e AWS_CHECKSUM="$checksum" \
    -e S04_SEED="${SEED:-s04}" -v s04-target:/t:ro rust:1.100.1 /t/release/s3probe "$client" "$cmd" "$key" "$mb" 2>&1 | tail -1)
  case $line in
    \{*) ;;
    *) line="{\"ok\":false,\"error\":\"keluaran tidak dikenal: ${line//\"/\'}\"}" ;;
  esac
  line="{\"scenario\":\"$SCENARIO\",\"step\":\"$STEP\",\"endpoint\":\"$endpoint\",${line#\{}"
  echo "$line" | tee -a "$RESULTS"
}

# Uji 1 dan 2: upload streaming 100 MB, verifikasi SHA-256, range request, untuk tiap klien.
streaming_and_range() {
  local net=$1 endpoint=$2 region=$3 c
  for c in "aws default" "aws required" "rusts3 -"; do
    set -- $c
    local key="big-$1-$2"
    STEP=upload probe "$net" "$endpoint" "$region" "$1" "$2" upload "$key" 100
    STEP=verify probe "$net" "$endpoint" "$region" "$1" "$2" verify "$key" 100
    STEP=range probe "$net" "$endpoint" "$region" "$1" "$2" range "$key" 100
  done
}

# wait_until <batas detik> <perintah...>: mengulang perintah tiap detik; mencetak detik yang dibutuhkan
# atau "timeout".
wait_until() {
  local limit=$1; shift
  local start=$SECONDS
  while (( SECONDS - start < limit )); do
    if "$@" >/dev/null 2>&1; then echo $(( SECONDS - start )); return 0; fi
    sleep 1
  done
  echo timeout; return 1
}

note() { echo "{\"scenario\":\"$SCENARIO\",\"step\":\"$1\",\"note\":\"$2\"}" | tee -a "$RESULTS"; }

# probe_ok <argumen probe...>: seperti probe, tetapi tidak dicatat; status keluar 0 bila ok.
probe_ok() { RESULTS=/dev/null STEP=check probe "$@" | grep -q '"ok":true'; }
