#!/bin/sh
# Tests scripts/check-worker-image-toolchain.sh: a planted mismatch fails and names both versions,
# the repository's real files pass, and a file the check cannot read a version from fails.
# Run: sh scripts/test-check-worker-image-toolchain.sh
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
check="$here/check-worker-image-toolchain.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

fails=0
ok() { echo "ok   - $1"; }
bad() { echo "FAIL - $1"; fails=$((fails + 1)); }

# The real files pass.
if out=$(sh "$check" "$root/rust-toolchain.toml" "$root/worker-image/Dockerfile" 2>&1); then
  ok "the repository's rust-toolchain.toml and worker-image/Dockerfile agree"
else
  bad "the repository's own files fail: $out"
fi

# A planted mismatch fails, and the message names both versions.
printf '[toolchain]\nchannel = "1.0.0"\n' > "$tmp/toolchain.toml"
if out=$(sh "$check" "$tmp/toolchain.toml" "$root/worker-image/Dockerfile" 2>&1); then
  bad "a rust-toolchain.toml of 1.0.0 passed against the Dockerfile"
else
  case $out in
    *1.0.0*) ok "a planted mismatch fails, naming the toolchain's version" ;;
    *) bad "the mismatch message does not name 1.0.0: $out" ;;
  esac
  dv=$(sed -n 's/^ARG RUST=rust:\([0-9][0-9.]*\).*/\1/p' "$root/worker-image/Dockerfile")
  case $out in
    *"$dv"*) ok "and the Dockerfile's version ($dv)" ;;
    *) bad "the mismatch message does not name the Dockerfile's $dv: $out" ;;
  esac
fi

# The other way round: the Dockerfile is the one that drifts.
sed 's/^ARG RUST=rust:[0-9.]*/ARG RUST=rust:1.0.0/' "$root/worker-image/Dockerfile" > "$tmp/Dockerfile"
if sh "$check" "$root/rust-toolchain.toml" "$tmp/Dockerfile" >/dev/null 2>&1; then
  bad "a Dockerfile installing Rust 1.0.0 passed"
else
  ok "a Dockerfile that installs another Rust fails"
fi

# A version the check cannot read is a failure, never a pass.
printf '[toolchain]\nchannel = "stable"\n' > "$tmp/stable.toml"
if sh "$check" "$tmp/stable.toml" "$root/worker-image/Dockerfile" >/dev/null 2>&1; then
  bad "channel = \"stable\" passed"
else
  ok "a channel that is not an exact version fails"
fi
printf 'FROM scratch\n' > "$tmp/none"
if sh "$check" "$root/rust-toolchain.toml" "$tmp/none" >/dev/null 2>&1; then
  bad "a Dockerfile with no Rust version passed"
else
  ok "a Dockerfile with no Rust version fails"
fi

[ "$fails" -eq 0 ] || { echo "$fails failed"; exit 1; }
echo "all passed"
