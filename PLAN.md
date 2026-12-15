# winxp-wayland — plan

A Wayland desktop environment that looks, sounds and feels like Windows XP.

## Decisions

| Topic | Decision |
|---|---|
| Target distro | NixOS, via a flake: package, NixOS module (`programs.winxp-wayland`), dev shell, test VM (`flake.nix`, `nix/`). Pinned to nixos-26.11. Moved from Arch on 2026-12-15, inspired by PureDarwin |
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
tools/                 extract-assets (pulls originals from the user's own XP media), generators
flake.nix, nix/        package.nix, module.nix (NixOS module), vm.nix (test VM)
dev/                   nested-run script, NixOS test VM launcher, XP reference VM
extracted/             git-ignored: the user's XP ISO, extracted assets, reference screenshots
```

## Assets

The Luna artwork, Bliss, system sounds, Tahoma, cursors and icons are Microsoft copyright.

- The repo ships **original recreations** (for example, the title-bar button SVGs from `tools/gen-titlebar-buttons.py`).
- `tools/extract-assets` copies the real files from the user's own XP install or ISO into the git-ignored `extracted/share/`, or with `--to` into any folder.
- **They never enter the package or the Nix store** (world-readable, and can be pushed to binary caches). `winxp-session` reads them at runtime from `$WINXP_ASSETS`, searching them before the look-alikes via `XDG_DATA_DIRS`, and adds their fonts to fontconfig. On NixOS this is `programs.winxp-wayland.assetsDir`, default `/var/lib/winxp-wayland/assets`. The test VM mounts `extracted/share` there.

## Status (2026-12-15)

**Phase 1, in progress.** **The session runs in the test VM** (2026-12-15): Bliss, the taskbar, the Start menu, the Run dialog and Luna title bars all work. First impressions: the taskbar and Start button are flat, the Start button has no logo, Start menu items are centered with no icons and its bottom-left corner is broken, and open windows don't show on the taskbar (no task list yet).

Moved from Arch to Nix on 2026-12-15. Nix is installed on the host, with flakes enabled in `~/.config/nix/nix.conf`.

**Iterating on the desktop:** `dev/vm/run.sh --headless`, then `dev/vm/ctl` for screenshots, mouse, keys and `ctl reload` (an incremental rebuild and session restart, no reboot). See dev/vm/README.md.

| Piece | State |
|---|---|
| `flake.nix`, `nix/package.nix` | `nix build` and `nix flake check` pass: the package builds, `cargo fmt --check` and clippy `-D warnings` pass, and the VM's NixOS system builds. |
| `nix/module.nix`, `session/winxp-session.target` | Boots in the VM. autostart starts `winxp-session.target`, which brings up `graphical-session.target` and the portals, fresh for each session. |
| `nix/vm.nix`, `dev/vm/run.sh` | Boots under WSL2, and virtiofsd sharing works (its "file handles" warnings are harmless). |
| `dev/vm/ctl` | Works: screenshots, clicks, typing and `reload` (about 5 s) all tested. |
| `shell/` (taskbar, Start menu, clock, Run and Turn Off dialogs) | Compiles cleanly. Never run. The task list and tray are empty placeholders. |
| `compositor/labwc/`, `themes/labwc/Luna-Blue/` | Every key checked against the docs for labwc 0.20.3. nixos-26.11 ships 0.20.2; the docs diff only adds keys we don't use. Never loaded by labwc. Colors and sizes are first guesses. |
| `session/winxp-session` | Now also finds assets via `$WINXP_ASSETS` (see "Assets"). Never run. |
| `tools/extract-assets` | Works on XP Pro SP3: all 41 assets. The user has already run it, so `extracted/share/` is populated. Gained `--to`. |
| `dev/vm/xp.sh` (XP reference VM) | Works. XP is installed in `dev/vm/images/xp.qcow2`, and `xp.sh screenshot` works. |
| `dev/nested.sh` | Untested. Now runs `winxp-session` from `build/stage` inside `nix develop`. Nix's Mesa may not find WSLg's GPU, so expect to need `WLR_RENDERER=pixman`. |
| `sounds/winxp/` | Theme definition only. Real sounds come from the extracted assets. Nothing selects the theme yet: set `gtk-sound-theme-name`. |

**Next steps, in order:**
1. Look at the session (`ctl screenshot`) and fix what's broken.
2. Compare against XP (`dev/vm/xp.sh screenshot`) and tune the Luna theme and the shell's CSS.
3. Taskbar task list via `zwlr_foreign_toplevel_management_v1`. See "Known gaps".
4. Consider a NixOS VM test (`pkgs.testers.runNixOSTest`) that boots the session headlessly and takes a screenshot, so `nix flake check` catches a session that doesn't start.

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
