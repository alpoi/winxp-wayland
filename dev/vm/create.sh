#!/usr/bin/env bash
# Download the current Arch ISO (checksum-verified) and create an empty VM disk.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p images

MIRROR="${ARCH_MIRROR:-https://geo.mirror.pkgbuild.com/iso/latest}"
ISO=archlinux-x86_64.iso

if [[ ! -f images/$ISO ]]; then
  curl -fL --progress-bar -o "images/$ISO.part" "$MIRROR/$ISO"
  curl -fsSL -o images/sha256sums.txt "$MIRROR/sha256sums.txt"
  (cd images && mv "$ISO.part" "$ISO" && grep " $ISO\$" sha256sums.txt | sha256sum -c -) \
    || { rm -f "images/$ISO"; echo "checksum mismatch"; exit 1; }
fi

[[ -f images/arch.qcow2 ]] || qemu-img create -f qcow2 images/arch.qcow2 "${DISK_SIZE:-40G}"
echo "Ready. Install with: dev/vm/run.sh --install"
