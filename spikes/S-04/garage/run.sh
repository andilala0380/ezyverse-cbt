#!/usr/bin/env bash
# Spike S-04 — skenario Garage.
#   2n            2 node, replication_factor 2, consistency_mode consistent (topologi BE §19.1)
#   2n-dangerous  2 node, replication_factor 2, consistency_mode dangerous
#   3n            3 node (g3 saksi), replication_factor 3, consistency_mode consistent
#   2n-gw         seperti 2n, ditambah gateway node gw (tanpa kapasitas, mewakili host app);
#                 klien hanya bicara ke gw
set -u
cd "$(dirname "$0")"
source ../lib.sh

SCENARIO="garage-$1"
# RPC_TIMEOUT_MSEC (opsional): mengisi rpc_timeout_msec Garage; nama skenario diberi akhiran.
[ -n "${RPC_TIMEOUT_MSEC:-}" ] && SCENARIO="$SCENARIO-rpc${RPC_TIMEOUT_MSEC}ms"
case $1 in
  2n) RF=2; MODE=consistent; NODES="g1 g2"; PROFILE="" ;;
  2n-dangerous) RF=2; MODE=dangerous; NODES="g1 g2"; PROFILE="" ;;
  3n) RF=3; MODE=consistent; NODES="g1 g2 g3"; PROFILE="--profile witness" ;;
  2n-gw) RF=2; MODE=consistent; NODES="g1 g2 gw"; PROFILE="--profile gateway" ;;
  *) echo "skenario tidak dikenal"; exit 2 ;;
esac
NET=s04-garage_net
# Mode setup-only tidak menyentuh file hasil skenario.
if [ "${SETUP_ONLY:-}" = 1 ]; then RESULTS=/dev/null; else RESULTS="$RESULTS_DIR/$SCENARIO.jsonl"; fi
: > "$RESULTS"
dc() { docker compose $PROFILE "$@"; }
g() { local n=$1; shift; docker exec "s04-garage-$n-1" /garage "$@"; }
ip() { case $1 in g1) echo 172.28.4.11;; g2) echo 172.28.4.12;; g3) echo 172.28.4.13;; gw) echo 172.28.4.20;; esac; }
data_bytes() { docker run --rm -v "s04-garage_$1:/v:ro" rust:1.100.1 du -sb /v/data | cut -f1; }

# Secret acak untuk setiap run, hanya di run/ (di-gitignore).
mkdir -p run
rand() { od -vN32 -An -tx1 /dev/urandom | tr -d ' \n'; }
RPC_SECRET=$(rand); ADMIN_TOKEN=$(rand)
for n in g1 g2 g3 gw; do
  cat > "run/$n.toml" <<TOML
metadata_dir = "/var/lib/garage/meta"
data_dir = "/var/lib/garage/data"
db_engine = "lmdb"
replication_factor = $RF
consistency_mode = "$MODE"
rpc_bind_addr = "[::]:3901"
rpc_public_addr = "$(ip $n):3901"
rpc_secret = "$RPC_SECRET"
${RPC_TIMEOUT_MSEC:+rpc_timeout_msec = $RPC_TIMEOUT_MSEC}

[s3_api]
s3_region = "garage"
api_bind_addr = "[::]:3900"

[admin]
api_bind_addr = "[::]:3903"
admin_token = "$ADMIN_TOKEN"
TOML
done

docker compose --profile witness --profile gateway down -v >/dev/null 2>&1
dc up -d >/dev/null 2>&1
for n in $NODES; do wait_until 60 g $n status >/dev/null; done

# Bentuk klaster: g1 terhubung ke node lain, setiap node satu zona (z1, z2, z3).
for n in $NODES; do [ $n = g1 ] || g g1 node connect "$(g $n node id -q)" >/dev/null; done
z=0
for n in $NODES; do
  id=$(g $n node id -q | cut -d@ -f1)
  if [ $n = gw ]; then
    g g1 layout assign -z z0 -g "$id" >/dev/null   # gateway: tanpa kapasitas penyimpanan
  else
    z=$((z+1)); g g1 layout assign -z "z$z" -c 10G "$id" >/dev/null
  fi
done
g g1 layout apply --version 1 >/dev/null
wait_until 60 g g1 bucket create spike >/dev/null
KEY_OUT=$(g g1 key create spike-key)
export S3_ACCESS_KEY=$(echo "$KEY_OUT" | awk -F': *' '/Key ID/{print $2}')
export S3_SECRET_KEY=$(echo "$KEY_OUT" | awk -F': *' '/Secret key/{print $2}')
export S3_BUCKET=spike
g g1 bucket allow --read --write --owner spike --key spike-key >/dev/null
# bootstrap_peers: tanpa ini, node yang restart sebelum daftar peer tersimpan tidak menyambung
# kembali (ditemukan di run pertama; lihat results/garage-2n-*-peering.log versi awal).
PEERS=""
for n in $NODES; do PEERS="$PEERS\"$(g $n node id -q)\", "; done
for n in $NODES; do sed -i "/^rpc_secret/a bootstrap_peers = [${PEERS%, }]" "run/$n.toml"; done
dc restart >/dev/null 2>&1
for n in $NODES; do wait_until 60 g $n status >/dev/null; done
wait_until 60 probe_ok $NET http://g1:3900 garage aws required put-small warmup >/dev/null
[ "${SETUP_ONLY:-}" = 1 ] && { echo setup-only; exit 0; }
note setup "garage v2.3.0, nodes=$NODES, replication_factor=$RF, consistency_mode=$MODE"

