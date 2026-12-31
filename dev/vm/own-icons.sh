#!/bin/sh
# In the test VM: show My Documents and My Computer on the desktop, or with "undo" don't, as the
# scenes do in XP's registry (HideDesktopIcons). XP shows neither by default, nor do we.
set -e
shown="${XDG_STATE_HOME:-$HOME/.local/state}/winxp-wayland/desktop-own-icons"
if [ "${1:-}" = undo ]; then
  rm -f "$shown"
else
  mkdir -p "$(dirname "$shown")"
  printf '/My Documents\n/My Computer\n' > "$shown"
fi
# The desktop reads its icons again when its folder changes.
mkdir -p "$HOME/Desktop"
touch "$HOME/Desktop/.own-icons"
rm "$HOME/Desktop/.own-icons"
