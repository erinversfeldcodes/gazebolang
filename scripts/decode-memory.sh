#!/bin/sh
# In-process peak-memory table for `thumbnail::make_thumbnail` (ticket #104).
# Needs no database. Linux only (reads VmHWM from /proc/self/status).
#   sh scripts/decode-memory.sh            # full table
# Each case runs in its own process so VmHWM is that case's own peak.
set -e
cargo build --release -p web --features ssr --example decode_memory >&2
bin=target/release/examples/decode_memory
echo "| format | size | decodes at once | file MB | RSS before MB | peak VmHWM MB | wall ms | result |"
echo "| --- | --- | --- | --- | --- | --- | --- | --- |"
for fmt in jpeg png webp; do
  for size in "4000 3000" "4000 4000" "5000 4000" "6000 6000"; do
    for n in 1 2 4; do
      $bin $fmt $size $n
    done
  done
done
