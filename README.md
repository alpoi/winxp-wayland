# winxp-wayland

A Wayland desktop environment for Arch Linux that looks, sounds and feels like Windows XP.
It is built on [labwc](https://labwc.github.io/), with a custom Rust and GTK4 shell.

> Status: early skeleton. See [PLAN.md](PLAN.md) for the roadmap.

## Layout

See [PLAN.md](PLAN.md#repo-layout).

## Building

Build dependencies on Arch:

```sh
sudo pacman -S --needed rust gtk4 gtk4-layer-shell labwc swaybg libcanberra
make            # builds the shell
make install DESTDIR=/tmp/stage PREFIX=/usr
```

## Trying it

- **Build and lint in an Arch container, without GTK dev packages on the host:** `dev/check.sh`
- **Nested, inside an existing Wayland session (including WSLg):** `dev/nested.sh`
- **Full session in a VM:** see [dev/vm/README.md](dev/vm/README.md)

## Microsoft assets

This repo contains no Microsoft artwork, sounds or fonts. To use the originals, extract them from your own Windows XP install or ISO:

```sh
tools/extract-assets --from-iso /path/to/winxp.iso
tools/extract-assets --from-dir /mnt/xp/WINDOWS     # an installed XP's WINDOWS folder
```

They go into `extracted/share/` in this repo, which git ignores. `make install-data` and the Arch package include them when they're present, so pacman tracks and removes them like any other file. A package built this way is for your own machine only.

## License

[GPL-3.0-or-later](LICENSE). This covers the code and the original artwork in this repo. It does not cover Microsoft assets you extract with `tools/extract-assets`; those remain Microsoft's.
