# Pango with text as wide as Windows draws it: glyph advances from the hinted font (the hdmx
# table) rather than rounded outline advances. See patches/pango-hinted-advances.patch, which is
# written against this version: check it when nixpkgs updates Pango.
#
# Only labwc and the shell link it. GTK keeps nixpkgs' Pango, but the shell's binary links this
# one directly, so the loader picks it (by soname) for GTK too.
{ pango }:

pango.overrideAttrs (old: {
  patches = (old.patches or [ ]) ++ [ ./patches/pango-hinted-advances.patch ];
})
