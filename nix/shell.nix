# The Rust shell (winxp-shell), built with crane. Its dependencies build in a derivation of
# their own (cargoArtifacts) that depends only on Cargo.toml and Cargo.lock, so a change to the
# shell's code recompiles only this crate, and the clippy check reuses the same artifacts.
{
  lib,
  craneLib,
  pkg-config,
  pango,
  gtk4,
  gtk4-layer-shell,
}:

let
  fs = lib.fileset;
  src = fs.toSource {
    root = ../.;
    fileset = fs.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../shell
    ];
  };
  cargoToml = lib.importTOML ../shell/Cargo.toml;

  commonArgs = {
    inherit src;
    pname = "winxp-shell";
    inherit (cargoToml.package) version;
    strictDeps = true;
    # Building the tests would compile every dependency a second time: run them with
    # nix develop -c cargo test.
    doCheck = false;
    cargoExtraArgs = "--locked -p winxp-shell";
    nativeBuildInputs = [ pkg-config ];
    # The patched Pango (pango.nix) first, so the binary links it rather than GTK's.
    buildInputs = [
      pango
      gtk4
      gtk4-layer-shell
    ];
  };

  cargoArtifacts = craneLib.buildDepsOnly commonArgs;
in
craneLib.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;

    passthru.checks = {
      clippy = craneLib.cargoClippy (
        commonArgs
        // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "--all-targets -- -D warnings";
        }
      );
      fmt = craneLib.cargoFmt { inherit (commonArgs) src pname version; };
    };
  }
)
