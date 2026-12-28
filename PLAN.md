# winxp-wayland — plan

A Wayland desktop environment that looks, sounds and feels like Windows XP.

## Decisions

| Topic | Decision |
|---|---|
| Target distro | NixOS, via a flake: package, NixOS module (`programs.winxp-wayland`), dev shell, test VM (`flake.nix`, `nix/`). Pinned to nixos-26.11 |
| Compositor | labwc (stacking, wlroots, server-side decorations) |
| Shell (taskbar, Start menu, dialogs) | One Rust + GTK4 app using gtk4-layer-shell (`shell/`) |
| Fidelity | Pixel-perfect is the goal. Where a stock component can't reach it, patch it and carry the patch: labwc (`compositor/labwc/patches/`), its wlroots and Pango (`nix/patches/`) |
| Repo visibility | Public, so **no Microsoft assets are committed**. See "Assets" below |

## Repo layout

```
session/               winxp.desktop (wayland-sessions entry) + winxp-session launcher; dconf/ and xdg/: the session's desktop and GTK settings
compositor/labwc/      rc.xml, menu.xml, autostart, environment; patches/ for labwc (nix/labwc.nix)
themes/labwc/          title bars/borders: Luna-Blue (later Olive, Silver, Classic)
themes/gtk/            GTK 3 and 4: Luna-Blue (common.css, gtk-3.0/, gtk-4.0/)
qt/                    Qt 6 plugins: the "winxp" platform theme (fonts, colours, hints) and style (Luna's controls)
shell/                 Rust GTK4 app: taskbar, Start menu, the desktop (wallpaper and icons), tray, clock, task switcher, window menu, Run/Turn Off dialogs; winxp-xembed (src/xembed), the X11 tray and XSETTINGS
sounds/winxp/          freedesktop sound theme (+ event daemon, later)
tools/                 extract-assets and its helpers; measuring against XP (compare, compare-text, screen-diff, film, fit-stretch, text-width, match-sound, cursor-diff)
flake.nix, nix/        the shell (crane), the Qt plugins, the package, the module, the test VM, patched labwc, Pango and Qt
dev/                   NixOS test VM, XP reference VM and its probe
extracted/             git-ignored: the user's XP ISO, extracted assets, reference screenshots
```

## Assets

The Luna artwork, Bliss, system sounds, Tahoma, cursors and icons are Microsoft copyright.

- The repo ships only **original work**: look-alike CSS, generated title-bar buttons (`tools/gen-titlebar-buttons.py`).
- `tools/extract-assets` copies the originals from the user's own XP install or ISO, fitted to the sizes XP draws them at: wallpapers, fonts, sounds, Luna bitmaps, the Turn Off dialog's bitmaps (msgina.dll), frame images, shell icons, account pictures, cursors.
- **They never enter the package or the Nix store** (world-readable, and can be pushed to binary caches). `winxp-session` reads them at runtime from `$WINXP_ASSETS` (`programs.winxp-wayland.assetsDir`), ahead of the look-alikes on `XDG_DATA_DIRS`.

## Status (2026-12-28)

The session runs in the test VM, and with extracted assets the taskbar, Start menu and window frames match XP pixel for pixel. Text is as wide, as high and as smooth as XP's everywhere, apps' included: the module swaps the patched Pango in system-wide (`system.replaceDependencies`), and fontconfig follows the fonts' `gasp` tables. Pango is patched to take glyph advances from `hdmx` and ascent and descent from `VDMX`, as GDI does.

Each piece below says what it covers, then what **differs** from XP, what is **unchecked** against it, what is **missing**, and how it looks **without assets**. Everything else in it matches XP: the measurements are in its code's comments, and its scenes (`tools/scenes/`) replay each state on both VMs.

### Taskbar (`shell/`)

