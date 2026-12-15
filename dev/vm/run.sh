#!/usr/bin/env bash
# Build the NixOS test VM from the working tree (nix/vm.nix) and boot it into the session.
#
#   dev/vm/run.sh            build and boot; keeps the VM's disk (home folder, logs) between boots
#   dev/vm/run.sh --fresh    delete the VM's disk first
#
# The repo is shared into the guest at /mnt/winxp and extracted/share at
# /var/lib/winxp-wayland/assets, both read-only. The guest's serial console goes to the terminal.
# Memory, CPUs and disk size are set in nix/vm.nix.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
IMAGES="$HERE/images"

case "${1:-}" in
  "") ;;
  --fresh) rm -f "$IMAGES/winxp-test.qcow2" ;;
  -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) echo "unknown option: $1"; exit 1 ;;
esac

command -v nix >/dev/null || { echo "needs Nix: see dev/vm/README.md"; exit 1; }
if [[ ! -r /dev/kvm || ! -w /dev/kvm ]]; then
  echo "No access to /dev/kvm. Run: sudo usermod -aG kvm \$USER, then restart WSL (wsl --shutdown)"
  exit 1
fi

mkdir -p "$IMAGES" "$REPO/extracted/share"
# SSH key just for this VM, so your own keys never leave the host. The guest reads the public
# half from the shared repo at boot.
[[ -f "$IMAGES/id_ed25519" ]] || ssh-keygen -q -t ed25519 -N '' -C winxp-test -f "$IMAGES/id_ed25519"

nix build "$REPO#nixosConfigurations.vm.config.system.build.vm" -o "$IMAGES/result"

export WINXP_REPO="$REPO"
export NIX_DISK_IMAGE="$IMAGES/winxp-test.qcow2"
export QEMU_OPTS="${QEMU_OPTS:-}"
# Audio: under WSLg, route guest sound to Windows through WSLg's PulseAudio server.
if [[ -S /mnt/wslg/PulseServer ]]; then
  QEMU_OPTS+=" -audiodev pa,id=snd,server=unix:/mnt/wslg/PulseServer"
else
  QEMU_OPTS+=" -audiodev pa,id=snd"
fi
QEMU_OPTS+=" -device intel-hda -device hda-duplex,audiodev=snd"

exec "$IMAGES/result/bin/run-winxp-test-vm"
