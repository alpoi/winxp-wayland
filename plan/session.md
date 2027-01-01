# Session: sound, login, cursors, text, look-alikes

Code: `session/`, `sounds/winxp/`, `nix/module.nix`, `tools/extract-assets`, `tools/xcursor.py`.

Works: the session, module and portals; the Startup sound at logon; XP's default cursors, the I-beam and cross inverting the screen (`nix/patches/wlroots-cursor-invert.patch`; checked with `tools/cursor-diff.py` in labwc, GTK 4, GTK 3 and Xwayland); text as wide and as high as XP's; `tools/extract-assets`, on XP Pro SP3.

Xwayland always runs, held by `winxp-xembed`, whose XSETTINGS make GTK 3 programs draw there as on Wayland (`gtk-test --gtk 3 find` pixel for pixel; `gtk-test --gtk 3 settings` differs only in the backends' own im-module, dialogs-use-header and shell-shows-desktop).

## Tasks

### sounds

- **build** The shell plays the session's sounds itself, naming the `winxp` theme, in place of `canberra-gtk-play` (autostart's, message boxes' and the Recycle Bin's), so they depend on neither GTK 3 nor GSettings.
- **build** The Shutdown sound on log off, as XP; ours plays nothing.
- **build** The other events: shutdown, device and battery.
- **build** A theme's sounds, and its pointers (ours leaves both alone: `themes.rs`), which XP's files name.

### greeter

- **build** A greetd greeter: XP's Welcome screen.

### lock-screen

- **build** The lock screen.
- **build** Display Properties' Screen Saver: On resume, password protect (ours: disabled), which locks once the saver ends (`screen_saver.rs`).

### boot-screen

- **build** A Plymouth theme: XP's boot screen.

### text-smoothing

- **fix** The task switcher's title: XP's edge pixels are lighter, by up to 80 levels, as if its coverage were about squared (gamma-corrected) for dark text on a light background, where FreeType's is linear. The white titles in Appearance's preview are bolder in XP, by up to 99 levels (scene `display-appearance`). Likely so wherever smoothed dark text sits on a light background.

### look-alikes

Run the session without `$WINXP_ASSETS`.

- **build** The Start menu's icons, the cursors, the sounds and GTK's progress bars have no look-alike at all; GTK's scroll bars have no arrows; the Windows XP screen saver has no logo, so it's black.
- **build** An icon theme: the session installs none (nor Adwaita, which the extracted theme inherits). The desktop is untested without one; the switcher uses the icon theme's icons.
- **check** The taskbar's group menu, chevron and drop-down list button; Turn Off's background and buttons; GTK's notebook. Look-alikes, untested.
- **build** The progress dialog's animations: without the assets it has none. Its bar is a look-alike, untested.
- **check** Taskbar and Start Menu Properties: empty previews, as Appearance's (its windows have only their titles), and look-alike corners on its group boxes.
- **check** What else falls back: labwc draws gradients for frames; GTK's buttons, check boxes, radios and combo boxes' buttons are look-alikes; the switcher's title takes whatever font stands in for Trebuchet MS; Qt has the Windows style's classic controls in XP's colours, scroll bars 17px wide.

### animations

- **build** Menus fade in (MenuFade); Qt's open at once. With it, Effects' transition effect, Fade or Scroll, or none (`effects.rs`; ours: disabled, and clear).
- **check** Which of XP's other animations we lack.

### cursors

- **check** The cross's shadow (none, by the I-beam's rule) and its inverting (the I-beam's code).
- **check** The switch to and from a hardware cursor plane (the VM draws every cursor in software).

### colour-schemes

- **build** Olive, Silver and Classic, beside Luna-Blue, in Appearance's lists (`display_appearance.rs`; ours: Windows XP style and Default (blue) alone), with its preview of each. With Classic, Themes' Windows Classic, and the style a theme file names (`themes.rs`; ours leaves it out).

### screensavers

- **check** Whether XP's saver starts while a menu is open (ours does, and closes it). `xp.sh probe` turns XP's off until logoff, so it needs a way to turn it on again.
- **build** XP's other screen savers, in Display Properties' list with their Settings: 3D FlowerBox, 3D Flying Objects, 3D Pipes, 3D Text, Beziers, Marquee, My Pictures Slideshow, Mystify and Starfield (ours: Blank and Windows XP).

### tour

- **build** The first-run tour.

## Accepted

- Under wlroots' Vulkan renderer (`WLR_RENDERER=vulkan`, not the default) the I-beam and cross are black.
- CSS cursor names XP lacks show the arrow.
