# Pango with text as wide and as high as Windows draws it: glyph advances from the hinted font
# (the hdmx table) rather than rounded outline advances (patches/pango-hinted-advances.patch),
# ascent and descent from the VDMX table (patches/pango-gdi-ascent.patch), and mnemonic
# underlines where DrawText draws them (patches/pango-mnemonic-underline.patch), others where GDI
# does (patches/pango-underline-position.patch). And with extents that hold the hinted glyphs,
# which GTK repaints by (patches/pango-hinted-ink.patch). The patches are written against this
# version: check them when nixpkgs updates Pango.
#
# labwc and the shell link it at build time; the shell's binary links it directly, so the loader
# picks it (by soname) for GTK too. The NixOS module swaps it in for every other app
# (system.replaceDependencies).
{ pango }:

pango.overrideAttrs (old: {
  patches = (old.patches or [ ]) ++ [
    ./patches/pango-hinted-advances.patch
    ./patches/pango-mnemonic-underline.patch
    ./patches/pango-gdi-ascent.patch
    ./patches/pango-underline-position.patch
    ./patches/pango-hinted-ink.patch
  ];
})
