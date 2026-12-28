{
  description = "Wayland desktop environment that looks, sounds and feels like Windows XP";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    # Builds the Rust shell with its dependencies cached apart from its own code.
    crane.url = "github:ipetkov/crane";
  };

  outputs =
    {
      self,
      nixpkgs,
      crane,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: rec {
        pango = pkgs.callPackage ./nix/pango.nix { };
        qtbase = pkgs.callPackage ./nix/qtbase.nix { };
        labwc = pkgs.callPackage ./nix/labwc.nix { inherit pango; };
        winxp-shell = pkgs.callPackage ./nix/shell.nix {
          craneLib = crane.mkLib pkgs;
          inherit pango;
        };
        winxp-qt = pkgs.callPackage ./nix/qt.nix { };
        winxp-wayland = pkgs.callPackage ./nix/package.nix { inherit labwc winxp-shell winxp-qt; };
        # The reference XP VM's probe (dev/vm/xp.sh probe).
        xp-probe = pkgs.pkgsCross.mingw-msvcrt-i686.callPackage ./nix/xp-probe.nix { };
        default = winxp-wayland;
      });

      nixosModules = rec {
        # The module, with this flake's package as its default.
        winxp-wayland =
          { lib, pkgs, ... }:
          {
            imports = [ ./nix/module.nix ];
            programs.winxp-wayland.package =
              lib.mkDefault
                self.packages.${pkgs.stdenv.hostPlatform.system}.default;
          };
        default = winxp-wayland;
      };

      # The test VM. Build and boot it with dev/vm/run.sh.
      nixosConfigurations.vm = nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        modules = [
          self.nixosModules.default
          ./nix/vm.nix
        ];
      };

      # nix develop: build tools, QEMU for the VMs, and the asset extractor's tools.
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ self.packages.${pkgs.stdenv.hostPlatform.system}.winxp-shell ];
          packages = with pkgs; [
            cargo
            rustc
            clippy
            rustfmt
            rust-analyzer
            libcanberra-gtk3
            qemu
            p7zip
            cabextract
            # tools/: Python with the packages its scripts import, and ruff and ty to check them.
            (python3.withPackages (p: [
              p.pillow # screen-diff.py and friends
              p.numpy # match-sound.py
            ]))
            ruff
            ty
          ];
        };
      });

      # nix flake check: build the package, lint, check the plan, and build the test VM's system.
      checks = forAllSystems (
        pkgs:
        let
          packages = self.packages.${pkgs.stdenv.hostPlatform.system};
        in
        {
          package = packages.default;
          inherit (packages) xp-probe;
          inherit (packages.winxp-shell.checks) clippy fmt;
          # PLAN.md and plan/ agree, and keep to their format.
          plan = pkgs.runCommand "check-plan" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            python3 -I ${
              pkgs.lib.fileset.toSource {
                root = ./.;
                fileset = pkgs.lib.fileset.unions [
                  ./PLAN.md
                  ./plan
                  ./tools/plan
                ];
              }
            }/tools/plan check
            touch $out
          '';
        }
        // nixpkgs.lib.optionalAttrs (pkgs.stdenv.hostPlatform.system == "x86_64-linux") {
          vm = self.nixosConfigurations.vm.config.system.build.toplevel;
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
