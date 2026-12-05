#!/bin/sh
# S-05: dijalankan di dalam kontainer rust:1.100.1 (lihat README.md). Keluaran mentah ke results/.
set -eu
cd "$(dirname "$0")"
mkdir -p results
ITERS="${ITERS:-1000000}"
THREADS="$(nproc)"
{
  echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  rustc --version
  echo "cedar-policy: $(grep -A1 'name = "cedar-policy"' Cargo.lock | tail -1)"
  echo "nproc: $THREADS"
  grep -m1 'model name' /proc/cpuinfo || true
  grep MemTotal /proc/meminfo || true
} > results/env.txt
cargo build --release --locked 2>&1 | tail -1
P=./target/release/s05probe
$P validate > results/validate.txt
$P correctness > results/correctness.txt
for A in 100 300; do $P build "$A" 1000; done > results/build.txt
: > results/bench.txt
for A in 100 300; do
  for R in 1 10; do
    for T in 1 "$THREADS"; do
      $P bench "$A" "$R" "$T" "$ITERS" >> results/bench.txt
      echo "selesai actions=$A roles=$R threads=$T"
    done
  done
done
echo "S-05 selesai"
