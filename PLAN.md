# winxp-wayland — plan

A Wayland desktop environment that looks, sounds and feels like Windows XP.

## Decisions

| Topic | Decision |
|---|---|
| Target distro | NixOS, via a flake: package, NixOS module (`programs.winxp-wayland`), dev shell, test VM (`flake.nix`, `nix/`). Pinned to nixos-26.11 |
| Compositor | labwc (stacking, wlroots, server-side decorations) |
| Shell (taskbar, Start menu, dialogs) | One Rust + GTK4 app using gtk4-layer-shell (`shell/`) |
| Fidelity | Pixel-perfect is the goal. Where a stock component can't reach it, patch it and carry the patch: labwc and its wlroots (`compositor/labwc/patches/`), Pango (`nix/patches/`) |
| Repo visibility | Public, so **no Microsoft assets are committed**. See "Assets" below |

## Repo layout

Folders marked *(planned)* don't exist yet; create them when their phase starts.

```
session/               winxp.desktop (wayland-sessions entry) + winxp-session launcher; dconf/ and xdg/: the session's desktop and GTK settings
compositor/labwc/      rc.xml, menu.xml, autostart, environment; patches/ for labwc (nix/labwc.nix)
themes/labwc/          title bars/borders: Luna-Blue (later Olive, Silver, Classic)
themes/gtk/            GTK 3 and 4: Luna-Blue (common.css, gtk-3.0/, gtk-4.0/)
themes/{qt,cursors}/   (planned)
shell/                 Rust GTK4 app: taskbar, Start menu, the desktop (wallpaper and icons), tray, clock, Run/Turn Off dialogs
sounds/winxp/          freedesktop sound theme (+ event daemon, later)
greeter/  plymouth/  lock/   (planned)
tools/                 extract-assets and its helpers; measuring against XP (compare, screen-diff, fit-stretch, text-width, match-sound, cursor-diff)
flake.nix, nix/        the shell (crane), the package, the module, the test VM, patched labwc and Pango
dev/                   nested-run script, NixOS test VM, XP reference VM and its probe
extracted/             git-ignored: the user's XP ISO, extracted assets, reference screenshots
```

## Assets

The Luna artwork, Bliss, system sounds, Tahoma, cursors and icons are Microsoft copyright.

- The repo ships only **original work**: look-alike CSS, generated title-bar buttons (`tools/gen-titlebar-buttons.py`).
- `tools/extract-assets` copies the originals from the user's own XP install or ISO, fitted to the sizes XP draws them at: wallpapers, fonts, sounds, Luna bitmaps, the Turn Off dialog's bitmaps (msgina.dll), frame images, shell icons, account pictures, cursors.
- **They never enter the package or the Nix store** (world-readable, and can be pushed to binary caches). `winxp-session` reads them at runtime from `$WINXP_ASSETS` (`programs.winxp-wayland.assetsDir`), ahead of the look-alikes on `XDG_DATA_DIRS`.

## Status (2026-12-18)

The session runs in the test VM, and with extracted assets the taskbar, Start menu and window frames match XP pixel for pixel. Text is as wide, as high and as smooth as XP's everywhere, apps' included: the module swaps the patched Pango in system-wide (`system.replaceDependencies`), and fontconfig follows the fonts' `gasp` tables. Pango is patched to take glyph advances from `hdmx` and ascent and descent from `VDMX`, as GDI does. Measurements behind each piece are in its code's comments.

Each piece below lists what **matches** XP, what **differs**, what is **unchecked** against XP, what is **missing**, and how it looks **without assets**.

### Taskbar (`shell/`)

