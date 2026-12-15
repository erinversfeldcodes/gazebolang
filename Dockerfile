# --- Editor builder ---------------------------------------------------------
# wiki-editor.js/.css are gitignored build output (see .gitignore), built
# fresh here the same way CI's own e2e job does — without this stage,
# crates/web/public never gets populated, cargo-leptos below has nothing
# to copy into the site root, and the deployed app silently ships a wiki
# editor that can never mount.
FROM node:24-bookworm-slim AS editor-builder
WORKDIR /app/editor
COPY editor/package.json editor/package-lock.json ./
RUN npm ci
COPY editor/ .
RUN npm run build

# --- Builder ---------------------------------------------------------------
# Pinned to the same Debian release as the runtime stage below: the plain
# `rust:1` tag floats to whatever Debian release is currently latest (it
# recently moved to trixie), so a binary built there can need a newer glibc
# than debian:bookworm-slim ships, crash-looping the container on every boot.
FROM rust:1-bookworm AS builder

# Toolchain/tool install is its own layer so it stays cached across deploys —
# it doesn't change anywhere near as often as the app source below does.
# mold matches .cargo/config.toml's linker override for Linux targets, which
# this image doesn't otherwise provide.
RUN apt-get update \
    && apt-get install -y --no-install-recommends mold \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add wasm32-unknown-unknown \
    && cargo install cargo-leptos --locked

WORKDIR /app
COPY . .
COPY --from=editor-builder /app/crates/web/public /app/crates/web/public
# --precompress also disables cargo-leptos's default parallel front/server
# build, which otherwise interleaves output badly enough to obscure real
# build errors.
RUN RUST_BACKTRACE=full cargo leptos build --release --precompress

# --- Runtime -----------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home app

WORKDIR /app
COPY --from=builder /app/target/release/web /app/web
COPY --from=builder /app/target/site /app/site

ENV LEPTOS_SITE_ROOT=/app/site
ENV LEPTOS_SITE_ADDR=0.0.0.0:8080

# glibc raises its mmap threshold to the size of every large block it frees, up to 32 MiB. Each
# Argon2 hash (login, signup) allocates about 19 MiB, so after the first, the next ones come from
# the heap and are not returned: the server grew about 30 MB per burst of four auth requests and
# the end-to-end suite peaked at 412 MB, OOM-killing a 512 MB machine. A fixed threshold keeps big
# blocks in their own mappings, returned at once. Measured in the runtime image at 512 MB with
# scripts/server-memory.sh: suite peak 412.7 MB and an OOM kill with the default, 46.4 MB and none
# with this (ticket #108; #104).
ENV MALLOC_MMAP_THRESHOLD_=131072

USER app
EXPOSE 8080
CMD ["/app/web"]
