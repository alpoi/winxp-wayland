# The winxp-wayland package: the Rust shell, the session launcher and the data files.
# It contains only this repo's own work. Original XP assets are never built into it (they would
# land in the world-readable Nix store); the session reads them at runtime instead. See
# session/winxp-session and the module's assetsDir option.
{
  lib,
  rustPlatform,
  pkg-config,
  wrapGAppsHook4,
  makeWrapper,
  gtk4,
  gtk4-layer-shell,
  labwc,
  swaybg,
  libcanberra-gtk3,
  fontconfig,
}:

let
  # Only the files the build needs, so editing docs or dev scripts doesn't trigger a rebuild.
  fs = lib.fileset;
  src = fs.toSource {
    root = ../.;
    fileset = fs.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../Makefile
      ../shell
      ../session
      ../compositor
      ../themes
      ../sounds
    ];
  };
  cargoToml = lib.importTOML ../shell/Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = "winxp-wayland";
  inherit (cargoToml.package) version;
  inherit src;

  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [
    "-p"
    "winxp-shell"
  ];

  nativeBuildInputs = [
    pkg-config
    wrapGAppsHook4
    makeWrapper
  ];
  buildInputs = [
    gtk4
    gtk4-layer-shell
  ];

  postInstall = ''
    make install-data PREFIX=$out
  '';

  # Wrap only the GTK binary with the GApps environment; the session script gets its own PATH.
  dontWrapGApps = true;
  postFixup = ''
    wrapProgram $out/bin/winxp-shell "''${gappsWrapperArgs[@]}"
    wrapProgram $out/bin/winxp-session \
      --prefix PATH : ${
        lib.makeBinPath [
          labwc
          swaybg
          libcanberra-gtk3
          fontconfig
        ]
      }:$out/bin
  '';

  # Lets NixOS's display manager list the session (services.displayManager.sessionPackages).
  passthru = {
    # Lets NixOS's display manager list the session (services.displayManager.sessionPackages).
    providedSessions = [ "winxp" ];
    # The patched labwc the session runs (nix/labwc.nix), for a staged build in the test VM.
    inherit labwc;
  };

  meta = {
    description = "Wayland desktop environment that looks, sounds and feels like Windows XP";
    homepage = "https://github.com/alpoi/winxp-wayland";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
    mainProgram = "winxp-session";
  };
}
