# The Qt 6 plugins (qt/): the "winxp" platform theme and style, built against the pinned Qt,
# whose private API the platform theme uses.
{
  lib,
  stdenv,
  cmake,
  fontconfig,
  qt6,
}:

stdenv.mkDerivation {
  pname = "winxp-qt";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../qt;
    fileset = ../qt;
  };
  strictDeps = true;
  nativeBuildInputs = [ cmake ];
  buildInputs = [
    qt6.qtbase
    fontconfig
  ];
  # A plugin, not a program: nothing to wrap.
  dontWrapQtApps = true;
}