Bar, Start button, tray and clock (the locale's format); task buttons in every state, grouped as XP's (`tasks.rs`), with their right-click menus; flashing for windows that want attention (labwc and wlroots patched to report it). Tray icons (`tray.rs`): the shell is the StatusNotifierWatcher and its host; programs' icons (by name from the icon theme, else their pixels), with an attention icon, tooltips, Activate on click, the secondary action on middle click, the wheel, and their dbusmenu menus on right click. X11 programs' icons (XEmbed: GTK 3's `GtkStatusIcon`, Wine) through `winxp-xembed` (`shell/src/xembed/`), which the session starts: it embeds each at 16px, reads it back as an item's pixmap, and replays clicks and the wheel on it (XTest), so the program opens its menu at the pointer; labwc is patched to put X11 menus above the taskbar and to close them on a press outside, which they eat, as XP's (`x11-menus.patch`). Tested with `dev/vm/xembed-test.py`. Hide inactive icons, XP's default (`tray_area.rs`, `tray_icons.rs`), its rule read from explorer.exe and confirmed on XP: a new icon shows for an hour of the user's activity (counted in 5-minute ticks, skipping those the user was idle through: `idle.rs`, labwc's `ext_idle_notify_v1`), then hides behind the chevron; a press of any button on it shows it for 9 hours, a call for attention (XP: a balloon) for at least the hour, and the wheel doesn't count; each icon's state is kept in `$XDG_STATE_HOME/winxp-wayland/tray-icons`, with XP's three behaviours per icon (hide when inactive, always hide, always show). The chevron, its states and tooltips, and the slide as the tray widens and narrows are XP's (timed with `ctl film` and `tools/film.py`). The notification area's right-click menu, and its Customize Notifications dialog (`notifications.rs`): Current Items in the tray's order and Past Items (each icon's name and image kept in the state, `tray-icons.d/`), each item's behaviour in a drop-down list (GTK's `DropDown`, styled as XP's in the GTK theme), Restore Defaults, and OK, which the tray follows at once; it opens over Taskbar and Start Menu Properties, as XP's. The taskbar's own right-click menu, and Taskbar and Start Menu Properties from either menu (`properties.rs`): both tabs with explorer.exe's previews (the GTK theme's notebook; group boxes as XP draws them on a tab's page, `group_box.rs`), Hide inactive icons (in `$XDG_CONFIG_HOME/winxp-wayland/taskbar`; off, every icon shows and there's no chevron), Customize..., OK, Cancel and Apply. Scenes: `taskbar`, `clock`, `task-*`, `tray*` (XP's Volume, Safely Remove Hardware and Security Alerts icons, all shown, or the first two hidden in `tray-hidden`, `tray-chevron` and `tray-open`; ours from `dev/vm/tray-test.py`, which shows the same), `tray-area-menu`, `taskbar-menu`, `taskbar-properties*`, `customize-notifications*`.

- **Differs:**
  - "start" glyphs (FreeType vs GDI); the Start button's flag by 1 level.
  - Move, Size, Cascade and Tile are disabled (labwc gives clients no way).
  - The tray's background is stretched over less width than XP's.
  - Tray icons by 1 level in most of their pixels: XP draws each opaque channel of 128 or less 1 level brighter, as (c·255 + 384) / 256, and its blend of the see-through ones differs by 1 too.
  - XP shows the default item of a tray icon's menu (what double-clicking does) in bold; a dbusmenu has none, so ours shows none, and the menu is narrower by the bold's width. Its items' icons are left out: XP's programs' tray menus are plain.
  - A passive item (SNI `Status`) hides behind the chevron as an inactive icon; XP has no such status.
  - The chevron, by 1 level in some pixels (its alpha's blend). XP leaves it lit while it slides from under the pointer; ours is lit only under it.
  - After an icon is used while the hidden ones show, XP's tray stayed wide when the pointer left (twice), and a click where the chevron had been left it wide with no chevron, an icon wrapped out of sight; ours shows the used icon among the others and narrows as usual.
  - Tray tooltips' shadow by 1 to 3 levels (as the menus'). XP shows an icon's tooltip again only after another's; ours whenever the pointer rests.
  - The taskbar's and the notification area's menus disable what's still to come, where XP's work: Toolbars (no submenu), Adjust Date/Time, Show the Desktop, Task Manager and Lock the Taskbar (checked).
  - Customize Notifications' and Taskbar and Start Menu Properties' frames have the window icon, Minimize and Maximize; XP's have Help and Close.
  - Taskbar and Start Menu Properties disables what can't change yet, where XP's works: every box but Hide inactive icons, the Start Menu tab's radios and its first Customize.... Its taskbar preview has no Quick Launch, as ours has none (XP's default shows it).
  - Its check boxes' labels, 1px right (the GTK theme's). In "Start Menu", the "M" has a pixel more (FreeType's Microsoft Sans Serif, not GDI's). Its tabs and pane by 1 level in some pixels (the GTK theme's notebook).
  - Customize Notifications' icons, by 1 level in some pixels (as the tray's); XP draws two of the Volume icon's see-through edge pixels yellowish, selected or not.
  - An item's name is its tooltip's first line.
  - An X11 icon's tooltip is its window's title (`_NET_WM_NAME`), shown by the tray: the program's own never shows, as the pointer never reaches its window. Its item is shown and hidden with XEmbed's mapped flag.
  - The clock's long-date tooltip outside English locales: XP has a pattern per locale (`xp.sh probe locale 0x407`: "Donnerstag, 17. Dezember 2026"; French "jeudi 17 décembre 2026"; Japanese "2026年12月17日", unpadded), ours derives one from glibc's short date ("17 Dezember 2026"; Japanese padded, "12月07日").
