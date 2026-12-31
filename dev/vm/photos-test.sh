#!/bin/sh
# Two pictures on the desktop and a printer, for the Photo Printing Wizard (tools/scenes/photo*).
#
#   photos-test.sh        make d.bmp, 160x120, and e.bmp, 120x160, blue above yellow, byte for byte
#                         what the scene `photo-files` has debug.exe write in XP; and the printer,
#                         with the paper and margins of XP's HP Color LaserJet 4500
#   photos-test.sh undo   delete them all
#
# Run it in the test VM's session: dev/vm/ctl run sh /mnt/winxp/dev/vm/photos-test.sh
# The printer prints to /dev/null.
set -eu

desktop="$HOME/Desktop"
printer=Photo_Printer

if [ "${1:-}" = undo ]; then
  rm -f "$desktop/d.bmp" "$desktop/e.bmp"
  sudo lpadmin -x "$printer"
  exit
fi

picture() { # NAME SIZE WIDTH HEIGHT HALF: the header's bytes in octal, and each half's
  {
    printf "BM$2\\0\\0\\0\\0\\076\\0\\0\\0\\050\\0\\0\\0$3\\0\\0\\0$4\\0\\0\\0\\001\\0\\001\\0"
    head -c 24 /dev/zero
    printf '\300\100\0\0\0\300\377\0'
    head -c "$5" /dev/zero | tr '\0' '\377'
    head -c "$5" /dev/zero
  } > "$desktop/$1"
}

picture d.bmp '\236\011\0\0' '\240' '\170' 1200
picture e.bmp '\076\012\0\0' '\170' '\240' 1280
sudo lpadmin -p "$printer" -D 'Photo Printer' -E -v file:///dev/null -m drv:///sample.drv/laserjet.ppd
sudo sed 's|^\(\*ImageableArea Letter.*: \).*|\1"18.00 12.00 594.00 780.00"|' "/etc/cups/ppd/$printer.ppd" > /tmp/photo-printer.ppd
sudo lpadmin -p "$printer" -P /tmp/photo-printer.ppd
sudo lpadmin -d "$printer"
