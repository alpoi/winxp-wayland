#!/usr/bin/env bash
# Run real Windows XP in QEMU, as a pixel and sound reference for winxp-wayland.
#
#   dev/vm/xp.sh                      boot XP (installs from the ISO on first run)
#   dev/vm/xp.sh screenshot [NAME]    save the running VM's screen, unscaled, as a PNG
#   dev/vm/xp.sh key COMBO...         press keys, QEMU's names: ctrl-esc, meta_l-r, ret, down
#   dev/vm/xp.sh type TEXT            type text (US layout), e.g. into a command prompt
#   dev/vm/xp.sh move X Y             move the pointer to screen pixel X,Y
#   dev/vm/xp.sh click X Y [right|middle] [--double]
#   dev/vm/xp.sh drag X1 Y1 X2 Y2
#   dev/vm/xp.sh scroll X Y N         scroll N notches down (negative: up) at X,Y
#   dev/vm/xp.sh --fresh              delete the XP disk and reinstall from scratch
#
# The ISO is the first *.iso in extracted/ (or set XP_ISO). The VM's disk is
# dev/vm/images/xp.qcow2 (or XP_DISK), created on first run at XP_DISK_SIZE (default 10G).
# Screenshots go to extracted/screenshots/: they show Microsoft's artwork, so they are
# git-ignored like everything else in extracted/.
#
# The VM has no network access: unpatched XP should never be online.
# Env: XP_MEM (default 1G), XP_DISPLAY (default gtk; "none" runs headless)
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
IMAGES="$HERE/images"
DISK="${XP_DISK:-$IMAGES/xp.qcow2}"
MONITOR="${DISK%.qcow2}.monitor.sock"
QMP="${DISK%.qcow2}.qmp.sock"
SHOTS="$REPO/extracted/screenshots"

usage() { sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'; exit "${1:-0}"; }

find_iso() {
  if [[ -n "${XP_ISO:-}" ]]; then echo "$XP_ISO"; return; fi
  local iso
  iso="$(find "$REPO/extracted" -maxdepth 1 -type f -iname '*.iso' -print -quit 2>/dev/null)"
  [[ -n "$iso" ]] || { echo "No ISO found in extracted/. Put one there or set XP_ISO." >&2; exit 1; }
  echo "$iso"
}

# Send one command to the running VM's QEMU monitor and print the reply.
monitor() {
  [[ -S "$MONITOR" ]] || { echo "XP VM isn't running (no $MONITOR)." >&2; exit 1; }
  python3 -I - "$MONITOR" "$1" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
s.settimeout(2)
def drain():
    out = b""
    try:
        while not out.endswith(b"(qemu) "):
            chunk = s.recv(4096)
            if not chunk:
                break
            out += chunk
    except socket.timeout:
        pass
    return out
drain()  # banner and first prompt
s.sendall(sys.argv[2].encode() + b"\n")
reply = drain().decode(errors="replace").splitlines()
# Drop the echoed command and the trailing prompt
print("\n".join(l for l in reply[1:] if not l.startswith("(qemu)")))
PY
}

# Press keys through the monitor. `type` turns text into key presses first.
keys() {
  [[ -S "$MONITOR" ]] || { echo "XP VM isn't running (no $MONITOR)." >&2; exit 1; }
  python3 -I - "$MONITOR" "$@" <<'PY'
import socket, sys, time
PUNCTUATION = ["minus", "equal", "bracket_left", "bracket_right", "semicolon", "apostrophe",
    "grave_accent", "backslash", "comma", "dot", "slash"]
UNSHIFTED = dict(zip("-=[];'`\\,./", PUNCTUATION), **{" ": "spc"})
SHIFTED = dict(zip('!@#$%^&*()', "1234567890"), **dict(zip('_+{}:"~|<>?', PUNCTUATION)))
def key(c):
    if c.isalpha():
        return ("shift-" if c.isupper() else "") + c.lower()
    if c.isdigit():
        return c
    return UNSHIFTED[c] if c in UNSHIFTED else "shift-" + SHIFTED[c]
s = socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
names = [key(c) for c in " ".join(sys.argv[3:])] if sys.argv[2] == "type" else sys.argv[3:]
for name in names:
    s.sendall(f"sendkey {name}\n".encode())
    time.sleep(0.03)
time.sleep(0.2)
PY
}

screenshot() {
  mkdir -p "$SHOTS"
  local name="${1:-xp-$(date +%Y%m%d-%H%M%S)}"
  local out="$SHOTS/${name%.png}.png"
  local reply
  reply="$(monitor "screendump \"$out\" -f png")"
  # screendump writes asynchronously; wait briefly for the file
  for _ in 1 2 3 4 5 6 7 8 9 10; do [[ -s "$out" ]] && break; sleep 0.2; done
  if [[ -s "$out" ]]; then echo "$out"; else echo "screenshot failed: $reply" >&2; exit 1; fi
}

