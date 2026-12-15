# winxp-wayland — plan

A Wayland desktop environment that looks, sounds and feels like Windows XP.

## Decisions

| Topic | Decision |
|---|---|
| Target distro | NixOS, via a flake: package, NixOS module (`programs.winxp-wayland`), dev shell, test VM (`flake.nix`, `nix/`). Pinned to nixos-26.11 |
| Compositor | labwc (stacking, wlroots, server-side decorations) |
| Shell (taskbar, Start menu, dialogs) | One Rust + GTK4 app using gtk4-layer-shell (`shell/`) |
| Fidelity | Pixel-perfect is the goal. Where labwc's theme format can't reach it (title-bar bitmaps), patch labwc and carry the patch in `compositor/labwc/patches/` |
| Repo visibility | Public, so **no Microsoft assets are committed**. See "Assets" below |

## Repo layout

Folders marked *(planned)* don't exist yet; create them when their phase starts.

```
session/               winxp.desktop (wayland-sessions entry) + winxp-session launcher
compositor/labwc/      rc.xml, menu.xml, autostart, environment
themes/labwc/          title bars/borders: Luna-Blue (later Olive, Silver, Classic)
themes/{gtk,qt,icons,cursors,fonts}/   (planned)
shell/                 Rust GTK4 app: taskbar, Start menu, tray, clock, Run/Turn Off dialogs
desktop/               desktop icons layer (planned)
sounds/winxp/          freedesktop sound theme (+ event daemon, later)
greeter/  plymouth/  lock/   (planned)
assets/                original look-alike artwork only (planned)
tools/                 extract-assets (pulls originals from the user's own XP media), pe-bitmap.py, find-icon.py, generators
flake.nix, nix/        package.nix, module.nix (NixOS module), vm.nix (test VM)
dev/                   nested-run script, NixOS test VM launcher, XP reference VM
extracted/             git-ignored: the user's XP ISO, extracted assets, reference screenshots
```

## Assets

The Luna artwork, Bliss, system sounds, Tahoma, cursors and icons are Microsoft copyright.

- The repo ships **original recreations** (for example, the title-bar button SVGs from `tools/gen-titlebar-buttons.py`).
- `tools/extract-assets` copies the real files from the user's own XP install or ISO into the git-ignored `extracted/share/`, or with `--to` into any folder.
- That includes **Luna theme bitmaps** (`winxp/luna/`), read out of `luna.msstyles` and `explorer.exe` by `tools/pe-bitmap.py` and fitted to their final size as XP draws them. `shell/src/luna.rs` uses them when present; `shell/data/style.css` has CSS look-alikes.
- And an **icon theme** (`icons/winxp/`) of `shell32.dll` icons, each matched to the one XP shows by `tools/find-icon.py`. The shell uses it when present, else Adwaita's icons.
- **They never enter the package or the Nix store** (world-readable, and can be pushed to binary caches). `winxp-session` reads them at runtime from `$WINXP_ASSETS`, searching them before the look-alikes via `XDG_DATA_DIRS`, and adds their fonts to fontconfig. On NixOS this is `programs.winxp-wayland.assetsDir`, default `/var/lib/winxp-wayland/assets`. The test VM mounts `extracted/share` there.

## Status (2026-12-15)

**Phase 1, in progress.** The session runs in the test VM. Work on the desktop with `dev/vm/run.sh` and `dev/vm/ctl` (screenshots, input, `reload`); see dev/vm/README.md.

| Piece | State |
|---|---|
| Taskbar (`shell/`) | **Matches XP pixel for pixel** with extracted Luna bitmaps: bar, Start button and its states, flag, tray, clock position. Only the "start" glyphs differ (FreeType vs GDI). No task list or tray icons yet. |
| Start menu (`shell/src/start_menu.rs`) | **Layout and Luna bitmaps match XP** at the pixel level: user pane, both columns, separators, All Programs and its hover, log-off bar. All Programs cascades like XP's (placement, 400 ms hover delay, frame and colors from Luna), with programs filed into XP-style folders by their desktop categories. The keyboard works as in XP: arrows, mnemonics and letters, Enter, Escape one level at a time; mnemonics underlined only when opened from the keyboard. The most-used list counts programs started from the shell (`$XDG_STATE_HOME/winxp-wayland/programs`) and shows six, topped up with default apps as XP's starter entries are. Without `~/.face`, the user picture is one of XP's account pictures, fixed per user name. With extracted icons, the places and All Programs folders show XP's, pixel for pixel. Still missing: columns for menus taller than the screen, My Recent Documents, look-alike icons for when nothing is extracted. |
| Run and Turn Off dialogs | Work, but rough. |
| Window frames (`themes/labwc/Luna-Blue/`) | Load and look roughly right. Colors and sizes are first guesses, never compared with XP. |
| Session, module, portals | Work: `winxp-session.target` brings up `graphical-session.target` for each session. |
| `tools/extract-assets` | Works on XP Pro SP3: 41 assets, the taskbar and Start panel bitmaps, the account pictures and the Start menu's icons. `extracted/share/` is populated. |
| `dev/nested.sh` | Untested; may need `WLR_RENDERER=pixman` under WSLg. |
| `sounds/winxp/` | Nothing selects the theme yet: set `gtk-sound-theme-name`. |

**Next steps, in order:**
1. Tall All Programs menus: give the test VM a few hundred fake programs (generated `.desktop` files, some folders deep and wide), then make a menu taller than the screen split into columns as XP's does, and check against XP with as many entries.
2. Window frames: compare with XP and tune the labwc theme.
3. Taskbar task list via `zwlr_foreign_toplevel_management_v1`. See "Known gaps".
4. Clock format from the locale (XP follows it; ours is hard-coded 12-hour).
5. A NixOS VM test that boots the session and takes a screenshot, so `nix flake check` catches a session that doesn't start.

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

## Reference values

Don't guess Luna's sizes, colors or fonts: `luna.msstyles` holds them in its INI text (`SizingMargins`, `ContentMargins`, `Font`, `TextColor` …), and `dev/vm/xp.sh screenshot` shows the result. See CLAUDE.md for how to read both.
