#!/usr/bin/env bash
# Build and lint the shell inside an Arch Linux container, the target distro, without
# installing GTK4 dev packages on the host. Usage: dev/check.sh [cargo subcommand...]
set -euo pipefail
cd "$(dirname "$0")/.."

IMAGE=winxp-wayland-check
docker build -q -t "$IMAGE" - >/dev/null <<'DOCKERFILE'
FROM archlinux:latest
RUN pacman -Syu --noconfirm --needed rust gtk4 gtk4-layer-shell pkgconf gcc && pacman -Scc --noconfirm
DOCKERFILE

docker run --rm \
  -v "$PWD:/src" -w /src \
  -v winxp-wayland-cargo:/root/.cargo/registry \
  -e CARGO_TARGET_DIR=/src/target/arch \
  "$IMAGE" sh -c "${*:-cargo clippy --all-targets -- -D warnings}"
