#!/usr/bin/env bash
# Create the test VM from Arch's official cloud image. No installer, no prompts.
#
#   dev/vm/create.sh            create the VM if it doesn't exist
#   dev/vm/create.sh --fresh    throw away the VM's disk and start over (keeps the download)
#   dev/vm/create.sh --update   also re-download the latest cloud image
#
# Env: DISK_SIZE (default 40G)
# Then: dev/vm/run.sh. The first boot installs packages and takes a few minutes;
# dev/vm/ssh.sh cloud-init status --wait  blocks until it's done.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
IMAGES="$HERE/images"
MIRROR="${ARCH_MIRROR:-https://geo.mirror.pkgbuild.com/images/latest}"
BASE=Arch-Linux-x86_64-cloudimg.qcow2

fresh=0 update=0
for arg in "$@"; do
  case "$arg" in
    --fresh) fresh=1 ;;
    --update) fresh=1 update=1 ;;
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown option: $arg"; exit 1 ;;
  esac
done

for tool in curl qemu-img cloud-localds ssh-keygen sha256sum; do
  command -v "$tool" >/dev/null || {
    echo "missing $tool. On Ubuntu: sudo apt install qemu-system-x86 qemu-utils cloud-image-utils"; exit 1; }
done

mkdir -p "$IMAGES"
cd "$IMAGES"

if [[ -f arch.qcow2 && $fresh == 0 ]]; then
  echo "VM already exists. Use --fresh to recreate it."
  exit 0
fi
rm -f arch.qcow2 seed.img

# 1. Base image, checksum-verified. Kept read-only; the VM writes to an overlay.
if [[ ! -f $BASE || $update == 1 ]]; then
  echo "Downloading $BASE..."
  curl -fL --progress-bar -o "$BASE.part" "$MIRROR/$BASE"
  curl -fsSL -o "$BASE.SHA256" "$MIRROR/$BASE.SHA256"
  expected="$(awk '{print $1}' "$BASE.SHA256")"
  actual="$(sha256sum "$BASE.part" | awk '{print $1}')"
  if [[ "$expected" != "$actual" ]]; then
    rm -f "$BASE.part"
    echo "checksum mismatch for $BASE"; exit 1
  fi
  mv "$BASE.part" "$BASE"
fi

# 2. VM disk: a copy-on-write overlay on the base image, grown to DISK_SIZE.
#    cloud-init expands the root filesystem to fill it on first boot.
qemu-img create -q -f qcow2 -F qcow2 -b "$IMAGES/$BASE" arch.qcow2 "${DISK_SIZE:-40G}"

# 3. SSH key just for this VM, so your own keys never leave the host.
[[ -f id_ed25519 ]] || ssh-keygen -q -t ed25519 -N '' -C winxp-test -f id_ed25519

# 4. First-boot settings disk.
VM_USER="${VM_USER:-$USER}"
SSH_KEY="$(cat id_ed25519.pub)"
sed -e "s|@USER@|$VM_USER|g" -e "s|@SSH_KEY@|$SSH_KEY|g" "$HERE/user-data.yaml" > user-data
# A new instance-id makes cloud-init treat every --fresh disk as a new machine.
printf 'instance-id: winxp-test-%s\nlocal-hostname: winxp-test\n' "$(date +%s)" > meta-data
cloud-localds seed.img user-data meta-data

echo "Created. Start it with: dev/vm/run.sh  (log in as $VM_USER, password: winxp)"
