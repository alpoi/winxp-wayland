# winxp-wayland

A Wayland desktop environment for NixOS that looks, sounds and feels like Windows XP.
It is built on [labwc](https://labwc.github.io/), with a custom Rust and GTK4 shell, and packaged as a Nix flake.

> Status: in progress. With your own XP's assets extracted, the taskbar, Start menu and window frames match XP pixel for pixel; apps aren't themed yet. See [PLAN.md](PLAN.md).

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
nix flake check           # build, cargo fmt + clippy, and the test VM's system
nix develop               # shell with the Rust toolchain, GTK4, labwc, QEMU and the extractor's tools
```

- **Nested, inside an existing Wayland session (including WSLg):** `nix develop -c dev/nested.sh`
- **Full session in a NixOS VM:** `dev/vm/run.sh`. See [dev/vm/README.md](dev/vm/README.md)

## Microsoft assets

This repo contains no Microsoft artwork, sounds or fonts. To use the originals, extract them from your own Windows XP install or ISO:

```sh
nix develop               # provides 7z, cabextract and python3
tools/extract-assets --from-iso /path/to/winxp.iso
tools/extract-assets --from-dir /mnt/xp/WINDOWS     # an installed XP's WINDOWS folder
```

Besides wallpapers, fonts and sounds, this pulls the Luna theme's bitmaps out of `luna.msstyles` and `explorer.exe`, and XP's icons out of `shell32.dll`, which the taskbar, Start menu and window frames use to match XP pixel for pixel.

By default they go into `extracted/share/` in this repo, which git ignores and which the nested session and the test VM use. On a NixOS machine, extract them into the folder the module reads instead:

```sh
sudo tools/extract-assets --from-iso /path/to/winxp.iso --to /var/lib/winxp-wayland/assets
```

They are never built into the package. The Nix store is readable by every user and can be copied to binary caches, so the session reads the assets at runtime from `$WINXP_ASSETS` (`programs.winxp-wayland.assetsDir`). Without them it uses look-alikes.

## License

[GPL-3.0-or-later](LICENSE). This covers the code and the original artwork in this repo. It does not cover Microsoft assets you extract with `tools/extract-assets`; those remain Microsoft's.
