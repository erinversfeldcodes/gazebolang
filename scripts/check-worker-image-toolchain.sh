#!/bin/sh
# Fails when the Rust the worker image installs is not the Rust this repository builds with.
# rust-toolchain.toml's `channel` is the fact; worker-image/Dockerfile's `ARG RUST=rust:X.Y.Z...`
# is the copy that must follow it.
# Run: sh scripts/check-worker-image-toolchain.sh [rust-toolchain.toml [worker-image/Dockerfile]]
here=$(cd "$(dirname "$0")" && pwd)
toolchain=${1:-$here/../rust-toolchain.toml}
dockerfile=${2:-$here/../worker-image/Dockerfile}

fail() { echo "worker-image toolchain: $*" >&2; exit 1; }
[ -r "$toolchain" ] || fail "cannot read $toolchain"
[ -r "$dockerfile" ] || fail "cannot read $dockerfile"

want=$(sed -n 's/^channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$toolchain" | head -n 1)
case $want in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) fail "$toolchain has channel '${want}', not an exact version like 1.99.1" ;;
esac
have=$(sed -n 's/^ARG RUST=rust:\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p' "$dockerfile" | head -n 1)
[ -n "$have" ] || fail "$dockerfile has no 'ARG RUST=rust:X.Y.Z' line to read the installed Rust from"

if [ "$want" != "$have" ]; then
  fail "rust-toolchain.toml says $want but worker-image/Dockerfile installs $have; set ARG RUST in worker-image/Dockerfile to the rust:$want-slim-trixie image (with its digest, and the header's version) and republish the worker image"
fi
echo "worker image installs Rust $have, as rust-toolchain.toml says"
