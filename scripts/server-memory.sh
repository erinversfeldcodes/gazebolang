#!/usr/bin/env bash
# Measures the `web` server's memory inside its runtime image, in a 512 MB
# container with no swap, phase by phase (ticket #108, for #104).
#
#   scripts/server-memory.sh                    # baseline run (builds gzmem/web:base)
#   scripts/server-memory.sh --levers           # baseline + every env lever, one at a time
#   scripts/server-memory.sh --label x --image gzmem/web:x --env MALLOC_ARENA_MAX=2
#
# Needs: docker (with `docker compose`), curl, python3, node/npm (for the
# end-to-end suite). Written for bash 3.2 and a Mac without `timeout`.
# Everything it starts is named gzmem-*, in compose project `gzmem`, on host
# ports 13000/13900/13902/13903/15432 (override with GZMEM_*_PORT); it never
# touches other containers. `--clean` removes only what this script made.
set -u
export LC_ALL=C

ROOT=$(cd "$(dirname "$0")/.." && pwd)
COMPOSE="docker compose -p gzmem -f $ROOT/scripts/server-memory.compose.yml"
WEB=gzmem-web
NET=gzmem_default
WEB_PORT=${GZMEM_WEB_PORT:-13000}
export GZMEM_PG_PORT=${GZMEM_PG_PORT:-15432}
export GZMEM_S3_PORT=${GZMEM_S3_PORT:-13900}
export GZMEM_S3WEB_PORT=${GZMEM_S3WEB_PORT:-13902}
export GZMEM_ADMIN_PORT=${GZMEM_ADMIN_PORT:-13903}
MEM=${GZMEM_MEMORY:-512m}
IDLE_WAIT=${GZMEM_IDLE_WAIT:-20}
SUITE_TIMEOUT=${GZMEM_SUITE_TIMEOUT:-2400}   # seconds
BURSTS=${GZMEM_BURSTS:-10}
OUT=${GZMEM_OUT:-$ROOT/scripts/server-memory-results.md}
SCRATCH=${GZMEM_SCRATCH:-${TMPDIR:-/tmp}/gzmem}
BASE_URL=http://127.0.0.1:$WEB_PORT
DB_HOST_URL=postgres://app:app@127.0.0.1:$GZMEM_PG_PORT/app
PASSWORD=correct-horse-battery-staple
LOGIN_EMAIL=mem-login@example.com

LABEL=base
IMAGE=
EXTRA_ENV=
SUITE_WORKERS=2
SKIP_SUITE=0
MODE=single

while [ $# -gt 0 ]; do
  case "$1" in
    --label) LABEL=$2; shift 2 ;;
    --image) IMAGE=$2; shift 2 ;;
    --env) EXTRA_ENV="$EXTRA_ENV -e $2"; shift 2 ;;
    --workers) SUITE_WORKERS=$2; shift 2 ;;
    --skip-suite) SKIP_SUITE=1; shift ;;
    --out) OUT=$2; shift 2 ;;
    --levers) MODE=levers; shift ;;
    --clean) MODE=clean; shift ;;
    --purge) MODE=purge; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

mkdir -p "$SCRATCH"

log() { echo "[server-memory] $*" >&2; }

clean() {
  docker rm -f $WEB >/dev/null 2>&1
  $COMPOSE down -v >/dev/null 2>&1
}

if [ "$MODE" = clean ] || [ "$MODE" = purge ]; then
  clean
  # --purge also removes the images this script tagged (gzmem/web:*).
  [ "$MODE" = purge ] && docker images --format '{{.Repository}}:{{.Tag}}' | grep '^gzmem/web:' | xargs docker rmi 2>/dev/null
  exit 0
fi

# ---- sampling ---------------------------------------------------------------