- **Unchecked:** which group XP ungroups when the most recently active one wouldn't fit but another would (ours stops).
- **Unchecked:** what XP does with an icon's double click (ours: two Activates); the tray icons' tooltips over two lines (an item's description).
- **Unchecked:** X11 icons that draw without alpha (ignoring `_NET_SYSTEM_TRAY_VISUAL`) or at another size; Wine's.
- **Unchecked:** XP forgets an icon unseen for `Icon Cleanup Time` (6, its unit unread); ours keeps every icon.
- **Unchecked:** Customize Notifications: the order of Past Items (ours: last seen first); the room to scroll past the last item (21px, measured with two groups of five and one); the list's keys but Up, Down, Home and End; whether Restore Defaults also restarts each icon's hour (ours doesn't).
- **Unchecked:** the slide's first jump of an icon's width, measured only with two hidden icons side by side; the slide with shown icons between hidden ones.
- **Unchecked:** whether Customize Notifications' OK should wait for Properties' OK or Apply (ours applies at once); Taskbar and Start Menu Properties' keys (Ctrl+Tab and so on).
- **Missing:** Taskbar and Start Menu Properties' other settings (auto-hide, unlocking, ungrouping, Quick Launch, hiding the clock, the classic Start menu and its Customize dialogs); balloon tips (phase 5); XP's Volume, network and Safely Remove Hardware icons (only what programs register shows); a flashing window's item in the group menu (`FlashButtonGroupMenu`); quick launch.
- **Without assets:** the look-alike group menu, chevron and drop-down list button are untested; Taskbar and Start Menu Properties has empty previews, and its group boxes look-alike corners.

### Start menu

Both panes, All Programs, keyboard and mnemonics, most-used list, account picture, XP's icons when extracted. It closes on a press outside it, as XP's does: the shell's transparent desktop surface (`desktop.rs`) takes the focus when pressed. My Recent Documents (`recent.rs`) lists what programs record in GTK's `recently-used.xbel`, by XP's rule (found with `xp.sh probe recent`): the 15 documents used most recently, at most 10 of one extension, not folders, by name without the extension, with "(Empty)" when there are none. Scenes: `start-menu`, `start-menu-recent` (ours from `dev/vm/recent-test.sh`), `start-menu-recent-empty`.

- **Differs:**
  - The log-off bar's two icons, mostly by 1 level; My Recent Documents' icons by 1 level.
  - All Programs' and My Recent Documents' shadow: by 1 or 2 levels in most of its pixels, and XP's is darker where its bottom edge starts, by up to 106 levels over 5×5px.
  - XP's shell records a document it opens; ours leaves that to the program, so opening one from My Recent Documents moves it up only if the program records it (GTK programs do).
- **Unchecked:** My Recent Documents with a document whose file is gone (ours lists it); a menu too wide for the screen's right.
- **Missing:** My Recent Documents' infotips (the file's type, size and date) and the items' right-click menus.
- **Without assets:** no look-alike icons.

### Desktop icons (`shell/src/desktop.rs`, `desktop_icon.rs`)

My Documents, My Computer and the Recycle Bin (full or empty, by gvfs's `trash::item-count`), then `~/Desktop`'s files and folders (`.desktop` files by their name and icon), drawn on the desktop's surface over the wallpaper, which it draws too. Selecting (click, Ctrl, Shift, rubber band, arrow keys, focus rectangle), opening, Arrange Icons By's Name, Size, Type and Modified, Auto Arrange (with its insert mark while dragging), dragging and dropping (Wayland's drag and drop), renaming, Cut, Copy and Paste (with Ctrl+X, C and V; onto the desktop, a folder, My Documents or the Recycle Bin; files on the clipboard as file managers share them, a cut file's icon faded), right-click menus and their submenus, the same menus from Shift+F10 and the Menu key, New. Places as XP's with Align to Grid on, kept in `$XDG_STATE_HOME/winxp-wayland/desktop-icons` (`desktop_grid.rs`); Auto Arrange and the column last arranged by in `desktop-view`.

Scenes: `desktop-*` (all but `desktop-arrange-*` and the Auto Arrange ones, `desktop-auto-arrange*` and `desktop-menu-auto-arrange`, include `desktop`, which sets up the same icons on each VM and removes them after). Once a key is pressed, XP shows focus rectangles until Explorer restarts: scenes that press keys include `desktop-keys`, whose undo restarts XP's Explorer and our shell.

- **Differs:**
  - The shadow by 1 level in about half its pixels: XP's blur isn't exactly a count of the box's pixels, and no simple weighting fits it.
  - A selected icon's tint, by 1 level.
  - The drag image's icon, by up to 33 levels at its edges' see-through pixels; the rest within 1.
  - XP draws some opaque icon pixels 1 level redder than its own bitmap (My Computer: 223 of 683).
  - XP shows only the Recycle Bin by default; ours shows My Documents and My Computer too (XP's Customize Desktop).
  - File names keep their extensions (XP hides known types').
  - A drag starts 4px to the left or above, XP's at 5 (GTK's threshold, `drag-threshold` in the session's dconf, is the same both ways), and not within 100ms of the press (GTK's `MIN_TIME_TO_DND`).
  - XP's drag image doesn't follow a 1px move; ours follows every move.
  - The pointer keeps its shadow while dragging; XP's drag cursors (`ole32.dll`) have none.
  - XP doesn't repaint the row 1px below a moved icon's rect, leaving its label's shadow's last row where it was and leaving it out where it lands. Selecting icons with Ctrl, Shift or the rubber band, it likewise leaves that row of the label's shadow below the highlight, and leaves it out below an icon Ctrl+V pastes (scene `desktop-paste-key`).
  - Icons dragged together go as far as the dragged one: XP lets the others go off the screen; ours stay on it, and where they land on other icons, each pushes them on as one dropped alone does.
  - Ctrl+pressing a selected icon unselects it at once, so it can't be dragged; XP copies the selection when it's dragged with Ctrl.
  - A file dropped on a folder that has one of the same name stays put (logged); XP asks to replace it. Across drives ours moves; XP copies.
  - Dragging My Documents, My Computer or the Recycle Bin onto a folder moves only the icon; XP makes a shortcut.
  - Clicking the taskbar leaves the selection showing: our taskbar never takes the keyboard.
  - A name being renamed that wraps after a space: Pango centres the line without the space, so it sits 1 or 2px right of XP's, and its highlight leaves the space out.
  - My Documents, My Computer, the Recycle Bin and `.desktop` launchers can't be renamed (XP renames the first two, and shortcuts' files). A name that can't be used (taken, or with `/`) is logged and the icon keeps its name; XP explains why in a dialog, and refuses `\ / : * ? " < > |` in a balloon as they're typed. The caret is black; XP's inverts what's under it.
  - Menu items still to come are disabled, so grayed, where XP's work: Arrange Icons By's Align to Grid (and Show Desktop Icons, Lock Web Items, Run Desktop Cleanup Wizard), Paste Shortcut (XP grays it too while the clipboard is empty or holds cut files), New's Shortcut, Properties; Search, Sharing and Security, Send To, Create Shortcut, Open With, Manage, Map and Disconnect Network Drive, Empty Recycle Bin; Delete and Rename on My Documents and My Computer. Send To and Open With open no submenu.
  - New lists the templates folder's files (`~/Templates`, which the session makes with `xdg-user-dirs-update`), by name, labelled without their extensions; XP lists its registry's `ShellNew` types (Briefcase, Bitmap Image, Wordpad Document, Rich Text Document, Text Document, Wave Sound, Compressed (zipped) Folder) in its own order. Their icons are XP's for those types, as on the desktop.
  - Arrange Icons By's Type sorts by shared-mime-info's type names, not XP's, so some types come in another order (a BMP file: XP's "Bitmap Image" first, ours "Windows BMP image" last).
  - Files take XP's icons for the types XP registers (checked: text, HTML, XML, CSS, JavaScript, batch, registry, Word and RTF, BMP, JPEG, GIF, PNG, TIFF, ZIP, CAB, audio and video), and XP's unknown file's for the rest, as XP. Text, audio and video types XP doesn't register (Markdown, Ogg, MKV ...) take XP's text file's or Media Player's icon, where XP shows its unknown file's; a font file takes the unknown file's, where XP's is the Fonts folder's (unchecked).
  - A file's menu lacks XP's verbs for its type (a text file's Print and Edit).
  - Delete moves to the Recycle Bin without XP's confirmation dialog.
  - A cut icon by 1 level in most of its opaque pixels, 2 at most (XP's blend: colour premultiplied twice, at half opacity; no integer rounding of it fits exactly).
  - A cut icon fades when files are cut in another program only once the desktop has the keyboard focus, and stays faded until then once they're pasted: Wayland tells only the focused program of the clipboard's changes.
  - Pasting shows no progress dialog. What can't be pasted (a file whose name the folder already has, a folder into itself) is logged; XP asks to replace or explains in a dialog. Ctrl+Insert, Shift+Insert and Shift+Delete do nothing.
  - The menu for My Computer, the Recycle Bin and a folder selected together, the focus on My Computer: XP's has their common items (Open, Explore, Search, Manage, Create Shortcut, Properties), ours is My Computer's (scene `desktop-menu-key-first`).
  - XP shows a focused icon's whole label while it isn't selected (moved to with Ctrl+arrows); ours cuts it to two lines, as an unselected one's.
  - The menus' drop shadow by 1 or 2 levels in most of its pixels (as the taskbar's menus').
- **Unchecked:** where XP puts a new item when the cell nearest the menu's point is taken (ours: the first free cell); how XP draws a disabled owner-drawn item; a launcher's (shortcut's) menu (ours: a file's); the menu for icons of different kinds selected together, but for one case (Differs); where XP's menu goes when taller than the screen; whether XP's right-drag makes a rubber band; whether XP trims spaces from both ends of a new name, as ours does; where the rename box goes when the name grows past 81px while typing; which icon XP's arrow keys go to when none is in the same column or row that way (ours stays); Shift+arrows (ours: the range as Shift+click's), Ctrl+arrows (ours: the focus alone; XP too, scene `desktop-menu-key-first`), Ctrl+Space and Ctrl+A; which icon XP's desktop focuses before any is clicked (ours: none); how XP's drag image shows many icons; where XP puts icons dragged together onto others; where icons go when the screen shrinks (ours: off-grid icons to the first free cells). With Auto Arrange on: where several dragged icons go (ours: together at the mark, in their order) and where XP's mark shows for them; the mark over a launcher (ours: as over a file); where a file added to the folder by another program goes (ours: last, as New's); whether XP keeps Auto Arrange and the column across Explorer's restarts (ours does); which column the menu marks before any is chosen (ours: Name). Where several pasted icons go (ours: the first as one alone, the others as far from it as they were, as dragged together); copied files pasted onto the Recycle Bin (ours: moved there); Ctrl+V of cut files already on the desktop (ours: they stay, and the clipboard empties).
- **Missing:** next step 1.
- **Without assets:** untested; the session installs no icon theme (nor Adwaita, which the extracted theme inherits).

### Window frames (`themes/labwc/Luna-Blue/`)

Active, inactive and maximized, title text and shadow included. The window turns inactive when the desktop or Start menu takes the keyboard (labwc patched, `layer-focus.patch`).

- **Differs:**
  - 1-level rounding on semi-transparent button and icon edges.
  - No pressed caption button (labwc has none).
  - Closing the Start menu with Esc makes the window active again, where XP keeps it inactive, the taskbar holding the keyboard.
- **Unchecked:** hovered buttons.
- **Without assets:** labwc draws gradients.

### Task switcher and window menu (`shell/src/switcher.rs`, `tasks.rs`)

Alt+Tab and Alt+Shift+Tab show XP's task switcher, drawn as user32 draws it (labwc runs `winxp-shell --switch` for each press): the windows' icons in XP's Z order (the active one first, a minimized one moved last), the next selected, each press stepping on, and Alt's release bringing the selected window forward. Esc closes it; a quick Alt+Tab switches at once; with fewer than two windows nothing shows, as in XP. It leaves the active window active, as XP's does (`layer-focus.patch` knows its namespace). A window's menu, the task button's, opens from Alt+Space and from a press on the title bar's icon at the client area's top-left corner, Close its default item (and from Alt+Space its first item selected), and from a right-click on the title at the pointer, with the task button's default; a double-click on the icon closes the window. labwc gives the shell the window's corner and the pointer (`window-menu.patch`). Scenes: `alt-tab`, `alt-tab-rows`, `window-menu-key`, `window-menu-icon`, `window-menu-title`.

- **Differs:**
  - The title's smoothing: XP's edge pixels are lighter, by up to 80 levels, as if its coverage were about squared (gamma-corrected) for dark text on a light background, where FreeType's is linear. Likely so wherever smoothed dark text sits on a light background.
  - The window menu's Move and Size are disabled, and its shadow differs by 1 level, as the task button's menu.
- **Unchecked:** Alt+Shift+Tab's first press (ours selects the last window); a title too long for the field (ours ends it with an ellipsis 4px before the field's right edge); more than 21 windows (XP's CoolSwitchRows is 3; ours adds rows); where XP puts minimized windows when several are; whether XP flashes the switcher on a quick Alt+Tab (ours shows it until it has the keyboard); keys other than Tab, Esc and Alt; a window menu too near the screen's right or bottom.
- **Without assets:** the icon theme's icons; the title in whatever font stands in for Trebuchet MS.

### Run dialog (`shell/src/dialogs.rs`)

Laid out as XP's (`xp.sh probe windows` gives each control's font too), opened with Win+R or from the Start menu (no access-key underlines then, as XP); labwc puts it at the work area's bottom left, without a taskbar button (`rc.xml`). History as XP's (`~/.local/state/winxp-shell/run-history`, 26 entries as RunMRU); Browse fills in the chosen file, quoted when it has spaces. Scenes: `run*`.

