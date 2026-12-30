# winxp-wayland: plan

What to work on, in order. The `next` skill says how to pick a task up and record it; `tools/plan` lists the queue, and `tools/plan show TASK` prints one task.

## Queue

A task is about one session. The first one is next, unless the user names another. Its items are in its area's file in `plan/`.

### 1. The desktop does what XP's does

1. [zip-files](plan/desktop.md#zip-files): a ZIP file's menu, and the Extraction Wizard
2. [open-with-dialog](plan/desktop.md#open-with-dialog): Choose Program, and opening a type nobody knows
3. [desktop-run-as](plan/desktop.md#desktop-run-as): Run as and Pin to Start menu
4. [photo-printing](plan/desktop.md#photo-printing): Print on pictures
5. [send-pictures](plan/desktop.md#send-pictures): Mail Recipient on pictures and folders, and Send To's own folder
6. [desktop-undo](plan/desktop.md#desktop-undo): Undo, in the menu and with Ctrl+Z
7. [desktop-item-menus](plan/desktop.md#desktop-item-menus): mixed selections, and the menus' rare cases
8. [desktop-drag](plan/desktop.md#desktop-drag): drops from other programs, XP's drag cursors, dragging several icons
9. [desktop-view-options](plan/desktop.md#desktop-view-options): Align to Grid, Show Desktop Icons, which icons show, deleting XP's own
10. [desktop-properties](plan/desktop.md#desktop-properties): Properties, and the menus' system tools
11. [infotips](plan/desktop.md#infotips): on the desktop and in My Recent Documents
12. [desktop-file-types](plan/desktop.md#desktop-file-types): extensions, type names and icons by XP's rules
13. [desktop-paste-rare](plan/desktop.md#desktop-paste-rare): pasting's and deleting's rare cases
14. [desktop-keys](plan/desktop.md#desktop-keys): the keyboard and the focused icon
15. [desktop-arrange](plan/desktop.md#desktop-arrange): Auto Arrange's and placement's rare cases

### 2. The taskbar and windows are complete

1. [dialog-frames](plan/windows.md#dialog-frames): Help and Close alone on dialogs
2. [window-commands](plan/windows.md#window-commands): Move, Size, Cascade and Tile
3. [caption-buttons](plan/windows.md#caption-buttons): pressed and hovered
4. [quick-launch](plan/taskbar.md#quick-launch): Quick Launch, Toolbars, Show the Desktop
5. [taskbar-options](plan/taskbar.md#taskbar-options): auto-hide, lock, group and clock settings, and the menus' tools
6. [balloon-tips](plan/taskbar.md#balloon-tips): notifications as XP's balloons
7. [tray-system-icons](plan/taskbar.md#tray-system-icons): Volume, network, Safely Remove Hardware
8. [start-recent](plan/start-menu.md#start-recent): My Recent Documents' menus and rare cases
9. [run-dialog](plan/dialogs.md#run-dialog): its list, Browse, and what opens a URL
10. [task-groups](plan/taskbar.md#task-groups): flashing in the group menu, which group splits
11. [switcher](plan/windows.md#switcher): Alt+Tab's rare cases
12. [tray-behaviour](plan/taskbar.md#tray-behaviour): the tray's rare cases
13. [customize-notifications](plan/taskbar.md#customize-notifications): the dialog's rare cases
14. [tray-x11](plan/taskbar.md#tray-x11): X11 icons without alpha, and Wine's
15. [start-classic](plan/start-menu.md#start-classic): the classic Start menu and the Customize dialogs

### 3. It sounds like XP

1. [sounds](plan/session.md#sounds): the shell plays every event's sound

### 4. Boot and login

1. [turn-off-fade](plan/dialogs.md#turn-off-fade): the screen fades to grey
2. [turn-off](plan/dialogs.md#turn-off): Hibernate, balloon tips, keys and pressed buttons
3. [greeter](plan/session.md#greeter): the Welcome screen, through greetd
4. [lock-screen](plan/session.md#lock-screen)
5. [boot-screen](plan/session.md#boot-screen): Plymouth

### 5. Programs look like XP's

1. [text-smoothing](plan/session.md#text-smoothing): dark text as light as GDI's
2. [gtk-fixes](plan/gtk.md#gtk-fixes): the differences CSS can reach
3. [gtk-states](plan/gtk.md#gtk-states): pressed, hot and focused
4. [gtk-widgets](plan/gtk.md#gtk-widgets): lists, GTK 3's combo boxes and notebooks, the rest
5. [qt-focus-cues](plan/qt.md#qt-focus-cues): access keys and focus hidden until the keyboard is used
6. [qt-fixes](plan/qt.md#qt-fixes): the differences the style can reach
7. [qt-inputs](plan/qt.md#qt-inputs): buttons, edits, spin boxes, sliders, combo boxes, bars
8. [qt-menus-toolbars](plan/qt.md#qt-menus-toolbars): menus, tool bars, tooltips
9. [qt-views](plan/qt.md#qt-views): lists, trees, tables, headers
10. [qt-tabs](plan/qt.md#qt-tabs): the rest of their states
11. [qt-mirrored](plan/qt.md#qt-mirrored): right-to-left

### 6. Polish

1. [look-alikes](plan/session.md#look-alikes): the session without Microsoft's assets
2. [animations](plan/session.md#animations): menus fade in
3. [clock-locales](plan/taskbar.md#clock-locales): the long date in every language
4. [cursors](plan/session.md#cursors): the cross, and hardware cursors
5. [colour-schemes](plan/session.md#colour-schemes): Olive, Silver, Classic
6. [screensavers](plan/session.md#screensavers)
7. [tour](plan/session.md#tour): the first-run tour

## How `plan/` is written

One file per area. It starts with where the code and scenes are and what works; anything it doesn't list matches XP. Then:

- **Tasks:** a `###` heading each, named as in the queue, perhaps a note, and one line per item. An item starts with its kind:
  - **build**: XP has it, we don't.
  - **fix**: ours differs, and can be made to match.
  - **check**: not yet compared with XP. "Ours:" says what we do meanwhile.
  - **ask**: the user decides.
- **Accepted:** differences we leave, each with its size and reason: a limit of what we build on, an accident of XP's not worth copying, or rounding. A nonzero diff that's neither here nor in a task is a new finding.

Finished items are deleted, not ticked: git has the history. A task's `Needs:` line names the tasks to do first. `tools/plan check` (in `nix flake check`) holds the files to this.

## Decisions

| Topic | Decision |
|---|---|
| Target distro | NixOS, via a flake: package, NixOS module (`programs.winxp-wayland`), dev shell, test VM. Pinned to nixos-26.11 |
| Compositor | labwc (stacking, wlroots, server-side decorations) |
| Shell | One Rust + GTK4 app using gtk4-layer-shell (`shell/`) |
| Fidelity | Pixel-perfect is the goal. Where a stock component can't reach it, patch it and carry the patch: labwc, its wlroots, Pango and Qt |
| Shortcuts | Symbolic links, which every program follows; a program's is its launcher copied; to what has no path (the Recycle Bin), a desktop entry of type Link |
| Notifications | The shell owns them, not mako: balloons point at tray icons |
| Repo visibility | Public, so **no Microsoft assets are committed**, nor put in the Nix store: the session reads them at runtime (README.md) |

## Risks

- **The patches** are written against labwc 0.20.2, wlroots 0.20.2, Pango 1.58.2 and Qt 6.12.1. Check them whenever nixpkgs updates any of them.
- **libadwaita apps** ignore GTK themes. Prefer non-libadwaita defaults.
- **The patched Pango and Qt replace nixpkgs' system-wide** (`system.replaceDependencies` in the module): each system build rewrites every store path that depends on them, which costs disk and build time but compiles only the two themselves (qtbase is a long build, once per nixpkgs update). Programs outside the system closure (`nix shell`, profiles) keep the stock ones.
