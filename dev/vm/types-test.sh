#!/bin/sh
# Files of three types on the desktop, and programs that open them named as XP's, for the menus of
# each type (tools/scenes/desktop-types).
#
#   types-test.sh          make a.txt, b.bmp and c.wav, and the programs
#   types-test.sh unknown  and d.xyz and e.dll, which no program opens, with XP's programs alone
#                          in Open With (tools/scenes/open-with-files)
#   types-test.sh undo     delete them all, and what was chosen in Open With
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
  rm -f "$desktop/a.txt" "$desktop/b.bmp" "$desktop/c.wav" "$desktop/d.xyz" "$desktop/e.dll" \
    "$apps"/types-test-*.desktop "$apps"/thunar*.desktop "$cache" "$log" \
    "${XDG_CONFIG_HOME:-$HOME/.config}/mimeapps.list"
  mime="${XDG_DATA_HOME:-$HOME/.local/share}/mime"
  if [ -e "$mime/packages/winxp-extension-xyz.xml" ]; then
    rm "$mime/packages/winxp-extension-xyz.xml"
    update-mime-database "$mime"
  fi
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
# One blue pixel, for the Photo Printing Wizard.
printf 'BM\072\0\0\0\0\0\0\0\066\0\0\0\050\0\0\0\001\0\0\0\001\0\0\0\001\0\030\0' > "$desktop/b.bmp"
head -c 24 /dev/zero >> "$desktop/b.bmp"
printf '\300\100\0\0' >> "$desktop/b.bmp"
printf 'RIFF\0\0\0\0WAVE' > "$desktop/c.wav"

if [ "${1:-}" = unknown ]; then
  app ie 'Internet Explorer' text-html 'Network;WebBrowser;'
  for hidden in thunar thunar-bulk-rename; do
    printf '[Desktop Entry]\nType=Application\nName=Thunar\nExec=thunar\nNoDisplay=true\n' > "$apps/$hidden.desktop"
  done
  printf '\0\1\2' > "$desktop/d.xyz"
  printf 'MZ' > "$desktop/e.dll"
fi