- **Differs:**
  - The frame: labwc's, with the icon and Minimize and Maximize buttons, where XP's has no icon, a Help and a Close button, and a 3px border (ours 4px; the client area is placed as XP's).
  - 1-level rounding on the icon's and buttons' translucent edges; up to 3 levels on 7 pixels of the combo box's glyph.
  - A command that fails to start is still saved to the history, and gives no error message (XP's says it can't find it).
- **Unchecked:** the open drop-down list (GTK's popover); the Browse dialog (GTK's, not XP's); what runs a URL or a document (`xdg-open`).

### Turn Off dialog (`shell/src/dialogs.rs`)

msgina's, at its place, on a full-screen overlay layer surface that takes the keyboard and every click, as XP's dimmed window does; its buttons' focus, hover and Tab order as XP's. Its bitmaps are RLE8 in msgina.dll (`tools/pe-bitmap.py` decodes them); `extract-assets` fits the buttons to their 33x33 (row and column 16 doubled) and Cancel to its 60x20, whole, with XP's XORed focus rectangle in its focused image. Scenes: `turn-off*`.

- **Differs:**
  - The screen around it isn't dimmed: XP fades it to grey (phase 4).
  - The title's glyphs (FreeType vs GDI): msgina asks for "Franklin Gothic" 14pt, which GDI gives as Arial 19px, as ours.
  - 1-level rounding on Cancel's translucent edges.
  - After the first key press, XP repaints Cancel without erasing it, blending its translucent edges twice; ours stays as first drawn.
  - XP's screenshots show a faint 1-level ghost over the dialog's middle right (about 401-556, 178-290); ours is msgina's bitmap there.
- **Unchecked:** the pressed states (neither VM's tools can hold a button down); that an access key alone (S, U, R) presses its button, as in other Win32 dialogs (testing it in XP would shut it down); Enter.
- **Missing:** the buttons' balloon tips; Hibernate (XP shows it in Stand By's place while Shift is held); the 256-colour bitmaps (msgina's 20140, 20141).
- **Without assets:** look-alike background and buttons, untested.

### Cursors

`tools/extract-assets` converts XP's default scheme, monochrome cursors in user32.dll, to an Xcursor theme, `icons/winxp/cursors` (`tools/xcursor.py`). The I-beam and cross invert the screen, as XP's: their inverting pixels are marked in the files (black with 1 level of blue, so other cursor code draws them black, as they look over white), and the patched wlroots (`nix/patches/wlroots-cursor-invert.patch`) inverts the screen there, for the compositor's cursors and programs' own cursor surfaces alike; such a cursor is drawn in software, not on a cursor plane. Checked with `tools/cursor-diff.py` in labwc, GTK 4, GTK 3 and Xwayland, the I-beam over an entry's top edge (white, its border, the dialog's face) as XP's, the Run dialog's.

- **Differs:** under wlroots' Vulkan renderer (`WLR_RENDERER=vulkan`, not the default) the I-beam and cross are black.
- **Unchecked:** the cross's shadow (none, by the I-beam's rule) and its inverting (the I-beam's code); the switch to and from a hardware cursor plane (the VM draws every cursor in software).
- **Missing:** XP's drag-and-drop cursors (arrow with a box, from ole32); CSS names XP lacks show the arrow.
- **Without assets:** no look-alike cursors.

### GTK theme (`themes/gtk/Luna-Blue/`)

Look-alikes for both GTKs, from XP's colours and metrics. With extracted assets, push buttons, check boxes, radios, scroll bars and progress bars are Luna's bitmaps (`luna.css`, each GTK's own `luna.css` for buttons; the session builds a theme folder that adds them to the look-alike, `winxp-session`). The session's settings (`session/dconf`, a dconf profile the settings portal serves) give apps Tahoma 8pt rendered as XP's, XP's cursors and classic scroll bars.

Checked with `dev/vm/gtk-test.py`, which lays GTK widgets out as XP's: buttons, check boxes, radios, scroll bars, progress bars, tooltips, the Find dialog (drawn in Microsoft Sans Serif as comdlg32's "MS Shell Dlg" is), menus and menu bars, GTK 4's combo box with an entry (in the Run dialog), GTK 4's drop-down list (`DropDown`, in Customize Notifications, scenes `customize-notifications-*`), and GTK 4's notebook with its tabs on top (in Taskbar and Start Menu Properties, scenes `taskbar-properties*`; `xp.sh probe items` reads a tab control's tabs). Scenes: `gtk3-*`, `gtk4-*`, `tooltip`, `run`; the controls scenes against Win32 controls at the same values (`xp.sh probe controls`, `gtk-test controls`).

- **Differs:**
  - **Buttons, check boxes, radios:**
    - 1-level rounding on translucent edges.
    - In GTK 3, a button's top and bottom shadow is 6-8 levels light over the right half (a border image can't split it as XP does).
    - Check boxes' and radios' labels are 1px right of XP's.
    - Disabled buttons don't underline access keys, nor does a button enabled after it was made disabled (GTK's own).
  - **Scroll bars:**
    - The thumb, normal and hot, by up to 4 levels: XP stretches its middle by nearest neighbour, GTK linearly.
    - GTK places the thumb rounding down, XP to nearest, so it can sit 1px before XP's.
    - The gripper is sharp only on thumbs of odd length (GTK doesn't round a background's position).
    - XP squeezes the thumb's ends on its smallest, 8px thumb; ours don't.
    - GTK 4's scroll bars have no arrow buttons, so ours are drawn and do nothing, and show neither hot nor pressed.
    - A GTK scroll bar with nothing to scroll shows a full-length thumb where XP disables it (Notepad's).
  - **Progress bars:**
    - The track's far edge (4px from a horizontal bar's end, a vertical one's bottom) has a shading gradient along it: GTK 4 draws it flat, by up to 12 levels (its piece is one row; fixable), GTK 3 within 2 (a linear stretch).
    - In a vertical bar XP draws that shading line again just past the last chunk; ours doesn't (unchecked in a horizontal one, hidden there by the chunk rounding below).
    - XP fills a bar in whole chunks, rounding up, where GTK can end on a part of one.
  - **Menus:**
    - GTK 4 starts the shortcut column after the widest label that has a shortcut, XP after the widest of all labels, so a GTK 4 menu whose widest label has none is narrower than XP's (Notepad's File menu: 130px, XP's 150px).
    - GTK 3 draws shortcuts inside each item's label, flush right, out of CSS's reach, so its menus come out wider (Notepad's File menu by 9px, its shortcuts 7px right of XP's).
    - GTK 3's menu shadow shows 2px above the menu.
  - **Combo boxes:** up to 3 levels on 7 pixels of the drop-down button's glyph.
  - **Drop-down lists:** a list shorter than 42px (3 items) is 42px tall: GTK makes room for its scroll bar's arrows even when it shows none (Customize Notifications turns its scroll bar off).
  - **Notebooks:** the pane's middle, which shows 2px wide left of the page, by 1 level in some pixels (GTK stretches it linearly, XP by nearest neighbour). The last tab's bottom row, unselected, by 1 level over 8 pixels at the right of its middle: XP draws the last tab from [Tab.TabItemRightEdge]'s bitmap (its right edge 1px further in, and its middle's last column a level darker in that row), ours from [Tab.TabItem]'s cut short (fixable). A group box (GtkFrame) on a page puts its label on a patch of the dialog's colour, where XP's shows the page through it (the shell draws its own, `group_box.rs`).
