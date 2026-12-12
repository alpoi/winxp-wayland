# winxp-wayland — plan

A Wayland desktop environment that looks, sounds and feels like Windows XP.

## Decisions

| Topic | Decision |
|---|---|
| Target distro | Arch Linux (PKGBUILD in `install/`) |
| Compositor | labwc (stacking, wlroots, server-side decorations) |
| Shell (taskbar, Start menu, dialogs) | One Rust + GTK4 app using gtk4-layer-shell (`shell/`) |
| Fidelity | Pixel-perfect is the goal. Where labwc's theme format can't reach it (title-bar bitmaps), patch labwc and carry the patch in `compositor/labwc/patches/` |
| Repo visibility | Public, so **no Microsoft assets are committed**. See "Assets" below |

## Repo layout

```
session/               winxp.desktop (wayland-sessions entry) + winxp-session launcher
compositor/labwc/      rc.xml, menu.xml, autostart, environment
themes/labwc/          title bars/borders: Luna-Blue (later Olive, Silver, Classic)
themes/{gtk,qt,icons,cursors,fonts}/
shell/                 Rust GTK4 app: taskbar, Start menu, tray, clock, Run/Turn Off dialogs
desktop/               desktop icons layer
sounds/winxp/          freedesktop sound theme (+ event daemon, later)
greeter/  plymouth/  lock/
assets/                original look-alike artwork only
tools/                 extract-assets (pulls originals from the user's own XP media), generators
install/               PKGBUILD
dev/                   nested-run script + QEMU test VM scripts
```

## Assets

The Luna artwork, Bliss, system sounds, Tahoma, cursors and icons are Microsoft copyright.

- The repo ships **original recreations** (for example, the title-bar button SVGs from `tools/gen-titlebar-buttons.py`).
- `tools/extract-assets` copies the real files from the user's own XP install or ISO into the git-ignored `extracted/share/`. `make install-data` (and so the package) installs them over the look-alikes when present.

## Phases

1. **Base, mostly stock tools.** Session entry, labwc config and the Luna-Blue theme, wallpaper, fonts, GTK and Qt themes, a startup sound.
2. **Shell.** Taskbar (wlr-foreign-toplevel), Start menu, tray (StatusNotifierItem), clock, quick launch.
3. **Sound.** Sound theme plus an event daemon for logon, logoff, shutdown, device and battery events.
4. **Boot and login.** greetd greeter (Welcome screen), Plymouth, lock screen, Turn Off dialog with the grayscale fade.
5. **Polish.** Balloon tips, animations, screensavers, first-run tour.

## Known gaps and risks

- **labwc title bars** support colors and gradients, not bitmaps. Pixel-perfect Luna caption bars need a labwc patch, or a custom decoration renderer, adding image-based titlebar backgrounds.
- **libadwaita apps** ignore GTK themes. Prefer non-libadwaita defaults.
- **Taskbar task list** needs `zwlr_foreign_toplevel_management_v1`. labwc supports it, but gtk4-rs has no binding, so the shell needs a `wayland-client` side connection for it.
- **Balloon tips** need precise positioning relative to tray icons, so the shell should own notifications rather than using mako.

## Reference values (Luna Blue)

| Element | Value |
|---|---|
| Caption height | 30 px incl. frame; buttons 21×21 |
| Frame | 4 px (active `#0831D9`) |
| Window face | `#ECE9D8` |
| Taskbar | 30 px, `#245EDC` gradient |
| Start button | green, `#3C8D2E` → `#45A33A` |
| Caption font | Trebuchet MS Bold 10pt, white, shadow `#0A1883` |
| UI font | Tahoma 8pt |
