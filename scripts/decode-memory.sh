#!/bin/sh
# In-process peak-memory table for `thumbnail::make_thumbnail` (ticket #104).
# Needs no database. Linux only (reads VmHWM from /proc/self/status).
#   sh scripts/decode-memory.sh            # full table
# Each case runs in its own process so VmHWM is that case's own peak.
set -e
cargo build --release -p web --features ssr --example decode_memory >&2
bin=target/release/examples/decode_memory
echo "| format | size | decodes at once | held upload copies | file MB | RSS before MB | peak VmHWM MB | wall ms | result |"
echo "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"
for fmt in jpeg png webp; do
  for size in "4000 3000" "4000 4000" "5000 4000" "6000 6000"; do
    for n in 1 2 4; do
      $bin $fmt $size $n
    done
  done
done
# Thin strips: no edge limit exists; the pixel cap alone must bound the cost.
for fmt in jpeg png webp; do
  for size in "8192 1950" "8193 1950" "16000 1000" "8192 1" "8193 1"; do
    for n in 1 2; do
      $bin $fmt $size $n
    done
  done
done
# Upload path: a file padded to 20 MiB and to 21 MiB, with 2 held copies
# (multipart field bytes and `to_vec`) per decode in flight.
for pad in 20 21; do
  for n in 1 2 4; do
    $bin jpeg 4000 3000 $n $pad 2
  done
done
