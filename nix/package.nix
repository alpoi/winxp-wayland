# The winxp-wayland package: the Rust shell (built by shell.nix), the session launcher and the
# data files. Data files are installed here, apart from the Rust build, so editing a theme or
# the session script doesn't recompile anything.
# It contains only this repo's own work. Original XP assets are never built into it (they would
# land in the world-readable Nix store); the session reads them at runtime instead. See
# session/winxp-session and the module's assetsDir option.
{
  lib,
  stdenv,
  winxp-shell,
  winxp-qt,
  wrapGAppsHook4,
  makeWrapper,
  dconf,
  gtk4,
  gtk4-layer-shell,
  gsettings-desktop-schemas,
  labwc,
  libcanberra-gtk3,
  fontconfig,
  shared-mime-info,
  xdg-user-dirs,
  acl,
  bubblewrap,
}:

let
  # Only the files the install needs, so editing docs or dev scripts doesn't trigger a rebuild.
  fs = lib.fileset;
  src = fs.toSource {
    root = ../.;
    fileset = fs.unions [
      ../Makefile
      ../session
      ../compositor
      ../themes
      ../sounds
    ];
  };
in
stdenv.mkDerivation {
  pname = "winxp-wayland";
  inherit (winxp-shell) version;
  inherit src;

  strictDeps = true;
  nativeBuildInputs = [
    wrapGAppsHook4
    makeWrapper
  ];
  buildInputs = [
    gtk4
    gtk4-layer-shell
    # The desktop's settings, which winxp-xembed serves to X11 programs (XSETTINGS).
    gsettings-desktop-schemas
  ];

  # The Makefile's default target runs cargo: the shell is already built.
  dontBuild = true;
  installPhase = ''
    runHook preInstall
    make install-data PREFIX=$out
    install -Dm755 ${winxp-shell}/bin/winxp-shell $out/bin/winxp-shell
    install -Dm755 ${winxp-shell}/bin/winxp-xembed $out/bin/winxp-xembed
    mkdir -p $out/lib
    cp -r ${winxp-qt}/lib/qt-6 $out/lib/
    runHook postInstall
  '';

  # Wrap only the GLib binaries with the GApps environment (GSettings' schemas and dconf); the
  # session script gets its own PATH.
  dontWrapGApps = true;
  postFixup = ''
    wrapProgram $out/bin/winxp-shell "''${gappsWrapperArgs[@]}"
    wrapProgram $out/bin/winxp-xembed "''${gappsWrapperArgs[@]}"
    wrapProgram $out/bin/winxp-session \
      --prefix PATH : ${
        lib.makeBinPath [
          labwc
          libcanberra-gtk3
          fontconfig
          dconf
          shared-mime-info
          xdg-user-dirs
          # Run As (shell/src/run_as.rs).
          acl
          bubblewrap
        ]
      }:$out/bin
  '';

  passthru = {
    # Lets NixOS's display manager list the session (services.displayManager.sessionPackages).
    providedSessions = [ "winxp" ];
    # The patched labwc the session runs (nix/labwc.nix), for a staged build in the test VM.
    inherit labwc winxp-shell winxp-qt;
  };

  meta = {
    description = "Wayland desktop environment that looks, sounds and feels like Windows XP";
    homepage = "https://github.com/alpoi/winxp-wayland";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
    mainProgram = "winxp-session";
  };
}
