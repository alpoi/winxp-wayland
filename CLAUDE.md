# winxp-wayland

A Wayland desktop environment for Arch Linux that looks, sounds and feels like Windows XP: labwc plus a Rust + GTK4 shell. **Read [PLAN.md](PLAN.md) first.** It holds the decisions, the current status and the next steps. Update its Status section when something gets done or verified.

## Development environment

- **The host is Ubuntu on WSL2, not Arch.** WSLg provides Wayland, X and PulseAudio. `/dev/kvm` works, and the user is in the `kvm` group.
- **The host has no GTK4 dev packages, so don't run `cargo build` there.** Use `dev/check.sh`, which runs clippy in an Arch container. `dev/check.sh cargo build`, `dev/check.sh cargo fmt --check` and so on run other commands the same way. Run `cargo fmt` itself on the host.
- **Test the real session in the Arch test VM:** `dev/vm/create.sh`, then `dev/vm/run.sh`. The repo is mounted in it at `/mnt/winxp`, and `dev/vm/ssh.sh` gets a shell. See [dev/vm/README.md](dev/vm/README.md).
- **Real XP for reference:** `dev/vm/xp.sh`. It's already installed. `dev/vm/xp.sh screenshot NAME` saves unscaled PNGs to `extracted/screenshots/`.

## Rules

- **Never commit Microsoft assets.** That covers wallpapers, sounds, fonts, icons, cursors and screenshots of XP. They live only in the git-ignored `extracted/`. Anything committed must be original work, like the generated title-bar buttons.
- **Commits:** use conventional commits (`feat:`, `fix(dev):`, `chore:` …). Never add AI attribution or a Claude `Co-Authored-By` trailer. Commit only when asked; don't push unless asked.
- **License:** GPL-3.0-or-later.

## Pitfalls already solved

- **labwc's config and theme keys change between versions.** Check them against the docs for the version Arch ships, at `https://raw.githubusercontent.com/labwc/labwc/<version>/docs/`. The Arch container has no man pages, and labwc won't run inside it.
- **The XP install CD stores files under 8.3 names** (`XPLOGON.WA_`), compressed as single-file CABs. `I386/LAYOUT.INF` maps them to installed names (field 11, often a `%key%` from `[Strings]`). `tools/extract-assets` handles this.
- **QEMU for XP needs `-machine pc` with an IDE disk.** XP has no driver for q35's AHCI. Use Cirrus graphics and a Sound Blaster 16, which XP has drivers for.
- **fontconfig doesn't search `XDG_DATA_DIRS`.** To use staged fonts, point `FONTCONFIG_FILE` at a config that adds the folder, as `dev/nested.sh` does.
- **Scripts run under `set -e`,** so use `if …; then …; fi`, not `[[ … ]] && …`, as the last command in a loop.
