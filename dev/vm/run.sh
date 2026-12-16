#!/usr/bin/env bash
# Build the NixOS test VM from the working tree (nix/vm.nix) and boot it into the session.
#
#   dev/vm/run.sh              build and boot in a window; keeps the VM's disk between boots
#   dev/vm/run.sh --fresh      delete the VM's disk (home folder, logs) first
#   dev/vm/run.sh --headless   no window; drive and see it with dev/vm/ctl
#
# The repo is shared into the guest at /mnt/winxp and extracted/share at
# /var/lib/winxp-wayland/assets, both read-only. If build/stage exists (dev/vm/ctl reload), the
# guest runs that build instead of the packaged one. dev/vm/ctl controls the VM through a QMP
# socket, images/winxp-test.qmp. The guest's console output goes to images/console.log.
# Memory, CPUs, disk size and screen size are set in nix/vm.nix.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
IMAGES="$HERE/images"

headless=0
for arg in "$@"; do
  case "$arg" in
    --fresh) rm -f "$IMAGES/winxp-test.qcow2" ;;
    --headless) headless=1 ;;
    -h|--help) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown option: $arg"; exit 1 ;;
  esac
done

command -v nix >/dev/null || { echo "needs Nix: see dev/vm/README.md"; exit 1; }
if [[ ! -r /dev/kvm || ! -w /dev/kvm ]]; then
  echo "No access to /dev/kvm. Run: sudo usermod -aG kvm \$USER, then restart WSL (wsl --shutdown)"
  exit 1
fi
if pgrep -f -- "file=$IMAGES/winxp-test.qcow2" >/dev/null; then
  echo "The VM is already running. Close its window, or run dev/vm/ctl poweroff."; exit 0
fi

mkdir -p "$IMAGES" "$REPO/extracted/share"
# SSH key just for this VM, so your own keys never leave the host. The guest reads the public
# half from the shared repo at boot.
[[ -f "$IMAGES/id_ed25519" ]] || ssh-keygen -q -t ed25519 -N '' -C winxp-test -f "$IMAGES/id_ed25519"

nix build "$REPO#nixosConfigurations.vm.config.system.build.vm" -o "$IMAGES/result"

export WINXP_REPO="$REPO"
export NIX_DISK_IMAGE="$IMAGES/winxp-test.qcow2"
rm -f "$IMAGES/winxp-test.qmp"
QEMU_OPTS="${QEMU_OPTS:-} -qmp unix:$IMAGES/winxp-test.qmp,server=on,wait=off"
if [[ $headless == 1 ]]; then
  QEMU_OPTS+=" -display none"
else
  # No scaling, as in dev/vm/xp.sh, so both windows show the guests' pixels 1:1
  QEMU_OPTS+=" -display gtk,zoom-to-fit=off"
fi
# Audio: under WSLg, route guest sound to Windows through WSLg's PulseAudio server.
if [[ -S /mnt/wslg/PulseServer ]]; then
  QEMU_OPTS+=" -audiodev pa,id=snd,server=unix:/mnt/wslg/PulseServer"
else
  QEMU_OPTS+=" -audiodev pa,id=snd"
fi
# Output only: a duplex codec keeps a capture stream open on WSLg's RDP microphone, which
# overruns and stalls WSLg's whole PulseAudio server, so playback crawls in bursts.
QEMU_OPTS+=" -device intel-hda -device hda-output,audiodev=snd"
export QEMU_OPTS

"$IMAGES/result/bin/run-winxp-test-vm" 2>&1 | tee "$IMAGES/console.log"