- **Matches:**
  - Bar, Start button, tray, clock (locale's format).
  - Task buttons in every state.
  - Grouping as XP's (`tasks.rs`): below 109px a button, the least recently active program first; a group stays until every button would be full width again, the most recently active ungrouping first. The group's button and menu.
  - Window and group right-click menus: right-click activates and raises the window, the menu's bottom-left at the pointer, its default item (Maximize, or Restore for a minimized or maximized window) in GDI's simulated bold. Scenes: `task-menu`, `task-group-menu`.
  - Flashing for windows that want attention (labwc and wlroots patched to report it), lit under the pointer too, and a lit group with an active window. Scenes: `task-flash-hot`, `task-flash-group`.
- **Differs:**
  - "start" glyphs (FreeType vs GDI).
  - Move, Size, Cascade and Tile are disabled (labwc gives clients no way).
  - The tray's background is stretched over less width than XP's.
  - The clock's long-date tooltip outside English locales: XP has a pattern per locale (`xp.sh probe locale 0x407`: "Donnerstag, 17. Dezember 2026"; French "jeudi 17 décembre 2026"; Japanese "2026年12月17日", unpadded), ours derives one from glibc's short date ("17 Dezember 2026"; Japanese padded, "12月07日").
- **Unchecked:** which group XP ungroups when the most recently active one wouldn't fit but another would (ours stops).
- **Missing:** tray icons; a flashing window's item in the group menu (`FlashButtonGroupMenu`); quick launch.
- **Without assets:** the look-alike group menu is untested.

### Start menu

- **Matches:**
  - Both panes; All Programs (placement, hover delay, columns for tall menus).
  - Keyboard and mnemonic underlines; most-used list; account picture; XP's icons when extracted.
  - It closes on a press outside it, on the desktop, the taskbar or a window (the shell's transparent desktop surface, `desktop.rs`, takes focus when pressed, as XP's desktop does).
- **Missing:** My Recent Documents.
- **Without assets:** no look-alike icons.

### Desktop icons (`shell/src/desktop.rs`, `desktop_icon.rs`)

My Documents, My Computer and the Recycle Bin (full or empty), then `~/Desktop`'s files and folders (`.desktop` files by their name and icon), drawn on the desktop's surface over the wallpaper, which it draws too (swaybg is gone), and dragged with Wayland's drag and drop. Places are kept in `$XDG_STATE_HOME/winxp-wayland/desktop-icons` (`desktop_grid.rs`). Scenes: `desktop-icons`, `desktop-icons-selected`, `desktop-select-several`, `desktop-band`, `desktop-drag`, `desktop-drag-several`, `desktop-drag-over`, `desktop-drop`, `desktop-rename`, `desktop-rename-wrap`, `desktop-rename-type`, `desktop-menu`, `desktop-menu-arrange`, `desktop-menu-flip`, `desktop-icon-menu`, `desktop-menu-rename`, `desktop-menu-new`, `desktop-menu-new-hover`, `desktop-new-folder` (all include `desktop`, which sets up the same icons on each VM and removes them after). Once a key is pressed, XP shows focus rectangles until Explorer restarts: scenes that press keys include `desktop-keys`, whose undo restarts XP's Explorer and our shell.

- **Matches:**
  - Every icon's and label's rect (`ctl tree` and `xp.sh probe items` agree): the 80x81 grid, filled down each column; folders before files, by name, digits by value.
  - Labels: wrapped at 75px, at most two lines with "..." after the last, a too-wide word cut with "..."; selected, the whole text, a too-wide word broken; each line centred in the widest.
  - The shadow's shape and levels (black, by how many text pixels lie in a 4x5 box), within 1 level.
  - Selected: the label on the highlight, without shadow, over the icon below; the icon tinted (half the highlight where it's more than half opaque), within 1 level. Hidden while the desktop doesn't have the focus, as XP.
  - Click and the icon's hit area (8px either side of it, down to the label); double-click opens, Enter opens every selected icon; arrow keys move the selection.
  - Several selected: Ctrl+click toggles an icon; Shift+click selects from the last icon clicked without Shift to this one, across the rows (left to right, then down), but only this one when one of the two is left of the other and below it, as XP does; Ctrl+Shift+click adds that range. Pressing one of several selected icons selects it alone when let go without dragging. Only the focused icon (the last clicked) shows its whole label.
  - The focus rectangle on the focused icon's label (every other pixel inverted, where x + y is odd), from the first key pressed on the desktop on (Ctrl alone too), as in XP until Explorer restarts.
  - The rubber band, from a press away from the icons: XP's dotted, inverted rectangle from the press to the pointer, leaving out the larger edge's row and column; it selects, as it moves, the icons whose icon it touches (4px either side of it, from 13 to 40px down the cell; never the label). A plain press clears the selection first; Shift keeps it; with Ctrl held, icons the band starts or stops touching toggle.
  - The wallpaper, drawn by the desktop: Bliss, filling the screen, or XP's blue.
  - The Recycle Bin opens `trash:///` (gvfs, which the module enables) in the file manager, and is full or empty by gvfs's `trash::item-count`, watched, so every drive's trash counts.
  - Places as XP's with Align to Grid on and Auto Arrange off (its defaults): new icons in the first free cell, the rest where they were. A dropped icon goes to the cell nearest where it was let go, kept on the screen; on a taken cell, of the two icons the one earlier down the columns (by where they were) keeps it, and the other moves on to the next cell, pushing any icon there on, until a gap.
  - Dragging: the selected icons together; the drag image (each where it is, the labels selected, the icons not, at 170/255 opacity) and the drop target lit (the icon tinted, the label on the highlight but cut as unselected). The icon within up to 33 levels at its edges' see-through pixels; the rest within 1.
  - Files dropped on a folder's icon or My Documents move into it, on the Recycle Bin go to the trash; files can be dragged into other programs.
  - Renaming, by F2 or by clicking the label of the one selected icon (once a double-click can no longer follow): XP's Edit over the label, the name selected, the caret at its end, blinking as XP's; the icons drawn as unselected meanwhile. The box's rect as XP sizes it (the name wrapped at 71px, a long word broken; 12px wider, 13px a line and 4px higher, at least 30px wide), and as XP grows it while typing (about its middle, up to 81px wide, never shrinking). Enter, a click elsewhere or the desktop losing the focus renames; Escape doesn't. The icon keeps its cell.
  - Right-click menus (`popup_menu::popup_at`): the desktop's, and each kind of icon's (My Documents, My Computer, the Recycle Bin, folders, files), with XP's items, rects and look: the top-left corner at the pointer, or its right edge or bottom there when it wouldn't fit on the screen (over the taskbar's row too). A right-press on an icon not selected selects it alone, one away from the icons clears the selection; the menu opens on release. Several selected: the clicked icon's menu, without Sharing and Security, as XP's.
  - Submenus as XP's: the arrow, 3px over the menu's right edge and 3px above the item, or over its left edge, or with the bottom 3px below the item, when it wouldn't fit; opened and closed after the pointer rests 400ms (MenuShowDelay) or at once by a click; Right, Left and Escape. Check marks.
  - Working items: Open (every selected icon), Explore, Rename (the rename box), Delete (to the Recycle Bin), Refresh, Arrange Icons By Name, New's Folder and file types.
  - The New submenu drawn as Explorer owner-draws it: 19px items, the 16px icon 6px in, the text 28px in and 31px after the widest label, mnemonics always underlined, a selected item's text black. Folder's and Shortcut's icons are XP's, as are Text Document's and Compressed (zipped) Folder's.
  - New makes "New Folder", or "New " and the template's name, numbered " (2)", " (3)" when taken, its icon in the cell nearest the menu's point as if its top-left corner were there, selected alone and renamed.
- **Differs:**
  - The shadow by 1 level in about half its pixels: XP's blur isn't exactly a count of the box's pixels, and no simple weighting fits it.
  - XP draws some opaque icon pixels 1 level redder than its own bitmap (My Computer: 223 of 683).
  - XP shows only the Recycle Bin by default; ours shows My Documents and My Computer too (XP's Customize Desktop).
  - File names keep their extensions (XP hides known types').
  - A drag starts 4px to the left or above, XP's at 5 (GTK's threshold, `drag-threshold` in the session's dconf, is the same both ways), and not within 100ms of the press (GTK's `MIN_TIME_TO_DND`).
  - XP's drag image doesn't follow a 1px move; ours follows every move.
  - The pointer keeps its shadow while dragging; XP's drag cursors (`ole32.dll`) have none.
  - XP doesn't repaint the row 1px below a moved icon's rect, leaving its label's shadow's last row where it was and leaving it out where it lands. Selecting icons with Ctrl, Shift or the rubber band, it likewise leaves that row of the label's shadow below the highlight.
  - Icons dragged together go as far as the dragged one: XP lets the others go off the screen; ours stay on it, and where they land on other icons, each pushes them on as one dropped alone does.
  - Ctrl+pressing a selected icon unselects it at once, so it can't be dragged; XP copies the selection when it's dragged with Ctrl.
  - A file dropped on a folder that has one of the same name stays put (logged); XP asks to replace it. Across drives ours moves; XP copies.
  - Dragging My Documents, My Computer or the Recycle Bin onto a folder moves only the icon; XP makes a shortcut.
  - Clicking the taskbar leaves the selection showing: our taskbar never takes the keyboard.
  - A name being renamed that wraps after a space: Pango centres the line without the space, so it sits 1 or 2px right of XP's, and its highlight leaves the space out.
  - My Documents, My Computer, the Recycle Bin and `.desktop` launchers can't be renamed (XP renames the first two, and shortcuts' files). A name that can't be used (taken, or with `/`) is logged and the icon keeps its name; XP explains why in a dialog, and refuses `\ / : * ? " < > |` in a balloon as they're typed. The caret is black; XP's inverts what's under it.
  - Menu items still to come are disabled, so grayed, where XP's work: Arrange Icons By's Size, Type, Modified, Auto Arrange and Align to Grid (and Show Desktop Icons, Lock Web Items, Run Desktop Cleanup Wizard), Paste and Paste Shortcut (XP grays them too while the clipboard is empty), New's Shortcut, Properties; Search, Sharing and Security, Send To, Cut, Copy, Create Shortcut, Open With, Manage, Map and Disconnect Network Drive, Empty Recycle Bin; Delete and Rename on My Documents and My Computer. Send To and Open With open no submenu.
  - New lists the templates folder's files (`~/Templates`, which the session makes with `xdg-user-dirs-update`), by name, labelled without their extensions; XP lists its registry's `ShellNew` types (Briefcase, Bitmap Image, Wordpad Document, Rich Text Document, Text Document, Wave Sound, Compressed (zipped) Folder) in its own order. Types other than text and zip take the icon theme's icons.
  - A file's menu lacks XP's verbs for its type (a text file's Print and Edit).
  - Delete moves to the Recycle Bin without XP's confirmation dialog.
  - The menus' drop shadow by 1 or 2 levels in most of its pixels (as the taskbar's menus').
- **Unchecked:** where XP puts a new item when the cell nearest the menu's point is taken (ours: the first free cell); how XP draws a disabled owner-drawn item; a launcher's (shortcut's) menu (ours: a file's); the menu for icons of different kinds selected together; where XP's menu goes when taller than the screen; whether XP's right-drag makes a rubber band; whether XP trims spaces from both ends of a new name, as ours does; where the rename box goes when the name grows past 81px while typing; which icon XP's arrow keys go to when none is in the same column or row that way (ours stays); Shift+arrows (ours: the range as Shift+click's), Ctrl+arrows (ours: the focus alone), Ctrl+Space and Ctrl+A; which icon XP's desktop focuses before any is clicked (ours: none); how XP's drag image shows many icons; where XP puts icons dragged together onto others; Adwaita's icons for file types XP lacks; where icons go when the screen shrinks (ours: off-grid icons to the first free cells).
- **Missing:** the menu from Shift+F10 and the Menu key; the disabled items' actions above, New's Shortcut with XP's Create Shortcut wizard; drops from other programs; XP's drag cursors; renaming XP's own icons and launchers, and its dialog and balloon for unusable names; the rest of next step 1.
- **Without assets:** Adwaita's icons, untested.

### Window frames (`themes/labwc/Luna-Blue/`)

- **Matches:**
  - Active, inactive and maximized, title text and shadow included.
  - The window turns inactive when the desktop or Start menu takes the keyboard, as XP's does (labwc patched, `layer-focus.patch`).
- **Differs:**
  - 1-level rounding on semi-transparent button and icon edges.
  - No pressed caption button (labwc has none).
  - Closing the Start menu with Esc makes the window active again, where XP keeps it inactive, the taskbar holding the keyboard.
- **Unchecked:** hovered buttons.
- **Without assets:** labwc draws gradients.

### Run dialog (`shell/src/dialogs.rs`)

Laid out as XP's, each control at its place and size (`xp.sh probe windows` gives each control's font too); labwc puts it at the work area's bottom left, without a taskbar button (`rc.xml`). Scenes: `run`, `run-mouse`, `run-history`.

- **Matches:**
  - The client area pixel for pixel, opened with Win+R and typed in, with a selected history entry, or opened from the Start menu with the mouse (no access-key underlines, as XP), but for the differences below.
  - The icon, stretched to its 32x33 static as XP's (row 16 doubled).
  - History, newest first and filled in, selected (`~/.local/state/winxp-shell/run-history`, 26 entries as RunMRU); Esc closes it; Browse fills in the chosen file, quoted when it has spaces.
- **Differs:**
  - The frame: labwc's, with the icon and Minimize and Maximize buttons, where XP's has no icon, a Help and a Close button, and a 3px border (ours 4px; the client area is placed as XP's).
  - 1-level rounding on the icon's and buttons' translucent edges; up to 3 levels on 7 pixels of the combo box's glyph.
  - A command that fails to start is still saved to the history, and gives no error message (XP's says it can't find it).
- **Unchecked:** the open drop-down list (GTK's popover); the Browse dialog (GTK's, not XP's); what runs a URL or a document (`xdg-open`).

### Turn Off dialog (`shell/src/dialogs.rs`)

msgina's, at its place (centred across the screen, a third of the way down: 244,134 at 800x600), on a full-screen overlay layer surface that takes the keyboard and every click, as XP's dimmed window does. Its bitmaps are RLE8 in msgina.dll (`tools/pe-bitmap.py` decodes them); `extract-assets` fits the buttons to their 33x33 (row and column 16 doubled) and Cancel to its 60x20, whole, with XP's XORed focus rectangle in its focused image. Scenes: `turn-off`, `turn-off-tab`, `turn-off-cancel`, `turn-off-hover`.

- **Matches:**
  - The dialog pixel for pixel (background, flag, buttons, labels, Cancel), but for the differences below.
  - The buttons' states: XP lights the focused one (Stand By at first) as it does the one under the pointer, with the hand cursor; Tab moves the focus, to Cancel too (Luna's focused button and focus rectangle); Esc closes it.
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

`tools/extract-assets` converts XP's default scheme, monochrome cursors in user32.dll, to an Xcursor theme, `icons/winxp/cursors` (`tools/xcursor.py`).

- **Matches:** pixel for pixel, its pointer shadow included: the arrow, I-beam and resize cursors, checked in labwc and GTK 4 (`tools/cursor-diff.py`).
- **Differs:** the I-beam and cross invert the screen in XP; ours are black, as XP's look over white (next step 5).
- **Unchecked:** the cross's shadow (none, by the I-beam's rule).
- **Missing:** XP's drag-and-drop cursors (arrow with a box, from ole32); CSS names XP lacks show the arrow.
- **Without assets:** no look-alike cursors.

### GTK theme (`themes/gtk/Luna-Blue/`)

Look-alikes for both GTKs, from XP's colours and metrics. With extracted assets, push buttons, check boxes, radios, scroll bars and progress bars are Luna's bitmaps (`luna.css`, each GTK's own `luna.css` for buttons; the session builds a theme folder that adds them to the look-alike, `winxp-session`). The session's settings (`session/dconf`, a dconf profile the settings portal serves) give apps Tahoma 8pt rendered as XP's, XP's cursors and classic scroll bars.

Checked with `dev/vm/gtk-test.py`, which lays GTK widgets out as XP's. Scenes: `gtk3-find`, `gtk4-find`, `gtk3-menu`, `gtk4-menu`, `tooltip`; `gtk3-find-states`, `gtk4-find-states`; `gtk3-controls`, `gtk4-controls`, `gtk3-controls-hot`, `gtk4-controls-hot`, `gtk3-controls-arrow` (against Win32 controls at the same values: `xp.sh probe controls`, `gtk-test controls`); `run` (the shell's Run dialog).

- **Matches:**
  - **Buttons, check boxes, radios** (with assets): normal, hot, default, disabled and checked (`gtk3-find-states`, `gtk4-find-states`), but for the differences below.
  - **Scroll bars and progress bars** (with assets): arrows (GTK 3's hot ones too), shaft and disabled bars pixel for pixel; a full progress bar pixel for pixel.
  - **Tooltips:** pixel for pixel, the shell's included.
  - **Find dialog:** every control's place and size; edits; the group box's outline.
  - **Menus and menu bars:** metrics (item and separator rows, text 17px in, borders).
  - **Combo boxes with an entry** (GTK 4, with assets): border, field, text and drop-down button, in the Run dialog (`run`), but for the glyph's 3 levels on 7 pixels.
  - **Text:** GDI's advances. In the Find dialog, drawn in Microsoft Sans Serif as comdlg32's "MS Shell Dlg" is (gtk-test sets it), every glyph and row matches XP's: the label and edit pixel for pixel.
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
- **Unchecked:**
  - Pressed states (neither VM's tools can hold a button down); the shaft's hot and pressed states.
  - The size below which XP hides the gripper.
  - Focus on a button other than the default (XP takes the default look off the default button; ours keeps it).
  - GTK 3's combo boxes, combo boxes without an entry and their drop-down lists, the drop-down button's hot, pressed and disabled states.
  - Lists, notebooks, and every widget not in those scenes.
- **Without assets:** buttons, check boxes, radios and combo boxes' buttons are look-alikes; scroll bars have no arrows; progress bars have no look-alike at all.

### Sounds

The session's settings (`session/dconf`) select the `winxp` sound theme. The logon sound comes from `canberra-gtk-play`, a GTK 3 program, which is why `session/xdg/gtk-3.0` exists; phase 3 replaces it.

- **Matches:** logging on plays the Startup sound, as XP does (its Logon sound is for Switch User; recorded with `xp.sh record`).
- **Missing:** XP plays its Shutdown sound on log off, we play nothing; other events (phase 3).
- **Without assets:** the look-alike theme has no sounds.

### Other pieces

| Piece | State |
|---|---|
| Keyboard | Alt+Tab and Alt+Space show labwc's switcher and menu, not XP's. |
| Qt theme | Nothing yet. |
| Session, module, portals | Work. The session makes the XDG user folders (`xdg-user-dirs-update`). |
| `tools/extract-assets` | Works on XP Pro SP3. |
| Dev tools (`dev/vm/ctl`, `xp.sh probe`, `tools/compare`) | Work; see dev/vm/README.md. `ctl record` and `xp.sh record` capture each VM's sound (XP's Sound Blaster needs adding by hand once). |
| Scenes in a row | Work: `ctl run` gives programs labwc's environment for its children, `WAYLAND_DISPLAY` included, so the shell `desktop-keys`' undo restarts has its task list (`desktop-menu-rename`, then `task-menu --ours`). |
| `tools/compare` baselines | `taskbar` differs only in the Start button's glyphs and, by 1 level, its flag; `clock` matches; `start-menu`'s log-off bar differs only in its two icons, mostly by 1 level. |
| `dev/nested.sh` | Untested; may need `WLR_RENDERER=pixman` under WSLg. |

## Next steps, in order

1. **Desktop icons, continued.** The menus' disabled items (see Differs), New's Shortcut (XP's Create Shortcut wizard), Arrange Icons By, Auto Arrange and Align to Grid, info tips, drops from other programs, XP's drag cursors (`ole32.dll`'s, as `tools/extract-assets` takes `user32.dll`'s), and the rest of renaming: My Documents, My Computer and launchers, and XP's dialog and balloon for names it can't use. Measure each with `xp.sh probe items` and add scenes that include `desktop`. XP keeps its icons' places once one is moved: the `desktop` scene arranges them by name.
2. **Notification area.** A StatusNotifierItem host showing tray icons as XP does, with their right-click menus.
3. **My Recent Documents** in the Start menu, from `recently-used.xbel`.
4. **Alt+Tab and Alt+Space** as XP's: its task switcher and the window menu from `popup_menu.rs`.
5. **Inverting cursors.** XP's I-beam and cross invert the screen under them; ours are drawn black. Patch labwc/wlroots to draw a cursor's inverting pixels as XP does (keep them apart in `tools/xcursor.py`'s output, then blend with the screen's inverse), and check them with `tools/cursor-diff.py` over dark and mid backgrounds, not just white.
6. **Qt theme**, matching the GTK one.

## Phases

1. **Base, mostly stock tools.** *Partly done:* session, labwc config, Luna-Blue frames, wallpaper, fonts, cursors, the startup sound and a first GTK theme work; Qt's theme doesn't.
2. **Shell.** *Mostly done:* taskbar, Start menu, clock and desktop icons match XP. Left: the rest of the desktop menus' items, tray (StatusNotifierItem), quick launch.
3. **Sound.** The shell plays the session's sounds itself (logon, logoff, shutdown, device and battery events), naming the `winxp` theme, so they depend on neither GTK 3 nor GSettings.
4. **Boot and login.** greetd greeter (Welcome screen), Plymouth, lock screen, the grayscale fade behind the Turn Off dialog.
5. **Polish.** Balloon tips, animations, screensavers, first-run tour.

## Known gaps and risks

- **Patched labwc, wlroots and Pango.** Our patches are written against labwc 0.20.2 and Pango 1.58.2. Check them, and port them if needed, whenever nixpkgs updates any of them.
- **libadwaita apps** ignore GTK themes. Prefer non-libadwaita defaults.
- **The patched Pango replaces nixpkgs' system-wide** (`system.replaceDependencies` in the module): each system build rewrites every store path that depends on Pango, which costs disk and build time but no compiling. Programs outside the system closure (`nix shell`, profiles) keep stock Pango.
- **Balloon tips** need precise positioning relative to tray icons, so the shell should own notifications rather than using mako.
