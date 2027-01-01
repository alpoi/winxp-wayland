#!/bin/sh
# Mount discs in the test VM that are named as the XP VM's drives, for My Computer's scenes, or
# unmount them: run in the VM, as `sh /mnt/winxp/dev/vm/drives-test.sh [undo]`. Each is the start
# of XP's own disc, with another label. The floppy is a disc too: the VM has no such drive.
set -eu

at=/run/media/$USER
if [ "${1:-}" = undo ]; then
  for name in a d e; do
    if mountpoint -q "$at/$name"; then sudo umount "$at/$name"; fi
  done
  sudo rmdir "$at/a" "$at/d" "$at/e" "$at"
  rm -f /tmp/disc-?.iso
  exit
fi

# Write a label, padded with spaces to its 32 bytes, in the descriptor at sector $3.
label() {
  printf "$1" | dd of="$2" bs=1 seek=$(($3 * 2048 + 40)) conv=notrunc status=none
}

disc() {
  iso=/tmp/disc-$1.iso
  head -c 4M /mnt/winxp/extracted/*.iso > "$iso"
  label "$(printf '%-32s' "$2")" "$iso" 16
  # Its Joliet one, if it has one, is in 16-bit characters.
  for sector in 17 18; do
    if [ "$(dd if="$iso" bs=1 skip=$((sector * 2048)) count=1 status=none | od -An -tu1 | tr -d ' ')" = 2 ]; then
      label "$(printf '%-16s' "$2" | sed 's/./\\000&/g')" "$iso" "$sector"
    fi
  done
  sudo mkdir -p "$at/$1"
  sudo mount -o loop,ro "$iso" "$at/$1"
}

disc a "3 Floppy (A:)"
disc d "XPPROBE (D:)"
disc e "GRTMPVOL_EN (E:)"