# Skenario gateway: semua request lewat gw; node data dimatikan bergantian.
if [ "$1" = 2n-gw ]; then
  EG=http://gw:3900
  STEP=upload probe $NET $EG garage aws required upload big 100
  STEP=verify probe $NET $EG garage aws required verify big 100
  STEP=range probe $NET $EG garage aws required range big 100
  STEP=before-outage probe $NET $EG garage aws required put-small small-before
  for down in g1 g2; do
    dc stop $down >/dev/null 2>&1
    STEP=$down-down+0s probe $NET $EG garage aws required verify big 100
    STEP=$down-down+0s probe $NET $EG garage aws required get-small small-before
    STEP=$down-down-write probe $NET $EG garage aws required put-small small-$down-down
    sleep 30
    STEP=$down-down+30s probe $NET $EG garage aws required verify big 100
    STEP=$down-down+30s probe $NET $EG garage aws required get-small small-before
    dc start $down >/dev/null 2>&1
    note $down-restart-write "tulis lewat gw pulih $(wait_until 180 probe_ok $NET $EG garage aws required put-small small-after-$down) detik setelah $down hidup"
  done
  docker compose --profile witness --profile gateway down -v >/dev/null 2>&1
  echo "selesai: $RESULTS"
  exit 0
fi
E1=http://g1:3900; E2=http://g2:3900

# Uji 1–2: streaming 100 MB dan range request, semua klien, lewat g1.
streaming_and_range $NET $E1 garage
STEP=before-outage probe $NET $E1 garage aws required put-small small-before

# Uji 3: replikasi — g1 dimatikan, objek dibaca dari g2.
dc stop g1 >/dev/null 2>&1
STEP=replica-read-g1-down probe $NET $E2 garage aws required verify big-aws-required 100
STEP=replica-read-g1-down probe $NET $E2 garage aws required get-small small-before
dc start g1 >/dev/null 2>&1
note g1-restart "g1 kembali sehat dalam $(wait_until 120 g g1 status) detik"
wait_until 120 probe_ok $NET $E1 garage aws required get-small small-before >/dev/null

# Uji 4: g2 mati — baca dan tulis lewat g1.
dc stop g2 >/dev/null 2>&1
STEP=g2-down-read probe $NET $E1 garage aws required get-small small-before
STEP=g2-down-read probe $NET $E1 garage aws required verify big-aws-required 100
# Data saat outage memakai seed sendiri agar tidak terdeduplikasi dengan objek sebelumnya.
SEED=during STEP=g2-down-write probe $NET $E1 garage aws required put-small small-during
SEED=during STEP=g2-down-write probe $NET $E1 garage aws required upload mid-during 10
dc start g2 >/dev/null 2>&1
note g2-restart "g2 kembali sehat dalam $(wait_until 120 g g2 status) detik"
WR=$(wait_until 180 probe_ok $NET $E1 garage aws required put-small small-after)
note writable-after-g2-restart "tulis kembali berhasil setelah $WR detik"
STEP=after-g2-restart-write probe $NET $E1 garage aws required put-small small-after
STEP=after-g2-restart-write probe $NET $E2 garage aws required put-small small-after-g2
g g1 status 2>/dev/null > "$RESULTS_DIR/$SCENARIO-status.txt"
for n in g1 g2; do docker logs "s04-garage-$n-1" 2>&1 | grep -E "peering|netapp|quorum|layout" | grep -v 127.0.0.1 > "$RESULTS_DIR/$SCENARIO-$n-peering.log"; done
same_size() { [ "$(data_bytes g1)" = "$(data_bytes g2)" ]; }
SYNC=$(wait_until 660 same_size)
note resync-passive "tanpa tindakan: ukuran data g2 = g1 setelah $SYNC detik (batas 660; g1=$(data_bytes g1) B, g2=$(data_bytes g2) B)"
if [ "$SYNC" = timeout ]; then
  g g1 repair -a --yes tables >/dev/null 2>&1; g g1 repair -a --yes blocks >/dev/null 2>&1
  SYNC=$(wait_until 300 same_size)
  note resync-repair "setelah garage repair tables+blocks: sama setelah $SYNC detik (g1=$(data_bytes g1) B, g2=$(data_bytes g2) B)"
fi

# Bukti g2 memegang data yang ditulis saat ia mati: g1 dimatikan, baca dari g2.
dc stop g1 >/dev/null 2>&1
SEED=during STEP=g2-after-resync-g1-down probe $NET $E2 garage aws required verify mid-during 10
SEED=during STEP=g2-after-resync-g1-down probe $NET $E2 garage aws required get-small small-during
dc start g1 >/dev/null 2>&1

docker compose --profile witness --profile gateway down -v >/dev/null 2>&1
echo "selesai: $RESULTS"
