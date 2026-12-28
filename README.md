# winxp-wayland

A Wayland desktop environment for NixOS that looks, sounds and feels like Windows XP.
It is built on [labwc](https://labwc.github.io/), with a custom Rust and GTK4 shell, and packaged as a Nix flake.

> Status: in progress. See [PLAN.md](PLAN.md) for what's next, and [plan/](plan/) for what works and how it differs from XP.

## Using it on NixOS

Add the flake to your system flake and enable the module:

```nix
{
  inputs.winxp-wayland.url = "github:alpoi/winxp-wayland";

  outputs = { nixpkgs, winxp-wayland, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      modules = [
        winxp-wayland.nixosModules.default
        { programs.winxp-wayland.enable = true; }
        # ...
      ];
    };
  };
}
```

This adds a "Windows XP (winxp-wayland)" session to your display manager.

## Building and trying it

You need [Nix](https://nixos.org/download/) with flakes enabled. It works on any Linux, including WSL2.

```sh
nix build                 # the package, in ./result
nix flake check           # build, cargo fmt + clippy, the plan's format, and the test VM's system
nix develop               # shell with the Rust toolchain, GTK4, labwc, QEMU and the extractor's tools
```

To try the full session in a NixOS VM, run `dev/vm/run.sh` (see [dev/vm/README.md](dev/vm/README.md)).

## Repo layout

```
session/               winxp.desktop (wayland-sessions entry) + winxp-session launcher; the session's dconf and GTK settings
compositor/labwc/      labwc's config, autostart and patches
themes/                window frames (labwc/) and GTK 3 and 4 (gtk/)
qt/                    Qt 6 platform theme and style
shell/                 winxp-shell (taskbar, Start menu, desktop, tray, switcher, dialogs); winxp-xembed (src/xembed), the X11 tray and XSETTINGS
sounds/winxp/          freedesktop sound theme
tools/                 extract-assets and its helpers; measuring against XP; the plan's checker
flake.nix, nix/        the package, the module, the test VM, patched labwc, Pango and Qt
dev/                   NixOS test VM, XP reference VM and its probe
PLAN.md, plan/         the work queue, and each area's tasks and differences from XP
extracted/             git-ignored: your XP ISO, extracted assets, reference screenshots
```

## Microsoft assets

This repo contains no Microsoft artwork, sounds or fonts. To use the originals, extract them from your own Windows XP install or ISO:

```sh
nix develop               # provides 7z, cabextract and python3
tools/extract-assets --from-iso /path/to/winxp.iso
tools/extract-assets --from-dir /mnt/xp/WINDOWS     # an installed XP's WINDOWS folder
```

By default they go into `extracted/share/` in this repo, which git ignores and which the test VM uses. On a NixOS machine, extract them into the folder the module reads instead:

```sh
sudo tools/extract-assets --from-iso /path/to/winxp.iso --to /var/lib/winxp-wayland/assets
```

They are never built into the package. The Nix store is readable by every user and can be copied to binary caches, so the session reads the assets at runtime from `$WINXP_ASSETS` (`programs.winxp-wayland.assetsDir`). Without them it uses look-alikes.

## License

[GPL-3.0-or-later](LICENSE). This covers the code and the original artwork in this repo. It does not cover Microsoft assets you extract with `tools/extract-assets`; those remain Microsoft's.
