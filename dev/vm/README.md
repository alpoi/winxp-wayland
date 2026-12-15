# Test VM (QEMU + KVM)

The login screen, Plymouth, the session entry and sound all need a real boot, so test the full session in a NixOS VM.
The scripts here run QEMU inside WSL2: KVM is available there through nested virtualization, and the VM window and its audio come through WSLg.

## One-time host setup (Ubuntu on WSL2)

Install Nix (multi-user; WSL needs `systemd=true` in `/etc/wsl.conf`) and enable flakes:

```sh
sh <(curl -L https://nixos.org/nix/install) --daemon
echo 'experimental-features = nix-command flakes' | sudo tee -a /etc/nix/nix.conf
sudo systemctl restart nix-daemon
sudo usermod -aG kvm "$USER"     # then, from Windows: wsl --shutdown
```

QEMU and everything else come from Nix; nothing else is installed on the host.

## Running it

```sh
dev/vm/run.sh                    # builds the VM from the working tree and boots it
dev/vm/ssh.sh                    # shell in the VM, from WSL
```

The VM is a NixOS system defined in [nix/vm.nix](../../nix/vm.nix), using the module in [nix/module.nix](../../nix/module.nix). It has no installer and no first-boot setup:
- It shares the host's `/nix/store`, so `run.sh` only builds what changed (usually just the shell) and the guest installs nothing.
- Every boot runs the current working tree. To test a change, close the VM and run `run.sh` again.
- greetd logs user `winxp` (password `winxp`, passwordless sudo) straight into the session. When the session exits, a text login on the same screen starts it again.
- The repo is mounted read-only at `/mnt/winxp`, and `extracted/share` at `/var/lib/winxp-wayland/assets`, so extracted XP assets are used without entering the Nix store.
- SSH listens on 127.0.0.1:2222 with a key made just for this VM (`images/id_ed25519`).

The guest's disk, `images/winxp-test.qcow2`, holds only state such as the home folder and logs. `run.sh --fresh` deletes it.

To change the VM itself (memory, packages, display), edit `nix/vm.nix`.

## Windows XP reference VM

To compare against the real thing, run XP itself from your own ISO in `extracted/`. Run these inside `nix develop`, which provides QEMU and 7z:

```sh
dev/vm/xp.sh                       # first run creates the disk and starts XP setup
dev/vm/xp.sh screenshot start-menu # save the screen, unscaled, to extracted/screenshots/
```

The first run creates `images/xp.qcow2`, an empty 10 GB virtual drive, and boots the ISO so setup can install XP onto it. You'll need your own product key. After that, the same command boots the installed XP. `--fresh` deletes the drive and reinstalls, after you confirm.

The VM uses hardware that XP has drivers for out of the box (Cirrus graphics, Sound Blaster 16), and it has no network access. Screenshots show Microsoft's artwork, so they stay in the git-ignored `extracted/`.

To get assets exactly as XP installs them, including `Bliss.bmp` and the cursors, shut the VM down and run:

```sh
7z x dev/vm/images/xp.qcow2 WINDOWS -o/tmp/xp && tools/extract-assets --from-dir /tmp/xp
```

## Troubleshooting

- **Black screen or a labwc renderer error.** In the guest, `export WLR_RENDERER=pixman` before launching, or add it to `nix/vm.nix` with `environment.sessionVariables`.
- **Session logs.** `dev/vm/ssh.sh journalctl -b` for the system, `dev/vm/ssh.sh journalctl --user -b` for the session.
- **Shared folders fail to mount.** NixOS VMs share folders with virtiofsd, which runs as your user on the host. Check its errors in `run.sh`'s output.
- **No sound.** Check that the host has `/mnt/wslg/PulseServer`, and that `pactl info` in the guest shows a sink.
