# labwc with winxp-wayland's patches (compositor/labwc/patches/), which let a theme draw the
# window frame from images as XP's visual styles do, report windows that want attention,
# deactivate the window when the desktop or Start menu takes the keyboard, put X11 menus above
# the taskbar, closing them on a press outside, and pass a window's corner and the pointer to
# commands, for the shell's window menu.
# The patches are written against this version: check them when nixpkgs updates labwc. It draws
# text with the patched Pango (pango.nix), as wide as XP's.
#
# Its wlroots is patched too, only for labwc: an urgent state in wlr-foreign-toplevel-management,
# which the shell shows as a flashing button (patches/wlroots-foreign-toplevel-urgent.patch), and
# cursors that invert the screen, as XP's I-beam does (patches/wlroots-cursor-invert.patch).
{
  labwc,
  pango,
  wlroots_0_20,
}:

let
  wlroots = wlroots_0_20.overrideAttrs (old: {
    patches = (old.patches or [ ]) ++ [
      ./patches/wlroots-foreign-toplevel-urgent.patch
      ./patches/wlroots-cursor-invert.patch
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
    ];
  })
