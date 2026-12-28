# Qt with text as high as Windows draws it, as pango.nix is for Pango: a hinted font's ascent and
# descent from its VDMX table (patches/qt-gdi-ascent.patch), and mnemonic underlines where
# DrawText draws them (patches/qt-mnemonic-underline.patch). Its glyph advances already are the
# hinted font's (the hdmx table). The patches are written against this version: check them when
# nixpkgs updates Qt.
#
# Only the NixOS module uses it, swapping it in for every program (system.replaceDependencies);
# the plugins (qt.nix) build against the stock Qt, with which it stays ABI-compatible.
{ qt6 }:

qt6.qtbase.overrideAttrs (old: {
  patches = (old.patches or [ ]) ++ [
    ./patches/qt-gdi-ascent.patch
    ./patches/qt-mnemonic-underline.patch
  ];
})
