# labwc with winxp-wayland's patches (compositor/labwc/patches/), which let a theme draw the
# window frame from images as XP's visual styles do. The patches are written against this
# version: check them when nixpkgs updates labwc. It draws text with the patched Pango
# (pango.nix), as wide as XP's.
{ labwc, pango }:

(labwc.override { inherit pango; }).overrideAttrs (old: {
  patches = (old.patches or [ ]) ++ [
    ../compositor/labwc/patches/frame-images.patch
    ../compositor/labwc/patches/caption.patch
  ];
})
