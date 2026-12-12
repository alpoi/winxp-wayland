# Test VM (QEMU + KVM)

The login screen, Plymouth, the session entry and sound all need a real boot, so test the full session in an Arch VM.
The scripts here run QEMU inside WSL2: KVM is available there through nested virtualization, and the VM window and its audio come through WSLg.

## One-time host setup (Ubuntu on WSL2)

```sh
sudo apt install qemu-system-x86 qemu-utils cloud-image-utils
sudo usermod -aG kvm "$USER"     # then, from Windows: wsl --shutdown
```

## Create the VM

```sh
dev/vm/create.sh                 # downloads Arch's cloud image (~570 MB, checksum-verified)
dev/vm/run.sh                    # boots it; the first boot sets itself up
dev/vm/ssh.sh cloud-init status --wait   # optional: wait until setup is done
```

Arch publishes a cloud image that is already installed, so there's no installer. On first boot, cloud-init reads [user-data.yaml](user-data.yaml) and:
- creates a user with your host username, password `winxp`, passwordless sudo, and an SSH key made just for this VM (`images/id_ed25519`)
- updates the system and installs labwc, GTK4, gtk4-layer-shell, PipeWire, Rust and build tools
- mounts this repo at `/mnt/winxp`
- logs you in on the VM's screen and, once winxp-wayland is installed, starts the session there

Package installation takes a few minutes. Follow it with `tail -f dev/vm/images/serial.log`.

To start over with a clean machine, run `dev/vm/create.sh --fresh`. It keeps the download. Add `--update` to fetch the latest image as well.

## Day-to-day

```sh
dev/vm/run.sh                    # boot
dev/vm/ssh.sh                    # shell in the VM, from WSL
```

In the VM:

```sh
cd /mnt/winxp/install && makepkg -si     # build and install the package from your working tree
```

Then log out of tty1, or reboot, and the session starts automatically.

## Troubleshooting

- **Black screen or a labwc renderer error.** In the guest, `export WLR_RENDERER=pixman` before launching.
- **Slow graphics.** Try `VM_GL=1 dev/vm/run.sh` for virtio-gpu 3D. This depends on WSLg's GL support and may fail; if it does, go back to the default.
- **Setup didn't finish.** Check `dev/vm/images/serial.log`, or run `sudo cloud-init status --long` in the VM.
- **No sound.** Check that the host has `/mnt/wslg/PulseServer`, and that `pactl info` in the guest shows a sink.

## Alternative: QEMU on Windows

If the VM is too slow inside WSL, use the native Windows QEMU build (qemu.org → Download → Windows) with Hyper-V acceleration: replace `-enable-kvm -cpu host` with `-accel whpx`. This needs the "Windows Hypervisor Platform" feature enabled, and 9p sharing isn't available, so use `git clone` in the guest instead.
