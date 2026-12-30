#!/bin/sh
# Files of three types on the desktop, and programs that open them named as XP's, for the menus of
# each type (tools/scenes/desktop-types).
#
#   types-test.sh          make a.txt, b.bmp and c.wav, and the programs
#   types-test.sh undo     delete them
#
# Run it in the test VM's session: dev/vm/ctl run sh /mnt/winxp/dev/vm/types-test.sh
# The programs only write what they were asked to open to /tmp/types-test.log.
set -eu

apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
desktop="$HOME/Desktop"
log=/tmp/types-test.log
# What GIO finds a type's programs in, update-desktop-database's; the first is the default.
cache="$apps/mimeinfo.cache"

if [ "${1:-}" = undo ]; then
  rm -f "$desktop/a.txt" "$desktop/b.bmp" "$desktop/c.wav" "$apps"/types-test-*.desktop "$cache" "$log"
  exit
fi

app() { # ID NAME ICON CATEGORIES
  cat > "$apps/types-test-$1.desktop" <<END
[Desktop Entry]
Type=Application
Name=$2
Icon=$3
Categories=$4
Exec=sh /mnt/winxp/dev/vm/types-test-open.sh $1 %f
END
}

mkdir -p "$apps"
app notepad Notepad accessories-text-editor 'Utility;TextEditor;'
app wordpad WordPad application-msword 'Office;WordProcessor;'
app viewer 'Windows Picture and Fax Viewer' image-bmp 'Graphics;Viewer;'
app paint Paint image-x-generic 'Graphics;2DGraphics;'
app player 'Windows Media Player' audio-x-generic 'AudioVideo;Player;'
cat > "$cache" <<END
[MIME Cache]
text/plain=types-test-notepad.desktop;types-test-wordpad.desktop;
image/bmp=types-test-viewer.desktop;types-test-paint.desktop;
audio/x-wav=types-test-player.desktop;
audio/vnd.wave=types-test-player.desktop;
END

echo hello > "$desktop/a.txt"
printf 'BM' > "$desktop/b.bmp"
printf 'RIFF\0\0\0\0WAVE' > "$desktop/c.wav"
