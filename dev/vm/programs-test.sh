#!/bin/sh
# Six programs named as XP's most used, and used as much, for the Start menu (tools/scenes/
# start-menu-pinned*).
#
#   programs-test.sh       make them
#   programs-test.sh pins  and nine programs' shortcuts, all pinned: more than fit at 800x600
#   programs-test.sh undo  delete them all, and put back what was used and pinned
#
# Run it in the test VM's session: dev/vm/ctl run sh /mnt/winxp/dev/vm/programs-test.sh
set -eu

apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
state="${XDG_STATE_HOME:-$HOME/.local/state}/winxp-wayland"

restore() { # FILE
  if [ -e "$state/$1.kept" ]; then
    rm -rf "${state:?}/$1"
    mv "$state/$1.kept" "$state/$1"
  fi
}

if [ "${1:-}" = undo ]; then
  rm -f "$apps"/programs-test-*.desktop
  restore programs
  restore pinned
  exit
fi

entry() { # FILE NAME
  printf '[Desktop Entry]\nType=Application\nName=%s\nExec=foot -T "%s"\n' "$2" "$2" > "$1"
}

mkdir -p "$apps" "$state/pinned"
touch "$state/programs"
if [ ! -e "$state/programs.kept" ]; then
  mv "$state/programs" "$state/programs.kept"
  mv "$state/pinned" "$state/pinned.kept"
fi
mkdir -p "$state/pinned"
n=9
for name in 'Command Prompt' Calculator 'Windows Messenger' Paint MSN 'Windows Media Player'; do
  entry "$apps/programs-test-$n.desktop" "$name"
  echo "$n programs-test-$n.desktop"
  n=$((n - 1))
done > "$state/programs"
if [ "${1:-}" = pins ]; then
  for n in 1 2 3 4 5 6 7 8 9; do
    entry "$state/pinned/$n.desktop" "$n"
  done
fi
