# Test VM (QEMU + KVM)

The login screen, Plymouth, the session entry and sound all need a real boot, so test the full session in an Arch VM.
The scripts here run QEMU inside WSL2: KVM is available there through nested virtualization, and the VM window and its audio come through WSLg.

## One-time host setup (Ubuntu on WSL2)

```sh
sudo apt install qemu-system-x86 qemu-utils
sudo usermod -aG kvm "$USER"     # then, from Windows: wsl --shutdown
```

## Create and install

```sh
dev/vm/create.sh                 # downloads and verifies the Arch ISO, creates a 40G disk
dev/vm/run.sh --install          # boot the ISO, then run `archinstall` in the guest
```

In `archinstall`, choose:
- **Profile:** minimal (do not pick a desktop; this project is the desktop)
- **Audio:** pipewire
- **Additional packages:** `labwc swaybg gtk4 gtk4-layer-shell libcanberra rust base-devel git openssh foot thunar`

## Day-to-day

```sh
dev/vm/run.sh
```

The repo is shared into the guest over 9p. In the guest:

```sh
sudo mkdir -p /mnt/winxp
sudo mount -t 9p -o trans=virtio,version=9p2000.L winxp /mnt/winxp
# Optional: add it to /etc/fstab
# winxp /mnt/winxp 9p trans=virtio,version=9p2000.L,nofail 0 0

cd /mnt/winxp/install && makepkg -si     # build and install the package from your working tree
```

Then start the session with `winxp-session` from a TTY, or pick "Windows XP (winxp-wayland)" in a display manager.

You can SSH from WSL with `ssh -p 2222 user@127.0.0.1`.

## Troubleshooting

- **Black screen or a labwc renderer error.** In the guest, `export WLR_RENDERER=pixman` before launching.
- **Slow graphics.** Try `VM_GL=1 dev/vm/run.sh` for virtio-gpu 3D. This depends on WSLg's GL support and may fail; if it does, go back to the default.
- **No sound.** Check that the host has `/mnt/wslg/PulseServer`, and that `pactl info` in the guest shows a sink.

## Alternative: QEMU on Windows

If the VM is too slow inside WSL, use the native Windows QEMU build (qemu.org → Download → Windows) with Hyper-V acceleration: replace `-enable-kvm -cpu host` with `-accel whpx`. This needs the "Windows Hypervisor Platform" feature enabled, and 9p sharing isn't available, so use `git clone` in the guest instead.
