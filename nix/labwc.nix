# labwc with winxp-wayland's patches (compositor/labwc/patches/; each says what it's for). They are
# written against this version: check them when nixpkgs updates labwc. It draws text with the
# patched Pango (pango.nix), as wide as XP's.
#
# Its wlroots is patched too, only for labwc: an urgent state in wlr-foreign-toplevel-management,
# which the shell shows as a flashing button (patches/wlroots-foreign-toplevel-urgent.patch),
# cursors that invert the screen, as XP's I-beam does (patches/wlroots-cursor-invert.patch), and
# the keyboard in drags (patches/wlroots-drag-actions.patch).
{
  fontconfig,
  labwc,
  pango,
  wlroots_0_20,
}:

let
  wlroots = wlroots_0_20.overrideAttrs (old: {
    patches = (old.patches or [ ]) ++ [
      ./patches/wlroots-foreign-toplevel-urgent.patch
      ./patches/wlroots-cursor-invert.patch
      ./patches/wlroots-drag-actions.patch
    ];
  });
in
(labwc.override {
  inherit pango;
  wlroots_0_20 = wlroots;
}).overrideAttrs
  (old: {
    patches = (old.patches or [ ]) ++ [
      ../compositor/labwc/patches/frame-images.patch
      ../compositor/labwc/patches/caption.patch
      ../compositor/labwc/patches/urgent.patch
      ../compositor/labwc/patches/layer-focus.patch
      ../compositor/labwc/patches/x11-menus.patch
      ../compositor/labwc/patches/window-menu.patch
      ../compositor/labwc/patches/dnd.patch
      ../compositor/labwc/patches/shortcut-start.patch
      ../compositor/labwc/patches/screen-saver.patch
      ../compositor/labwc/patches/font-reload.patch
    ];
    buildInputs = old.buildInputs ++ [ fontconfig ];
  })
