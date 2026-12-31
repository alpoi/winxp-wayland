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
#   dev/vm/xp.sh down X Y / up X Y [right]    (click, drag, down, up: --ctrl, --shift hold the key)
#   dev/vm/xp.sh scroll X Y N         scroll N notches down (negative: up) at X,Y
#   dev/vm/xp.sh keydown COMBO / keyup COMBO   hold keys across commands, as dev/vm/ctl
#   dev/vm/xp.sh record PATH|stop     record XP's sound output to a WAV, until stop
#   dev/vm/xp.sh throttle BYTES|off  hold XP's disk to BYTES a second, as dev/vm/ctl
#   dev/vm/xp.sh film NAME SECONDS [COMMAND...]   frames of an animation, as dev/vm/ctl film
#   dev/vm/xp.sh probe COMMAND...     ask XP for its own numbers (commands: dev/vm/README.md)
#   dev/vm/xp.sh --fresh              delete the XP disk and reinstall from scratch
#
# The ISO is the first *.iso in extracted/ (or set XP_ISO). The VM's disk is
# dev/vm/images/xp.qcow2 (or XP_DISK), created on first run at XP_DISK_SIZE (default 10G).
# Screenshots go to extracted/screenshots/: they show Microsoft's artwork, so they are
# git-ignored like everything else in extracted/.
#
# probe builds xpprobe.exe (dev/vm/xp-probe/), loads it as a CD that starts it by autorun,
# and talks to it over XP's COM1.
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
SERIAL="${DISK%.qcow2}.serial.sock"
PROBE_LOADED="${DISK%.qcow2}.probe"  # the probe ISO in the VM's third CD drive
SHOTS="$REPO/extracted/screenshots"

usage() { sed -n '2,/^[^#]/{/^#/p}' "$0" | sed 's/^# \{0,1\}//'; exit "${1:-0}"; }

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

# Send one line to xpprobe over COM1 and print its reply. Fails if no reply comes in time.
probe_send() {
  [[ -S "$SERIAL" ]] || { echo "XP VM isn't running with a serial socket (no $SERIAL)." >&2; exit 1; }
  python3 -I - "$SERIAL" "$1" "${2:-3}" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
s.settimeout(float(sys.argv[3]))
s.sendall(sys.argv[2].encode() + b"\n")
out = b""
try:
    while not (out == b".\n" or out.endswith(b"\n.\n")):
        chunk = s.recv(65536)
        if not chunk:
            break
        out += chunk
except socket.timeout:
    sys.exit(1)
sys.stdout.write(out[:-2].decode(errors="replace"))
PY
}

# Load xpprobe's CD into the VM's third drive: XP's autorun starts it. Autorun doesn't run
# under the screen saver, so wake XP first, with a lone Ctrl, which no window acts on.
probe_load() {
  local iso=$1
  keys key ctrl
  monitor "eject -f probecd" > /dev/null
  sleep 1
  monitor "change probecd $iso raw" > /dev/null
  echo "$iso" > "$PROBE_LOADED"
  for _ in $(seq 30); do
    if probe_send ping 1 > /dev/null; then return; fi
  done
  echo "xpprobe didn't start. Is CD autorun on, and the user logged in?" >&2
  exit 1
}

probe() {
  [[ $# -gt 0 ]] || usage 1
  local iso loaded
  loaded="$(cat "$PROBE_LOADED" 2>/dev/null || true)"
  # Rebuild only when its sources changed since the CD was loaded.
  if [[ -z "$loaded" || -n "$(find "$HERE/xp-probe" "$REPO/nix/xp-probe.nix" -newer "$PROBE_LOADED")" ]]; then
    iso="$(nix build "$REPO#xp-probe" --no-link --print-out-paths)/xpprobe.iso"
    if [[ "$iso" != "$loaded" ]]; then
      if [[ -n "$loaded" ]]; then probe_send quit 1 > /dev/null || true; fi
      probe_load "$iso"
    else
      touch "$PROBE_LOADED"
    fi
  fi
  # Start it again if it isn't running. A slow command doesn't mean it isn't: its copy holds
  # COM1, so a second would exit at once.
  if ! probe_send ping 2 > /dev/null; then probe_load "$(cat "$PROBE_LOADED")"; fi
  if ! probe_send "$*" 30; then
    echo "xpprobe didn't answer '$*' within 30 s." >&2
    exit 1
  fi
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
    # Empty until `probe` loads xpprobe's CD into it.
    -drive "if=ide,index=2,media=cdrom,id=probecd"
    -boot "$boot"
    # Hardware with drivers built into XP: Cirrus graphics, Sound Blaster 16, RTL8139. XP doesn't
    # detect the Sound Blaster (ISA): add it with Add Hardware (dev/vm/README.md).
    -vga cirrus
    -usb -device usb-tablet
    -nic user,model=rtl8139,restrict=on
    -rtc base=localtime
    -monitor "unix:$MONITOR,server=on,wait=off"
    # The pointer commands reuse dev/vm/ctl's, which send the USB tablet absolute positions.
    -qmp "unix:$QMP,server=on,wait=off"
    # COM1, where xpprobe answers.
    -serial "unix:$SERIAL,server=on,wait=off"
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
    echo "The XP VM is already running."; exit 0
  fi
  rm -f "$MONITOR" "$QMP" "$SERIAL" "$PROBE_LOADED"
  trap 'rm -f "$MONITOR" "$QMP" "$SERIAL" "$PROBE_LOADED"' EXIT
  qemu-system-i386 "${args[@]}"
}

case "${1:-}" in
  "") boot ;;
  screenshot) screenshot "${2:-}" ;;
  key|type) keys "$@" ;;
  probe) shift; probe "$@" ;;
  move|click|drag|down|up|scroll|keydown|keyup|record|film|throttle) CTL_QMP_SOCKET="$QMP" exec "$HERE/ctl" "$@" ;;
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
