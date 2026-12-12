#!/usr/bin/env bash
# Run the session nested inside your current Wayland session (works under WSLg).
# Needs labwc, swaybg and the GTK4 + gtk4-layer-shell dev packages on the host.
set -euo pipefail
cd "$(dirname "$0")/.."

make stage
STAGE="$PWD/build/stage/usr"

export PATH="$STAGE/bin:$PATH"
export XDG_DATA_DIRS="$STAGE/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export WINXP_SHARE="$STAGE/share/winxp"
# fontconfig only searches system and home font folders; add the staged ones (extracted XP fonts).
cat > build/stage/fonts.conf <<EOF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>
  <dir>$STAGE/share/fonts</dir>
  <cachedir>$PWD/build/fontconfig-cache</cachedir>
</fontconfig>
EOF
export FONTCONFIG_FILE="$PWD/build/stage/fonts.conf"
# Nested wlroots can't always use GL under WSLg; fall back to software rendering if it fails.
export WLR_RENDERER="${WLR_RENDERER:-auto}"

exec labwc --config-dir "$STAGE/share/winxp/labwc" "$@"
