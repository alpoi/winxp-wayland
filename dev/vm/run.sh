#!/usr/bin/env bash
# Boot the Arch test VM with KVM. The repo is shared into the guest over 9p (mount tag "winxp").
#   dev/vm/run.sh             boot the installed disk
#   dev/vm/run.sh --install   boot the Arch ISO to install
# Env: VM_MEM (default 4G), VM_CPUS (4), VM_GL=1 for virtio-gpu 3D (may not work under WSLg)
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
IMAGES="$HERE/images"

[[ -r /dev/kvm && -w /dev/kvm ]] || {
  echo "No access to /dev/kvm. Run: sudo usermod -aG kvm \$USER, then restart WSL (wsl --shutdown)"; exit 1; }

args=(
  -name winxp-wayland-test
  -enable-kvm -machine q35 -cpu host
  -smp "${VM_CPUS:-4}" -m "${VM_MEM:-4G}"
  -drive "file=$IMAGES/arch.qcow2,if=virtio,format=qcow2"
  -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2222-:22
  -virtfs "local,path=$REPO,mount_tag=winxp,security_model=mapped-xattr,id=winxp"
  -device qemu-xhci -device usb-tablet
)

if [[ "${VM_GL:-0}" == 1 ]]; then
  args+=(-device virtio-vga-gl -display gtk,gl=on)
else
  args+=(-device virtio-vga -display gtk)
fi

# Audio: under WSLg, route guest sound to Windows through WSLg's PulseAudio server.
if [[ -S /mnt/wslg/PulseServer ]]; then
  args+=(-audiodev pa,id=snd,server=unix:/mnt/wslg/PulseServer)
else
  args+=(-audiodev pa,id=snd)
fi
args+=(-device intel-hda -device hda-duplex,audiodev=snd)

if [[ "${1:-}" == --install ]]; then
  args+=(-cdrom "$IMAGES/archlinux-x86_64.iso" -boot d)
fi

exec qemu-system-x86_64 "${args[@]}"
