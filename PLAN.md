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
compositor/labwc/      rc.xml, menu.xml, autostart, environment; patches/ for labwc (nix/labwc.nix)
themes/labwc/          title bars/borders: Luna-Blue (later Olive, Silver, Classic)
themes/{gtk,qt,icons,cursors,fonts}/   (planned)
shell/                 Rust GTK4 app: taskbar, Start menu, tray, clock, Run/Turn Off dialogs
desktop/               desktop icons layer (planned)
sounds/winxp/          freedesktop sound theme (+ event daemon, later)
greeter/  plymouth/  lock/   (planned)
assets/                original look-alike artwork only (planned)
tools/                 extract-assets (pulls originals from the user's own XP media), pe-bitmap.py, find-icon.py, gasp-fontconfig.py, generators; screen-diff.py, fit-stretch.py, text-width.py for measuring against XP
flake.nix, nix/        shell.nix (Rust shell, crane), package.nix (data + wrappers), module.nix, vm.nix (test VM), labwc.nix and pango.nix (patched; patches/ for Pango and labwc's wlroots)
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

## Status (2026-12-16)

**Phase 1, in progress.** The session runs in the test VM. Work on the desktop with `dev/vm/run.sh` and `dev/vm/ctl` (screenshots, input, `reload`, and `tree` for the shell's widget geometry); see dev/vm/README.md.

| Piece | State |
|---|---|
| Taskbar (`shell/`) | **Matches XP pixel for pixel** with extracted Luna bitmaps: bar, Start button and its states, flag, tray, clock position. The tray's middle is stretched without smoothing (`shell/src/stretched.rs`): GTK blurs scaled CSS backgrounds. Only the "start" glyphs differ (FreeType vs GDI). The task list (`shell/src/tasks.rs`, windows from labwc over `zwlr_foreign_toplevel_management_v1` in `toplevels.rs`) matches XP too: Luna's button frames in all states, widths (160px, then the band split evenly), icon and text positions, text cut with "..." where XP cuts it, click to activate, minimize or restore. Right-click opens the window menu (`shell/src/popup_menu.rs`, XP's flat menus), matching XP's pixel for pixel in size, items, glyphs, colors and shadow, and working: Restore, Minimize, Maximize, Close, by mouse or mnemonic. It differs in: Move and Size are always disabled (labwc gives clients no way to start them); bold text (Close) has 1px narrower glyphs than GDI's Tahoma Bold, with the same advances; no mnemonic underlines, as it only opens from the mouse. Unchecked against XP: that right-click brings the window forward, and the menu's place, bottom-left at the pointer. A program's windows sit together and, as in XP, are grouped when the buttons would get narrower than 109px (measured with `xp.sh probe items`), the program with the most windows first (unchecked against XP), and ungrouped when there's room again. XP doesn't ungroup then: its group stayed when the band widened back to 109px a button and when windows closed down to three (176px each), and went at two; its rule is unmeasured. The group's button (bold gold count, name, arrow; checked when one of its windows is active, hot-checked while its menu is open) and its menu (`shell/src/group_menu.rs`: Luna's tiled frame, newest window at the top, titles without " - " and the name, XP's width rules, hot and pressed items, the menu shadow) match XP pixel for pixel, but for the bold count's 1px-narrower glyphs and the shadow's rounding. Its right-click menu matches XP's, with Cascade and the Tiles disabled (labwc offers no way to arrange windows); Minimize Group and Close Group work. A group's name is its desktop entry's Name (XP: the program's file description). Text is unkerned everywhere, as GDI draws it (`fontfeatures` in winxp-session's fontconfig). A window that wants attention flashes its button, and its group's, as XP's do when it refuses a program focus: Luna's flash bitmap, pixel for pixel, lit for 690 ms and plain for 490 ms three times, then lit until the window is activated (timed against XP). labwc marks a window urgent when it refuses an xdg-activation request (no valid seat) or an X11 window demands attention (`compositor/labwc/patches/urgent.patch`), and reports it as an extra foreign-toplevel state, 0x5850, which the protocol lacks (`nix/patches/wlroots-foreign-toplevel-urgent.patch`, wlroots patched for labwc only). Unchecked against XP: a lit button under the pointer, and a lit group with an active window (we offset its content as checked). Not yet: a flashing window's item in the group menu (Luna's `FlashButtonGroupMenu`), XP's yellow tooltips (GTK's dark ones show); the look-alike group menu (no assets) is untested. The clock follows the locale as XP's does: the short time without seconds, from glibc's `T_FMT` (`shell/src/clock.rs`); its window is the text plus 6px each side, as XP's. In en_GB, as the reference XP and the test VM run, it matches XP's pixel for pixel (`tools/compare clock`), but for the tray's background, stretched over less width than XP's. The tooltip's long date is built from the short date's order (glibc has none): right for English locales, unchecked against XP's tooltip. No tray icons yet. |
| Start menu (`shell/src/start_menu.rs`) | **Layout and Luna bitmaps match XP** at the pixel level: user pane, both columns, separators, All Programs and its hover, log-off bar. All Programs cascades like XP's (placement, 400 ms hover delay, frame, colors and drop shadow), with programs filed into XP-style folders by their desktop categories. Menus taller than the screen split into columns exactly as XP's do (`shell/src/columns.rs`), checked with `dev/vm/fake-apps` against XP with as many shortcuts. Text is as wide as XP's, glyph for glyph (see Window frames for the Pango patch), and solid like XP's; labels in both columns sit where XP's do; All Programs and the log-off buttons line up with XP's. The keyboard works as in XP: arrows, mnemonics and letters, Enter, Escape one level at a time; mnemonics underlined only when opened from the keyboard. The most-used list counts programs started from the shell (`$XDG_STATE_HOME/winxp-wayland/programs`) and shows six, topped up with default apps as XP's starter entries are. Without `~/.face`, the user picture is one of XP's account pictures, fixed per user name. With extracted icons, the places and All Programs folders show XP's, pixel for pixel. Mnemonic underlines are drawn as XP's DrawText draws them, 1px thick, one row below the baseline, through descenders, as wide as the glyph's advance, whatever the font's underline metrics (measured with `xp.sh probe text` from 8px to 40px in four fonts; `nix/patches/pango-mnemonic-underline.patch`): opened from the keyboard, All Programs, Control Panel and the log-off bar match XP's pixel for pixel. Still missing: My Recent Documents, look-alike icons for when nothing is extracted. |
| Run and Turn Off dialogs | Work, but rough. |
| Window frames (`themes/labwc/Luna-Blue/`) | **Match XP pixel for pixel** with extracted assets, active, inactive and maximized: border, caption, caption buttons, icon, title position and its shadow. Hovered buttons use Luna's hot bitmaps, unchecked against XP. labwc is patched: `frame-images.patch` draws a frame from images, which `tools/extract-assets` cuts from Luna's bitmaps as XP fits them; `caption.patch` lays text out like GDI (whole-pixel glyphs) and adds theme keys for the title's shadow and offset and the icon's size and position. The session renders fonts like XP (full hinting, FreeType's v35 interpreter). Text is as wide as XP's everywhere: Pango is patched (`nix/patches/pango-hinted-advances.patch`, used by labwc and the shell) to take glyph advances from the hinted font, GDI's `hdmx` widths, so titles, task buttons and menus place each glyph where XP does. Text is smoothed only where each font's `gasp` table allows, as XP's standard smoothing does: `tools/gasp-fontconfig.py` turns the tables into fontconfig rules (`fonts/winxp/gasp.conf`, included by `winxp-session`), so 8pt Tahoma (menus, task buttons) is solid and the 13px Trebuchet title grey, pixel for pixel as in XP. Still differ: 1-level rounding on semi-transparent button and icon edges, and no pressed button state (labwc has none). Without assets, labwc draws gradients. |
| Session, module, portals | Work: `winxp-session.target` brings up `graphical-session.target` for each session. |
| `tools/extract-assets` | Works on XP Pro SP3: 41 assets, the fonts' `gasp.conf`, the taskbar, task group menu and Start panel bitmaps, the account pictures and the Start menu's icons. `extracted/share/` is populated. |
| `dev/vm/xp.sh probe` | Works: XP's window tree and rects, system metrics, parameters, colors, and every theme property of a class, part and state , the items inside toolbars, list views and popup menus (task buttons, tray icons, Start menu entries, menu items), and GDI's text metrics, advances, ink and mnemonic underline for any font (`dev/vm/xp-probe/probe.c`, autorun from a CD image, answers over COM1). Its advances agree with `tools/text-width.py`. `locale` shows it runs en-GB ("HH:mm:ss", long date "dd MMMM yyyy"). |
| `tools/compare` | Works: plays a scene (`tools/scenes/`) on both VMs and diffs its boxes. `taskbar`: the empty task band matches; the Start button differs in its glyphs and, by 1 level, the flag (x 10–35). `clock`: the text matches. `start-menu`: the log-off bar differs only in its two icons, mostly by 1 level; the other boxes hold each VM's own programs and user. |
| `dev/nested.sh` | Untested; may need `WLR_RENDERER=pixman` under WSLg. |
| `sounds/winxp/` | Nothing selects the theme yet: set `gtk-sound-theme-name`. |

**Next steps, in order:**
1. A NixOS VM test that boots the session and takes a screenshot, so `nix flake check` catches a session that doesn't start.

## Phases

1. **Base, mostly stock tools.** Session entry, labwc config and the Luna-Blue theme, wallpaper, fonts, GTK and Qt themes, a startup sound.
2. **Shell.** Taskbar (wlr-foreign-toplevel), Start menu, tray (StatusNotifierItem), clock, quick launch.
3. **Sound.** Sound theme plus an event daemon for logon, logoff, shutdown, device and battery events.
4. **Boot and login.** greetd greeter (Welcome screen), Plymouth, lock screen, Turn Off dialog with the grayscale fade.
5. **Polish.** Balloon tips, animations, screensavers, first-run tour.

## Known gaps and risks

- **Patched labwc and Pango.** Our patches (`compositor/labwc/patches/`, `nix/patches/`) are written against labwc 0.20.2 and Pango 1.58.2. Check them, and port them if needed, whenever nixpkgs updates either.
- **libadwaita apps** ignore GTK themes. Prefer non-libadwaita defaults.
- **Balloon tips** need precise positioning relative to tray icons, so the shell should own notifications rather than using mako.

## Reference values

Don't guess Luna's sizes, colors or fonts: `luna.msstyles` holds them in its INI text (`SizingMargins`, `ContentMargins`, `Font`, `TextColor` …), and `dev/vm/xp.sh screenshot` shows the result. See CLAUDE.md for how to read both.
