#!/usr/bin/env bash
# Run the session nested inside your current Wayland session (works under WSLg).
# Run it inside `nix develop`, which provides labwc, swaybg and the GTK4 build inputs.
set -euo pipefail
cd "$(dirname "$0")/.."

make stage
STAGE="$PWD/build/stage/usr"

export PATH="$STAGE/bin:$PATH"
# Original XP assets straight from tools/extract-assets' output, if extracted.
export WINXP_ASSETS="${WINXP_ASSETS:-$PWD/extracted/share}"
# Nested wlroots can't always use GL under WSLg; set WLR_RENDERER=pixman if it fails.
export WLR_RENDERER="${WLR_RENDERER:-auto}"

exec winxp-session "$@"