- **Unchecked:**
  - Pressed states (neither VM's tools can hold a button down); the shaft's hot and pressed states.
  - The gripper on thumbs of 16px or less, which XP leaves out.
  - Focus on a button other than the default (XP takes the default look off the default button; ours keeps it).
  - GTK 3's combo boxes, GTK 3's and the deprecated GTK 4 combo boxes without an entry, the drop-down button's hot, pressed and disabled states; a drop-down list long enough to scroll.
  - Lists, and every widget not in those scenes. Notebooks: GTK 3's (unstyled), tabs other than on top, more than two tabs (which XP draws narrower: seen only on the last), disabled tabs, and keyboard focus on a tab.
- **Without assets:** buttons, check boxes, radios, combo boxes' buttons and notebooks are look-alikes (the notebook's untested); scroll bars have no arrows; progress bars have no look-alike at all.

### Qt theme (`qt/`)

Two Qt 6 plugins, which the session selects (`QT_QPA_PLATFORMTHEME=winxp`, `QT_PLUGIN_PATH`). The platform theme, on Qt's generic Unix one (private API, so built against the pinned Qt), gives XP's fonts (Tahoma 8.25pt, 11px as XP's -11; the caption font for title bars), its system colours as the palette, its icon theme, and Windows' behaviour (keyboard scheme, dialog button order, double-click time, drag distance, caret blink, context menu on release). Its style is Qt's Windows style, whose metrics are classic Windows', with Luna's controls drawn from luna.msstyles' whole bitmaps (`extract-assets` saves them to `luna/qt/`), stretched or tiled as XP does (`luna.cpp`: each pixel takes the one under its centre, a row on a tie the earlier; a part smaller than its sizing margins shrinks them in proportion): push buttons, check boxes, radios, group boxes, the edit's border, scroll bars (placed by Win32's arithmetic), progress bars (whole chunks, as XP fills them), combo boxes, with an edit and without, and their lists, tab widgets (each tab from its position's bitmap, the pane, the page's texture as a property sheet's; tabs at the bottom, left and right are the top's bitmaps turned, at XP's thickness), spin boxes (an edit with an up-down control inside its right edge), sliders (placed by Win32's trackbar arithmetic, from the top or left of their rect; the thumb points at its ticks), and list and tree views: a `QTreeView` whose root is decorated is a SysTreeView32 (dotted lines, buttons, levels 19px apart), one whose root isn't a SysListView32 with a header, and a `QListView` a list box; the selection fills the label, or the row from the label on where rows of several columns are selected, and is grey without the focus (a list box's stays blue); headers have their hot and pressed looks and sort arrows, and any scrolled view an edit's border; tool bars, drawn as a rebar's bands (its background stretched over all the bars on a side of the window, grippers, separators, the lines between bars, the chevron for buttons that don't fit), and tool buttons laid out as comctl32's, with their text beside, under or without the icon and with either kind of menu arrow (one that isn't `autoRaise`, as Win32 has none, is a push button); disabled icons are greyed as comctl32 greys 32-bit ones; tooltips have XP's shadow and delay; menus and menu bars are XP's flat menus, drawn from the system colours with or without assets, with XP's drop shadow (the menu's surface is translucent past its edges); focus rectangles are DrawFocusRect's, aligned to the window. A click on a tab focuses the tab bar, as XP's tab control. Text is as wide and high as GDI's and mnemonics are underlined as DrawText does (Qt patched, `nix/qtbase.nix`), and centred text rounds as DrawText's; `tools/compare-text` checks it over 95 fonts and sizes. Checked with `dev/vm/qt-test.py find` against Notepad's Find dialog, `qt-test notepad` against Notepad's menus, and `qt-test controls [combo|tabs|tabs-side|spin|sliders|list|tree|toolbar]` against Win32 controls at the same values (`xp.sh probe controls [...]`). Scenes: `qt-find`, `qt-menu*`, `qt-menubar-hot`, `qt-controls*`, `qt-combo*`, `qt-tabs*`, `qt-spin*`, `qt-sliders*`, `qt-list*`, `qt-tree*`, `qt-toolbar*`.

- **Differs:**
  - Glyphs' pixels, FreeType against GDI: one of the "M" in "Match case", and in `tools/compare-text`'s line, whose ink is 1px higher in Tahoma 8px (regular and bold), Arial 18px and Franklin Gothic Medium 23px, 1px higher and further left in Lucida Console 8px, and 1px wider in Lucida Console 11px.
  - 1-level rounding on buttons' and radios' translucent edges.
  - Access keys are always underlined, and focus rectangles always drawn: XP hides both until the keyboard is used (a tab clicked shows ours, scene `qt-tabs-first`; a menu opened with a click, `qt-menu`, and the menu bar, `qt-menubar-hot`).
  - A click on a menu's shadow goes to the menu, which ignores it; XP's shadow lets it through to the window below.
  - Menus open at once; XP fades them in (MenuFade).
  - A spin box taller than 20px centres its text; XP's edit keeps it at the top.
  - A vertical slider's least value is at the bottom (Qt's default; `invertedAppearance` turns it over), a Win32 trackbar's at the top.
  - A window's first line of tool bars is 1px taller, above its buttons (Qt's margins are the same all round), and a bar ends right after its last button, where XP leaves 5px.
  - A disabled button that is checked has a grey icon; XP draws a 32-bit icon in full colour there.
  - Tool buttons' icons by 1 level (XP's blend of 32-bit icons: black is 1,1,1).
  - Tooltips are 2px further right and 11px lower: Qt places them by its pointer's size, which it takes to be 32px.
  - Combo boxes don't show their current item's icon (Qt's file dialog's Look in).
  - Tabs at the bottom, left and right: XP's comctl32 draws them from the top's bitmaps without turning them, apart from the pane, and without text on the left and right. Ours face outwards and join the pane, which reaches 2px further at the bottom and right; on the left the text reads upwards, on the right downwards, and a tab can be 1px shorter than XP's (General, Options: 49 for 50).
