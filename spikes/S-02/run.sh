#!/usr/bin/env bash
# Menjalankan satu skenario S-02 dan menambahkan hasilnya ke results/<skenario>.jsonl.
#   q1  INCR serentak 3 node (3 × 100.000)
#   c1  claim, belum ada sesi, skrip Lua             (10.000 putaran × 3 node)
#   c2  claim, perangkat d0 online, skrip Lua        (10.000 putaran × 3 node)
#   c3  claim, belum ada sesi, NON-atomik (kontrol)  (10.000 putaran × 3 node)
#   f1  fan-out 5.000 koneksi, 600 detik
#   f2  f1 + 1 konsumen lambat, 180 detik
#   r1  fan-out 180 detik, Dragonfly di-kill 90 detik setelah node siap dan dinyalakan lagi 5 detik kemudian
# Variabel: CAP (broadcast_channel_capacity fred, bawaan 32), QUEUE (antrean keluar, bawaan 256),
# PUBLISH (incr = INCR lalu PUBLISH, bawaan; lua = keduanya dalam satu skrip), DURATION, ROUNDS,
# DF_THREADS, DF_MAXMEMORY (flag Dragonfly; 0 = otomatis), TAG (label bebas di hasil).
set -euo pipefail
cd "$(dirname "$0")"
export MSYS_NO_PATHCONV=1
scenario=${1:?skenario: q1 c1 c2 c3 f1 f2 r1}
mkdir -p results run
out=results/$scenario.jsonl
tag=${TAG:-}

probe() { docker compose run --rm -T "$@" probe 2>>"run/$scenario.err" | grep '^{' | tail -1; }
now_us() { echo $(( $(date +%s%N) / 1000 )); }
record() { echo "{\"scenario\":\"$scenario\",\"tag\":\"$tag\",${1#\{}" | tee -a "$out"; }

docker compose up -d --wait dragonfly >/dev/null

case $scenario in
  q1)
    probe -e PROBE_MODE=seq-reset >/dev/null || true
    start=$(( $(now_us) + 8000000 ))
    for n in 0 1 2; do
      probe -e PROBE_MODE=seq -e PROBE_NODE=$n -e PROBE_START_US=$start > "run/q1-$n.json" &
    done
    wait
    for n in 0 1 2; do record "$(cat run/q1-$n.json)"; done
    record "$(probe -e PROBE_MODE=seq-verify -e PROBE_EXPECTED=300000)"
    ;;

  c1|c2|c3)
    rounds=${ROUNDS:-10000}
    case $scenario in
      c1) sc=absent atomic=true ;;
      c2) sc=present atomic=true ;;
      c3) sc=absent atomic=false ;;
    esac
    common=(-e PROBE_SCENARIO=$sc -e PROBE_ROUNDS=$rounds)
    record "$(probe -e PROBE_MODE=claim-setup "${common[@]}")"
    start=$(( $(now_us) + 10000000 ))
    for n in 0 1 2; do
      probe -e PROBE_MODE=claim -e PROBE_NODE=$n -e PROBE_ATOMIC=$atomic \
        -e PROBE_START_US=$start "${common[@]}" > "run/$scenario-$n.json" &
    done
    wait
    for n in 0 1 2; do record "$(cat run/$scenario-$n.json)"; done
    record "$(probe -e PROBE_MODE=claim-verify "${common[@]}")"
    ;;

  r0)
    # Diagnostik sambung ulang: dua klien (tanpa dan dengan pemeriksaan koneksi tak responsif)
    # selama 40 detik; Dragonfly di-kill pada detik 10 dan dinyalakan pada detik 15.
    ip() { docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' s02-dragonfly-1; }
    before=$(ip)
    # PARTITION=1: jaringan Dragonfly diputus 15 detik (tanpa FIN/RST) alih-alih kill.
    partition=${PARTITION:-0}
    for u in 0 ${UNRESPONSIVE:-2000}; do
      probe -e PROBE_MODE=ping -e PROBE_LABEL=u$u -e PROBE_UNRESPONSIVE_MS=$u \
        -e PROBE_DURATION_SECS=${DURATION:-40} > "run/r0-$u.json" &
    done
    sleep 12
    if [ "$partition" = 1 ]; then
      docker network disconnect s02_default s02-dragonfly-1
      sleep 15
      docker network connect --alias dragonfly s02_default s02-dragonfly-1
    else
      docker compose kill dragonfly >/dev/null
      sleep 5
      docker compose start dragonfly >/dev/null
    fi
    after=$(ip)
    wait
    record "{\"partition\":$partition,\"dragonfly_ip_before\":\"$before\",\"dragonfly_ip_after\":\"$after\"}"
    for u in 0 ${UNRESPONSIVE:-2000}; do record "$(cat run/r0-$u.json)"; done
    ;;

  f1|f2|r1)
    case $scenario in
      f1) duration=${DURATION:-600} slow=false ;;
      f2) duration=${DURATION:-180} slow=true ;;
      r1) duration=${DURATION:-180} slow=false ;;
    esac
    docker compose up -d --force-recreate node1 node2 node3 >/dev/null
    sleep 3
    stats=results/$scenario-stats.txt
    : > "$stats"
    ( while :; do
        docker stats --no-stream --format '{{.Name}} cpu={{.CPUPerc}} mem={{.MemUsage}}' \
          | grep '^s02-' | sed "s/^/$(date +%T) /" >> "$stats"
        sleep 30
      done ) &
    sampler=$!
    trap 'kill $sampler 2>/dev/null || true' EXIT
    if [ "$scenario" = r1 ]; then
      # Menunggu koneksi tersambung dan jendela run dimulai, lalu crash Dragonfly.
      ( until docker compose logs node1 2>/dev/null | grep -q 'node 0 siap'; do sleep 1; done
        sleep 90
        echo "$(date +%T) kill dragonfly" >> "$stats"
        docker compose kill dragonfly >/dev/null
        sleep 5
        docker compose start dragonfly >/dev/null
        echo "$(date +%T) dragonfly start" >> "$stats"
        # Dragonfly bisa keluar sesaat setelah start (misalnya maxmemory < 256 MiB × thread).
        sleep 10
        echo "$(date +%T) dragonfly $(docker inspect -f '{{.State.Status}} exit={{.State.ExitCode}}' s02-dragonfly-1)" >> "$stats" ) &
    fi
    line=$(probe -e PROBE_MODE=loadgen -e PROBE_DURATION_SECS=$duration -e PROBE_SLOW=$slow)
    record "{\"cap\":${CAP:-32},\"queue\":${QUEUE:-256},\"publish\":\"${PUBLISH:-incr}\",\"df_threads\":\"${DF_THREADS:-0}\",\"df_maxmemory\":\"${DF_MAXMEMORY:-0}\",${line#\{}"
    sleep 5
    for n in 1 2 3; do
      record "$(docker compose logs --no-log-prefix node$n | grep '^{' | tail -1)"
    done
    docker compose logs --no-color node1 node2 node3 2>&1 | grep -v '^{' | tail -100 > "results/$scenario-nodes.log" || true
    kill $sampler 2>/dev/null || true
    ;;

  *) echo "skenario tidak dikenal: $scenario" >&2; exit 1 ;;
esac
