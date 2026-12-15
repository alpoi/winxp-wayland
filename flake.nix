{
  description = "Wayland desktop environment that looks, sounds and feels like Windows XP";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: rec {
        labwc = pkgs.callPackage ./nix/labwc.nix { };
        winxp-wayland = pkgs.callPackage ./nix/package.nix { inherit labwc; };
        default = winxp-wayland;
      });

      nixosModules = rec {
        winxp-wayland = ./nix/module.nix;
        default = winxp-wayland;
      };

      # The test VM. Build and boot it with dev/vm/run.sh.
      nixosConfigurations.vm = nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        modules = [
          self.nixosModules.default
          { programs.winxp-wayland.package = self.packages.x86_64-linux.default; }
          ./nix/vm.nix
        ];
      };

      # nix develop: build tools plus labwc for dev/nested.sh, QEMU for the VMs, and the asset
      # extractor's tools.
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ self.packages.${pkgs.stdenv.hostPlatform.system}.default ];
          packages = with pkgs; [
            clippy
            rustfmt
            rust-analyzer
            self.packages.${pkgs.stdenv.hostPlatform.system}.labwc
            swaybg
            libcanberra-gtk3
            qemu
            p7zip
            cabextract
            python3
          ];
        };
      });

      # nix flake check: build the package, lint, and build the test VM's system.
      checks = forAllSystems (
        pkgs:
        let
          package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        in
        {
          inherit package;
          lint = package.overrideAttrs (old: {
            pname = "winxp-wayland-lint";
            nativeBuildInputs = old.nativeBuildInputs ++ [
              pkgs.clippy
              pkgs.rustfmt
            ];
            buildPhase = ''
              cargo fmt --check
              cargo clippy --all-targets --offline -- -D warnings
            '';
            doCheck = false;
            installPhase = "touch $out";
            dontFixup = true;
          });
        }
        // nixpkgs.lib.optionalAttrs (pkgs.stdenv.hostPlatform.system == "x86_64-linux") {
          vm = self.nixosConfigurations.vm.config.system.build.toplevel;
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