# kB value of a field from a /proc status text on stdin-less args: $1 = text, $2 = field
field() { echo "$1" | awk -v k="$2:" '$1==k {print $2}'; }
mb() { awk -v v="${1:-0}" 'BEGIN{printf "%.1f", v/1024}'; }
bytes_mb() { awk -v v="${1:-0}" 'BEGIN{printf "%.1f", v/1048576}'; }

# One docker exec reads everything, so the numbers are from the same instant.
snapshot() {
  docker exec $WEB sh -c '
    p=1
    for d in /proc/[0-9]*; do
      [ "$(cat $d/comm 2>/dev/null)" = web ] && { p=${d#/proc/}; break; }
    done
    grep -E "^(VmRSS|RssAnon|RssFile|VmHWM):" /proc/$p/status
    grep -E "^MemAvailable:" /proc/meminfo
    echo "cgcur: $(cat /sys/fs/cgroup/memory.current 2>/dev/null)"
    echo "cgpeak: $(cat /sys/fs/cgroup/memory.peak 2>/dev/null)"
  ' 2>/dev/null
}

# row PHASE: prints one table row from a fresh snapshot.
row() {
  s=$(snapshot)
  if [ -z "$s" ]; then
    echo "| $LABEL | $1 | (container gone) | | | | | |"
    return
  fi
  rss=$(field "$s" VmRSS); anon=$(field "$s" RssAnon); file=$(field "$s" RssFile)
  hwm=$(field "$s" VmHWM); avail=$(field "$s" MemAvailable)
  cgcur=$(field "$s" cgcur); cgpeak=$(field "$s" cgpeak)
  echo "| $LABEL | $1 | $(mb "$rss") | $(mb "$anon") | $(mb "$file") | $(mb "$hwm") | $(bytes_mb "$cgcur") | $(bytes_mb "$cgpeak") | $(mb "$avail") |"
}

record() { r=$(row "$1"); echo "$r" | tee -a "$RUN_ROWS"; }

# ---- stack ------------------------------------------------------------------

psql_app() { docker exec -i gzmem-postgres psql -qtA -U app -d app "$@"; }

start_stack() {
  clean
  $COMPOSE up --no-start >/dev/null 2>&1
  docker cp "$ROOT/garage.toml" gzmem-garage:/etc/garage.toml || return 1
  $COMPOSE up -d --wait >/dev/null 2>&1 || { log "compose up failed"; return 1; }
  g="docker exec gzmem-garage /garage"
  node_id=$($g node id -q 2>/dev/null | cut -d@ -f1)
  $g layout assign -z dc1 -c 1G "$node_id" >/dev/null 2>&1
  $g layout apply --version 1 >/dev/null 2>&1
  $g key import gazebo-local-dev-key gazebo-local-dev-secret-access-key-0000000000000000 --yes -n gazebo >/dev/null 2>&1
  $g bucket create gazebo-cards >/dev/null 2>&1
  $g bucket allow --read --write gazebo-cards --key gazebo-local-dev-key >/dev/null 2>&1
  $g bucket website --allow gazebo-cards >/dev/null 2>&1
}

start_web() {
  docker rm -f $WEB >/dev/null 2>&1
  # --memory-swap equal to --memory: no swap, so a leak shows as an OOM kill
  # rather than being hidden by paging.
  # --restart on-failure: an OOM kill restarts the container (as a Fly machine
  # reboots), so the suite carries on and the restart count is recorded.
  docker run -d --name $WEB --network $NET --memory "$MEM" --memory-swap "$MEM" \
    --restart on-failure:50 \
    -p "$WEB_PORT:8080" \
    -e DATABASE_URL=postgres://app:app@postgres:5432/app \
    -e S3_BUCKET=gazebo-cards -e S3_ENDPOINT=http://garage:3900 \
    -e S3_ACCESS_KEY=gazebo-local-dev-key \
    -e S3_SECRET_KEY=gazebo-local-dev-secret-access-key-0000000000000000 \
    -e S3_PUBLIC_URL=http://gazebo-cards.web.garage.localhost:$GZMEM_S3WEB_PORT \
    -e S3_PATH_STYLE=true -e S3_REGION=garage -e RUST_LOG=info \
    $EXTRA_ENV "$IMAGE" >/dev/null || return 1
  i=0
  while [ $i -lt 60 ]; do
    curl -sf --max-time 3 "$BASE_URL/health" >/dev/null 2>&1 && return 0
    sleep 1; i=$((i + 1))
  done
  log "web never became healthy"; docker logs --tail 30 $WEB >&2
  return 1
}

# ---- traffic ----------------------------------------------------------------

SIGNUP_PATH=
discover_signup_path() {
  SIGNUP_PATH=$(docker run --rm --entrypoint sh "$IMAGE" -c \
    "grep -a -o '/api/sign_up_via_invite[0-9]*' /app/web | head -1")
}

mint_invite() { # email
  tok=$(python3 -c 'import secrets;print(secrets.token_hex(32))')
  psql_app -c "INSERT INTO invites (token,email,invited_by,expires_at) SELECT '$tok','$1',id,now()+interval '7 days' FROM users WHERE email='$LOGIN_EMAIL'" >/dev/null
  echo "$tok"
}

signup() { # token name email-for-log
  curl -s -o /dev/null -w '%{http_code}' --max-time 60 -X POST "$BASE_URL$SIGNUP_PATH" \
    --data-urlencode "token=$1" --data-urlencode "name=$2" \
    --data-urlencode "password=$PASSWORD" --data-urlencode "confirm_password=$PASSWORD"
}

login() { # cookiejar
  curl -s -o /dev/null -w '%{http_code}' --max-time 60 -c "$1" -X POST "$BASE_URL/api/importer/login" \
    --data-urlencode "email=$LOGIN_EMAIL" --data-urlencode "password=$PASSWORD"
}

# Creates the one standing account through the real signup path. Signup is
# invite-only, so a throwaway inviter row is inserted by SQL (the suite does
# the same) and removed again afterwards: the 4-user cap leaves room for the
# 2 concurrent signups of each burst.
seed_login_user() {
  psql_app -c "INSERT INTO users (email,name) VALUES ('mem-inviter@example.com','Mem Inviter')" >/dev/null
  tok=$(python3 -c 'import secrets;print(secrets.token_hex(32))')
  psql_app -c "INSERT INTO invites (token,email,invited_by,expires_at) SELECT '$tok','$LOGIN_EMAIL',id,now()+interval '7 days' FROM users WHERE email='mem-inviter@example.com'" >/dev/null
  code=$(signup "$tok" "Mem Login")
  psql_app -c "DELETE FROM invites WHERE invited_by IN (SELECT id FROM users WHERE email='mem-inviter@example.com'); DELETE FROM users WHERE email='mem-inviter@example.com'" >/dev/null
  log "standing account signup: HTTP $code"
}

# Burst of 4 concurrent requests: 2 signups (new accounts, each Argon2) and
# 2 logins. The 4-user cap means the 2 new accounts are deleted afterwards.
burst() {
  n=$1
  t1=$(mint_invite "mem-s$n-a@example.com"); t2=$(mint_invite "mem-s$n-b@example.com")
  signup "$t1" "S $n a" >"$SCRATCH/b1" &
  signup "$t2" "S $n b" >"$SCRATCH/b2" &
  login "$SCRATCH/jar-b3" >"$SCRATCH/b3" &
  login "$SCRATCH/jar-b4" >"$SCRATCH/b4" &
  wait
  made=$(psql_app -c "SELECT count(*) FROM users WHERE email LIKE 'mem-s%@example.com'")
  BURST_CODES="$(cat "$SCRATCH/b1") $(cat "$SCRATCH/b2") $(cat "$SCRATCH/b3") $(cat "$SCRATCH/b4"), $made/2 accounts made"
  psql_app -c "DELETE FROM sessions WHERE user_id IN (SELECT id FROM users WHERE email LIKE 'mem-s%@example.com'); DELETE FROM invites WHERE email LIKE 'mem-s%@example.com'; DELETE FROM users WHERE email LIKE 'mem-s%@example.com'" >/dev/null
}

make_png() {
  python3 - "$1" <<'PY'
import os, struct, sys, zlib
w, h = 1200, 800
raw = b"".join(b"\x00" + os.urandom(w * 3) for _ in range(h))
def chunk(t, d):
    b = t + d
    return struct.pack(">I", len(d)) + b + struct.pack(">I", zlib.crc32(b) & 0xffffffff)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) \
    + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
PY
}

upload_one() {
  login "$SCRATCH/jar-up" >/dev/null
  curl -s -o /dev/null -w '%{http_code}' --max-time 120 -b "$SCRATCH/jar-up" -X POST "$BASE_URL/cards/new" \
    -F "target_text=memword-$RANDOM$RANDOM" -F "source_text=memory" \
    -F "image=@$SCRATCH/card.png;type=image/png"
}

# ---- suite ------------------------------------------------------------------

run_suite() {
  # Wipe the accounts this script made, so the suite starts as CI does and the
  # 4-user cap has room. The web process is NOT restarted: its memory carries on.
  psql_app -c "TRUNCATE users CASCADE" >/dev/null
  rm -f "$SCRATCH/suite-samples"
  ( while :; do
      s=$(snapshot)
      [ -n "$s" ] && [ -n "$(field "$s" VmRSS)" ] && echo "$(field "$s" VmRSS) $(field "$s" MemAvailable) $(field "$s" cgcur)" >>"$SCRATCH/suite-samples"
      sleep 2
    done ) &
  SAMPLER=$!
  ( cd "$ROOT/e2e" && [ -d node_modules ] || { npm ci >/dev/null 2>&1 && npx playwright install chromium >/dev/null 2>&1; }
    CI=1 BASE_URL=$BASE_URL DATABASE_URL=$DB_HOST_URL \
      S3_BUCKET=gazebo-cards S3_ENDPOINT=http://127.0.0.1:$GZMEM_S3_PORT \
      S3_ACCESS_KEY=gazebo-local-dev-key \
      S3_SECRET_KEY=gazebo-local-dev-secret-access-key-0000000000000000 \
      S3_PUBLIC_URL=http://gazebo-cards.web.garage.localhost:$GZMEM_S3WEB_PORT \
      S3_PATH_STYLE=true S3_REGION=garage \
      npx playwright test --workers="$SUITE_WORKERS" --reporter=line >"$SCRATCH/suite-$LABEL.log" 2>&1 ) &
  SUITE=$!
  ( sleep "$SUITE_TIMEOUT"; kill -TERM $SUITE 2>/dev/null; pkill -TERM -P $SUITE 2>/dev/null ) &
  WATCH=$!
  wait $SUITE; SUITE_RC=$?
  kill $WATCH 2>/dev/null; kill $SAMPLER 2>/dev/null; wait 2>/dev/null
  SUITE_SUMMARY=$(grep -E "^\s+[0-9]+ (passed|failed|flaky|skipped|did not run)" "$SCRATCH/suite-$LABEL.log" | tr -s ' ' | tr '\n' ';')
  [ -n "$SUITE_SUMMARY" ] || SUITE_SUMMARY="no summary (rc=$SUITE_RC; killed by timeout or crashed): $(tail -c 300 "$SCRATCH/suite-$LABEL.log" | tr '\n' ' ')"
}

# ---- one run ----------------------------------------------------------------

run_one() {
  RUN_ROWS="$SCRATCH/rows-$LABEL"; : >"$RUN_ROWS"
  start_stack || return 1
  start_web || return 1
  discover_signup_path
  [ -n "$SIGNUP_PATH" ] || { log "could not find the signup server-fn path"; return 1; }
  seed_login_user
  record "booted (health ok)"
  sleep "$IDLE_WAIT"
  record "idle ${IDLE_WAIT}s after boot"

  burst 0; first_codes=$BURST_CODES
  record "after burst of 4 (HTTP: $first_codes)"

  [ -f "$SCRATCH/card.png" ] || make_png "$SCRATCH/card.png"
  up=$(upload_one)
  record "after 1 image upload + thumbnail (HTTP $up)"

  i=1
  while [ $i -le "$BURSTS" ]; do burst $i; i=$((i + 1)); done
  record "after $BURSTS more bursts (last HTTP: $BURST_CODES)"

  if [ "$SKIP_SUITE" = 0 ]; then
    run_suite
    record "after e2e suite, $SUITE_WORKERS workers"
    if [ -s "$SCRATCH/suite-samples" ]; then
      sort -n "$SCRATCH/suite-samples" | tail -1 | awk -v l="$LABEL" '{printf "| %s | suite: highest VmRSS sampled (every 2s) | %.1f | | | | %.1f | | %.1f |\n", l, $1/1024, $3/1048576, $2/1024}' | tee -a "$RUN_ROWS"
      sort -k2 -n "$SCRATCH/suite-samples" | head -1 | awk -v l="$LABEL" '{printf "| %s | suite: lowest VM MemAvailable sampled | %.1f | | | | %.1f | | %.1f |\n", l, $1/1024, $3/1048576, $2/1024}' | tee -a "$RUN_ROWS"
    fi
  fi
  oom=$(docker inspect -f '{{.State.OOMKilled}} restarts={{.RestartCount}} running={{.State.Running}} exit={{.State.ExitCode}}' $WEB 2>/dev/null)
  {
    echo "| $LABEL | container state at the end | OOMKilled/restarts/running/exit: $oom | | | | | | |"
    [ "$SKIP_SUITE" = 0 ] && echo "| $LABEL | e2e suite result | ${SUITE_SUMMARY} | | | | | | |"
  } | tee -a "$RUN_ROWS"
  cat "$RUN_ROWS" >>"$OUT.rows"
}

header() {
  echo "| label | phase | VmRSS MB | RssAnon MB | RssFile MB | VmHWM MB | cgroup now MB | cgroup peak MB | MemAvailable MB (VM) |"
  echo "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"
}

build_base() {
  if ! docker image inspect gzmem/web:base >/dev/null 2>&1; then
    log "building gzmem/web:base from $ROOT/Dockerfile (first build is slow)"
    docker build -t gzmem/web:base "$ROOT" >&2 || exit 1
  fi
}

finish() {
  { header; cat "$OUT.rows"; } >"$OUT"
  rm -f "$OUT.rows"
  cat "$OUT"
}

: >"$OUT.rows"
if [ "$MODE" = levers ]; then
  build_base
  IMAGE=gzmem/web:base
  EXTRA_ENV=; SUITE_WORKERS=2; LABEL=a-baseline;         run_one
  EXTRA_ENV="-e MALLOC_ARENA_MAX=2"; LABEL=b-arena2;     run_one
  EXTRA_ENV="-e MALLOC_MMAP_THRESHOLD_=131072"; LABEL=c-mmap128k; run_one
  EXTRA_ENV="-e MALLOC_TRIM_THRESHOLD_=131072 -e MALLOC_ARENA_MAX=2"; LABEL=d-trim128k-arena2; run_one
  EXTRA_ENV="-e TOKIO_WORKER_THREADS=2"; LABEL=e-tokio2; run_one
  EXTRA_ENV=; SUITE_WORKERS=1; LABEL=f-one-worker;       run_one
  clean
  finish
else
  [ -n "$IMAGE" ] || { build_base; IMAGE=gzmem/web:base; }
  run_one
  clean
  finish
fi