- **Unchecked:** spin boxes' down button hot, up button pressed, a focused one's selected text, without a frame, with plus and minus signs (drawn as arrows) or mirrored (right-to-left); sliders' hot, pressed and focused thumbs other than the one pointing down, and ticks closer than a pixel (ours are drawn at most one a pixel); date and time edits (drawn as spin boxes, or combo boxes with a calendar); menus' check marks, icons, submenus and their arrows, disabled and default items, a menu long enough to scroll, the shadow over anything but white; buttons' hot, pressed and focused states; combo boxes' pressed button, a focused edit's selected text, a list long enough to scroll, other fonts than Tahoma 8pt, item views' text margin outside a combo box's list; a focused button's focus rectangle; disabled check boxes, radios and edits; scroll bars' pressed states, the shaft's hot and pressed states, mirrored (right-to-left) bars; busy progress bars (no range: the Windows style's) and a progress bar's text (the Windows style's, beside the bar); Qt 5 programs (not themed: Qt 6 only); tabs' icons, hot, focused and disabled tabs at the bottom, left and right, a disabled tab (drawn with [Tab.TabItem]'s disabled frame; Win32 has none), tabs too many for the bar (XP's scroll with an up-down control, Qt's with its own buttons), a tab bar without a tab widget, document mode, mirrored (right-to-left) tabs; list and tree views' check boxes, disabled items, a current item that isn't selected, a tree's columns past the first, cut-off or wrapped text, a selected icon without the focus (ours is plain), rows of odd height in a tree, mirrored (right-to-left) ones; a list box's icons, and disabled; a `QListView`'s icon mode and tables (the Windows style's, with our headers and selection colours); headers' icons, centred text, text too long beside a sort arrow, and vertical ones; tool buttons' menu part held down, checked with a menu, disabled arrows, icons other than 16px, a menu's arrow beside text and an icon when pressed, text alone in a bar of icons, the keyboard's focus (drawn as hot), arrow buttons (the Windows style's arrows); vertical, floating and mirrored (right-to-left) tool bars, the chevron pressed; tooltips over several lines, near the screen's edges, and how long they stay.
- **Without assets:** the Windows style's classic controls in XP's colours, scroll bars 17px wide.

### Sounds

The session's settings (`session/dconf`) select the `winxp` sound theme. Logging on plays the Startup sound, as XP does (its Logon sound is for Switch User), from `canberra-gtk-play`, a GTK 3 program, which is why `session/xdg/gtk-3.0` exists; phase 3 replaces it.

- **Missing:** XP plays its Shutdown sound on log off, we play nothing; other events (phase 3).
- **Without assets:** the look-alike theme has no sounds.

### Other pieces

| Piece | State |
|---|---|
| Xwayland | Always running: `winxp-xembed` holds it, and is the XSETTINGS manager (`shell/src/xembed/xsettings.rs`): it serves the dconf keys GTK 3 reads on Wayland, and follows their changes, so GTK 3 programs on Xwayland draw as on Wayland (`gtk-test --gtk 3 find` pixel for pixel; `gtk-test --gtk 3 settings` differs only in the backends' own im-module, dialogs-use-header and shell-shows-desktop). |
| Session, module, portals | Work. The session makes the XDG user folders (`xdg-user-dirs-update`). |
| `tools/extract-assets` | Works on XP Pro SP3. |
| Dev tools (`dev/vm/ctl`, `xp.sh probe`, `tools/compare`) | Work; see dev/vm/README.md. |

## Next steps, in order

1. **Desktop icons, continued.** What its Differs lists as disabled or not renamed, with XP's Create Shortcut wizard and its dialog and balloon for unusable names; info tips; drops from other programs; XP's drag cursors (`ole32.dll`'s, as `tools/extract-assets` takes `user32.dll`'s).

## Phases

1. **Base, mostly stock tools:** session, labwc config, frames, wallpaper, fonts, cursors, GTK and Qt themes.
2. **Shell:** taskbar, Start menu, desktop icons, tray, quick launch.
3. **Sound.** The shell plays the session's sounds itself (logon, logoff, shutdown, device and battery events), naming the `winxp` theme, so they depend on neither GTK 3 nor GSettings.
4. **Boot and login.** greetd greeter (Welcome screen), Plymouth, lock screen, the grayscale fade behind the Turn Off dialog.
5. **Polish.** Balloon tips, animations, screensavers, first-run tour.

## Known gaps and risks

- **Patched labwc, wlroots, Pango and Qt.** Our patches are written against labwc 0.20.2, wlroots 0.20.2, Pango 1.58.2 and Qt 6.12.1. Check them, and port them if needed, whenever nixpkgs updates any of them.
- **libadwaita apps** ignore GTK themes. Prefer non-libadwaita defaults.
- **The patched Pango and Qt replace nixpkgs' system-wide** (`system.replaceDependencies` in the module): each system build rewrites every store path that depends on them, which costs disk and build time but compiles only the two themselves (qtbase is a long build, once per nixpkgs update). Programs outside the system closure (`nix shell`, profiles) keep the stock ones.
- **Balloon tips** need precise positioning relative to tray icons, so the shell should own notifications rather than using mako.