boot() {
  local iso
  iso="$(find_iso)"

  [[ -r /dev/kvm && -w /dev/kvm ]] || {
    echo "No access to /dev/kvm. Run: sudo usermod -aG kvm \$USER, then restart WSL (wsl --shutdown)"; exit 1; }

  # Boot from the CD only to install onto a new disk. The CD stays attached either way, for
  # setup's second stage and for adding Windows components later.
  local boot=order=c
  if [[ ! -f "$DISK" ]]; then
    boot=order=c,once=d
    mkdir -p "$(dirname "$DISK")"
    qemu-img create -q -f qcow2 "$DISK" "${XP_DISK_SIZE:-10G}"
    echo "Created $DISK. XP setup will start from the ISO; you'll need your product key."
  fi

  local args=(
    -name "Windows XP (reference)"
    # XP has no drivers for q35's AHCI controller: use the older i440FX machine and IDE.
    -enable-kvm -machine pc -cpu host -m "${XP_MEM:-1G}"
    -drive "file=$DISK,if=ide,format=qcow2"
    -drive "file=$iso,if=ide,media=cdrom,readonly=on"
    -boot "$boot"
    # Hardware with drivers built into XP: Cirrus graphics, Sound Blaster 16, RTL8139.
    -vga cirrus
    -usb -device usb-tablet
    -nic user,model=rtl8139,restrict=on
    -rtc base=localtime
    -monitor "unix:$MONITOR,server=on,wait=off"
    # The pointer commands reuse dev/vm/ctl's, which send the USB tablet absolute positions.
    -qmp "unix:$QMP,server=on,wait=off"
  )

  if [[ -S /mnt/wslg/PulseServer ]]; then
    args+=(-audiodev pa,id=snd,server=unix:/mnt/wslg/PulseServer)
  else
    args+=(-audiodev pa,id=snd)
  fi
  args+=(-device sb16,audiodev=snd)

  case "${XP_DISPLAY:-gtk}" in
    none) args+=(-display none) ;;
    # No scaling, so what you see matches XP's pixels
    *) args+=(-display "${XP_DISPLAY:-gtk},zoom-to-fit=off") ;;
  esac

  # A second QEMU would fail on the disk's lock, and its cleanup would delete the running one's
  # monitor socket, leaving that VM unreachable.
  if pgrep -f "^qemu-system-i386 .*file=$DISK," > /dev/null; then
    echo "The XP VM is already running."; exit 1
  fi
  rm -f "$MONITOR" "$QMP"
  trap 'rm -f "$MONITOR" "$QMP"' EXIT
  qemu-system-i386 "${args[@]}"
}

case "${1:-}" in
  "") boot ;;
  screenshot) screenshot "${2:-}" ;;
  key|type) keys "$@" ;;
  move|click|drag|scroll) CTL_QMP_SOCKET="$QMP" exec "$HERE/ctl" "$@" ;;
  --fresh)
    if [[ -f "$DISK" ]]; then
      [[ -S "$MONITOR" ]] && { echo "Shut down the XP VM first."; exit 1; }
      read -r -p "Delete $DISK and everything installed in it? Type 'delete' to confirm: " answer
      [[ "$answer" == delete ]] || { echo "Cancelled."; exit 1; }
      rm -f "$DISK"
    fi
    boot
    ;;
  -h|--help) usage ;;
  *) usage 1 ;;
esac
