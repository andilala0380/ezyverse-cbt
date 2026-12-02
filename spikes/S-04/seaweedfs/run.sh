#!/usr/bin/env bash
# Spike S-04 — skenario SeaweedFS 4.56, replikasi 001 (2 salinan di server berbeda).
#   2n  2 host (BE §19.1): master tunggal di s1; volume dan filer+S3 di s1 dan s2
#   3n  3 host (s3 saksi): master raft di s1, s2, s3; volume di s1, s2, s3; filer+S3 di s1 dan s2
set -u
cd "$(dirname "$0")"
source ../lib.sh

SCENARIO="seaweedfs-$1"
case $1 in
  2n) HOSTS="s1 s2"; MASTERS="s1"; PROFILE="" ;;
  3n) HOSTS="s1 s2 s3"; MASTERS="s1 s2 s3"; PROFILE="--profile witness" ;;
  *) echo "skenario tidak dikenal"; exit 2 ;;
esac
NET=s04-seaweed_net
# Mode setup-only tidak menyentuh file hasil skenario.
if [ "${SETUP_ONLY:-}" = 1 ]; then RESULTS=/dev/null; else RESULTS="$RESULTS_DIR/$SCENARIO.jsonl"; fi
: > "$RESULTS"
dc() { docker compose $PROFILE "$@"; }
MSERVER=$(for m in $MASTERS; do printf '%s:9333,' $m; done); MSERVER=${MSERVER%,}
# weed shell dijalankan dari host yang disebut (bawaan s2, yang tidak pernah dimatikan saat diperiksa).
wsh() { local host=${WSH_HOST:-s2}; printf '%s\n' "$@" | docker exec -i "s04-seaweed-$host-1" weed shell -master="$MSERVER" 2>&1; }
data_bytes() { docker run --rm -v "s04-seaweed_$1:/v:ro" rust:1.100.1 du -sb /v/v | cut -f1; }

# Kredensial S3 acak untuk setiap run, hanya di run/ (di-gitignore).
mkdir -p run
rand() { od -vN32 -An -tx1 /dev/urandom | tr -d ' \n'; }
export S3_ACCESS_KEY="spike$(rand | cut -c1-15)" S3_SECRET_KEY="$(rand)" S3_BUCKET=spike
cat > run/s3.json <<JSON
{"identities":[{"name":"spike","credentials":[{"accessKey":"$S3_ACCESS_KEY","secretKey":"$S3_SECRET_KEY"}],"actions":["Admin","Read","Write","List","Tagging"]}]}
JSON
for h in s1 s2 s3; do
  {
    echo "mkdir -p /data/m /data/v /data/f"
    if [[ " $MASTERS " == *" $h "* ]]; then
      echo "weed master -ip=$h -port=9333 -mdir=/data/m -peers=$MSERVER -defaultReplication=001 -volumeSizeLimitMB=1024 &"
    fi
    echo "weed volume -ip=$h -port=8080 -dir=/data/v -max=30 -mserver=$MSERVER -dataCenter=dc1 -rack=r1 &"
    if [ "$h" != s3 ]; then
      echo "weed filer -ip=$h -port=8888 -master=$MSERVER -defaultStoreDir=/data/f -s3 -s3.port=8333 -s3.config=/etc/s3.json &"
    fi
    echo "wait"
  } > "run/$h.sh"
done

docker compose --profile witness down -v >/dev/null 2>&1
dc up -d >/dev/null 2>&1
E1=http://s1:8333; E2=http://s2:8333; REGION=us-east-1
note cluster-ready "klaster siap (bucket dibuat) dalam $(WSH_HOST=s1 wait_until 120 sh -c "printf 's3.bucket.create -name spike\n' | docker exec -i s04-seaweed-s1-1 weed shell -master=$MSERVER 2>&1 | grep -qv -i error") detik"
wait_until 120 probe_ok $NET $E1 $REGION aws required put-small warmup >/dev/null
wait_until 120 probe_ok $NET $E2 $REGION aws required get-small warmup >/dev/null
[ "${SETUP_ONLY:-}" = 1 ] && { echo setup-only; exit 0; }
note setup "seaweedfs 4.56, hosts=$HOSTS, masters=$MASTERS, replikasi 001"

# Uji 1–2: streaming 100 MB dan range request, semua klien, lewat s1.
streaming_and_range $NET $E1 $REGION
STEP=before-outage probe $NET $E1 $REGION aws required put-small small-before

# Uji 3: replikasi — s1 dimatikan, objek dibaca lewat s2.
dc stop s1 >/dev/null 2>&1
STEP=replica-read-s1-down probe $NET $E2 $REGION aws required verify big-aws-required 100
STEP=replica-read-s1-down probe $NET $E2 $REGION aws required get-small small-before
STEP=s1-down-write probe $NET $E2 $REGION aws required put-small small-s1-down
dc start s1 >/dev/null 2>&1
note s1-restart "baca lewat s1 pulih dalam $(wait_until 180 probe_ok $NET $E1 $REGION aws required get-small small-before) detik"
note s1-restart-write "tulis lewat s1 pulih dalam $(wait_until 180 probe_ok $NET $E1 $REGION aws required put-small small-after-s1) detik"

# Uji 4: s2 mati — baca dan tulis lewat s1.
dc stop s2 >/dev/null 2>&1
STEP=s2-down-read probe $NET $E1 $REGION aws required get-small small-before
STEP=s2-down-read probe $NET $E1 $REGION aws required verify big-aws-required 100
SEED=during STEP=s2-down-write probe $NET $E1 $REGION aws required put-small small-during
SEED=during STEP=s2-down-write probe $NET $E1 $REGION aws required upload mid-during 10
dc start s2 >/dev/null 2>&1
note writable-after-s2-restart "tulis lewat s2 berhasil setelah $(wait_until 180 probe_ok $NET $E2 $REGION aws required put-small small-after) detik"
STEP=after-s2-restart-write probe $NET $E1 $REGION aws required put-small small-after-s1b

# Sinkron ulang: tanpa tindakan, lalu volume.fix.replication bila perlu.
# Sinyal: jumlah volume "under replicated" pada volume.fix.replication mode simulasi (0 = sehat).
under_rep() { WSH_HOST=s1 wsh "lock" "volume.fix.replication" "unlock" | grep -c "under replicated"; }
healthy() { [ "$(under_rep)" = 0 ]; }
note under-replicated-after-restart "volume kurang replika segera setelah s2 hidup: $(under_rep)"
SYNC=$(wait_until 660 healthy)
note resync-passive "tanpa tindakan: semua volume 2 salinan setelah $SYNC detik (batas 660; sisa kurang replika: $(under_rep))"
if [ "$SYNC" = timeout ]; then
  WSH_HOST=s1 wsh "lock" "volume.fix.replication -apply" "unlock" > "$RESULTS_DIR/$SCENARIO-fix-replication.txt"
  SYNC=$(wait_until 300 healthy)
  note resync-repair "setelah volume.fix.replication -apply: sehat setelah $SYNC detik (sisa kurang replika: $(under_rep))"
fi

# Bukti s2 memegang data yang ditulis saat ia mati: s1 dimatikan, baca lewat s2.
dc stop s1 >/dev/null 2>&1
SEED=during STEP=s2-after-resync-s1-down probe $NET $E2 $REGION aws required verify mid-during 10
SEED=during STEP=s2-after-resync-s1-down probe $NET $E2 $REGION aws required get-small small-during
dc start s1 >/dev/null 2>&1

docker compose --profile witness down -v >/dev/null 2>&1
echo "selesai: $RESULTS"
