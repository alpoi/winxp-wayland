# winxp-wayland: plan

What to work on, in order. The `next` skill says how to pick a task up and record it; `tools/plan` lists the queue, and `tools/plan show TASK` prints one task.

## Queue

A task is about one session. The first one is next, unless the user names another. Its items are in its area's file in `plan/`.

### 1. The desktop does what XP's does

1. [open-dialog-thumbnails](plan/dialogs.md#open-dialog-thumbnails): Thumbnails, as Display Properties' Browse opens
2. [open-dialog-groups](plan/dialogs.md#open-dialog-groups): My Computer's drives and folders in groups
3. [display-settings](plan/desktop.md#display-settings): the resolution
4. [display-screen-saver](plan/desktop.md#display-screen-saver): the screen savers
5. [color-dialog](plan/desktop.md#color-dialog): Other..., for the desktop's colour
6. [display-appearance](plan/desktop.md#display-appearance): schemes, font sizes and Effects
7. [display-themes](plan/desktop.md#display-themes): the whole look at once
8. [own-properties](plan/desktop.md#own-properties): My Computer's, My Documents', the Recycle Bin's
9. [desktop-right-drag](plan/desktop.md#desktop-right-drag): dragging with the right button, dropping text
10. [infotips](plan/desktop.md#infotips): on the desktop and in My Recent Documents
11. [open-dialog-menus](plan/dialogs.md#open-dialog-menus): right-clicking in it, and the names it suggests
12. [browse-item-menu](plan/desktop.md#browse-item-menu): right-clicking in Browse For Folder's tree
13. [search](plan/desktop.md#search): the menus' Search, as XP's Search Results
14. [desktop-file-types](plan/desktop.md#desktop-file-types): extensions, type names and icons by XP's rules
15. [desktop-cleanup](plan/desktop.md#desktop-cleanup): the Desktop Cleanup Wizard
16. [desktop-paste-rare](plan/desktop.md#desktop-paste-rare): pasting's and deleting's rare cases
17. [desktop-keys](plan/desktop.md#desktop-keys): the keyboard and the focused icon
18. [desktop-arrange](plan/desktop.md#desktop-arrange): Auto Arrange's and placement's rare cases
19. [file-properties-tabs](plan/desktop.md#file-properties-tabs): Summary and Customize, and the attributes' progress
20. [folder-sharing](plan/desktop.md#folder-sharing): Sharing and Security, through Samba
21. [network-drives](plan/desktop.md#network-drives): Map and Disconnect Network Drive

### 2. The taskbar and windows are complete

22. [dialog-frames](plan/windows.md#dialog-frames): Help and Close alone on dialogs
23. [window-commands](plan/windows.md#window-commands): Move, Size, Cascade and Tile
24. [caption-buttons](plan/windows.md#caption-buttons): pressed and hovered
25. [quick-launch](plan/taskbar.md#quick-launch): Quick Launch, Toolbars, Show the Desktop
26. [taskbar-options](plan/taskbar.md#taskbar-options): auto-hide, lock, group and clock settings, and the menus' tools
27. [balloon-tips](plan/taskbar.md#balloon-tips): notifications as XP's balloons
28. [tray-system-icons](plan/taskbar.md#tray-system-icons): Volume, network, Safely Remove Hardware
29. [start-recent](plan/start-menu.md#start-recent): My Recent Documents' menus and rare cases
30. [run-dialog](plan/dialogs.md#run-dialog): its list, Browse, and what opens a URL
31. [task-groups](plan/taskbar.md#task-groups): flashing in the group menu, which group splits
32. [switcher](plan/windows.md#switcher): Alt+Tab's rare cases
33. [tray-behaviour](plan/taskbar.md#tray-behaviour): the tray's rare cases
34. [customize-notifications](plan/taskbar.md#customize-notifications): the dialog's rare cases
35. [tray-x11](plan/taskbar.md#tray-x11): X11 icons without alpha, and Wine's
36. [start-classic](plan/start-menu.md#start-classic): the classic Start menu and the Customize dialogs

### 3. It sounds like XP

37. [sounds](plan/session.md#sounds): the shell plays every event's sound

### 4. Boot and login

38. [turn-off-fade](plan/dialogs.md#turn-off-fade): the screen fades to grey
39. [turn-off](plan/dialogs.md#turn-off): Hibernate, balloon tips, keys and pressed buttons
40. [greeter](plan/session.md#greeter): the Welcome screen, through greetd
41. [lock-screen](plan/session.md#lock-screen)
42. [boot-screen](plan/session.md#boot-screen): Plymouth

### 5. Programs look like XP's

43. [text-smoothing](plan/session.md#text-smoothing): dark text as light as GDI's
44. [gtk-states](plan/gtk.md#gtk-states): pressed, hot and focused
45. [gtk-widgets](plan/gtk.md#gtk-widgets): lists, GTK 3's combo boxes and notebooks, the rest
46. [qt-focus-cues](plan/qt.md#qt-focus-cues): access keys and focus hidden until the keyboard is used
47. [qt-fixes](plan/qt.md#qt-fixes): the differences the style can reach
48. [qt-inputs](plan/qt.md#qt-inputs): buttons, edits, spin boxes, sliders, combo boxes, bars
49. [qt-menus-toolbars](plan/qt.md#qt-menus-toolbars): menus, tool bars, tooltips
50. [qt-views](plan/qt.md#qt-views): lists, trees, tables, headers
51. [qt-tabs](plan/qt.md#qt-tabs): the rest of their states
52. [qt-mirrored](plan/qt.md#qt-mirrored): right-to-left

### 6. Polish

53. [look-alikes](plan/session.md#look-alikes): the session without Microsoft's assets
54. [animations](plan/session.md#animations): menus fade in
55. [clock-locales](plan/taskbar.md#clock-locales): the long date in every language
56. [cursors](plan/session.md#cursors): the cross, and hardware cursors
57. [colour-schemes](plan/session.md#colour-schemes): Olive, Silver, Classic
58. [screensavers](plan/session.md#screensavers)
59. [tour](plan/session.md#tour): the first-run tour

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
| Shortcuts | Symbolic links, which every program follows; a program's is its launcher copied; to what has no path (the Recycle Bin), or with a comment, an icon or a hot key of its own or Run set, a desktop entry of type Link |
| Notifications | The shell owns them, not mako: balloons point at tray icons |
| Repo visibility | Public, so **no Microsoft assets are committed**, nor put in the Nix store: the session reads them at runtime (README.md) |

## Risks

- **The patches** are written against labwc 0.20.2, wlroots 0.20.2, Pango 1.58.2 and Qt 6.12.1. Check them whenever nixpkgs updates any of them.
- **libadwaita apps** ignore GTK themes. Prefer non-libadwaita defaults.
- **The patched Pango and Qt replace nixpkgs' system-wide** (`system.replaceDependencies` in the module): each system build rewrites every store path that depends on them, which costs disk and build time but compiles only the two themselves (qtbase is a long build, once per nixpkgs update). Programs outside the system closure (`nix shell`, profiles) keep the stock ones.
