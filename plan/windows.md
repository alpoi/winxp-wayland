# Window frames, task switcher and window menu

Code: `themes/labwc/Luna-Blue/`, `compositor/labwc/` (patches too), `shell/src/switcher.rs`, `tasks.rs`. Scenes: `alt-tab*`, `window-menu*`, `task-menu`.

Works: frames active, inactive and maximized, title text and shadow included; Alt+Tab and Alt+Shift+Tab; a window's menu from Alt+Space, the title bar and its icon.

## Tasks

### dialog-frames

- **fix** Run's, Customize Notifications', Taskbar and Start Menu Properties' and files' and shortcuts' Properties' (scenes `file-properties*`, `shortcut-properties*`), Display Properties', Effects' (scenes `display-effects*`), the Color dialog's and Desktop Items' frames have the window icon, Minimize and Maximize; XP's have only Help and Close. So have the Create Shortcut wizard's, the Extraction Wizard's and the Photo Printing Wizard's (scenes `shortcut-wizard*`, `extract*`, `photo*`), Run As's (scenes `run-as*`) and Send Pictures via E-Mail's (scenes `mail-pictures*`); XP's have only Close. Send Mail's (scene `mail-progress`) has no icon in XP, and its Maximize is grayed. Browse For Folder's (scene `browse`), Change Icon's (scene `change-icon`), Open With's and "Windows cannot open this file"'s (scenes `open-with*`) and the Open dialog's (scene `open-dialog`) have Help and Close in XP.
- **fix** Message boxes', Confirm Attribute Changes' and Error Applying Attributes' (scenes `file-properties-confirm`, `file-properties-error`), the Extraction Wizard's questions' (scenes `extract-replace`, `extract-locked`), the Photo Printing Wizard's (scene `photo-cancel`; Close grayed in XP), Caution's (scene `open-with-caution`), Monitor Settings' (scene `display-settings-ask`), Save As's question (scene `display-themes-replace`; Close grayed in XP) and the progress dialog's (scene `copy-progress`) have them too; XP's have only Close, grayed on the question about placing a shortcut on the desktop (scene `desktop-shortcut-denied`) and on those about deleting XP's own icons (scenes `confirm-delete-*`).
- **fix** Run's, message boxes', the wizards', Run As's and the progress dialog's borders are 4px, XP's 3px (the client area is placed as XP's).
- **fix** Change Icon, the Color dialog, Confirm Attribute Changes and Error Applying Attributes open at a place from their owner's (`rc.xml`), past the work area's edge if that's there. XP keeps them in it: Change Icon from a window at 430,120 opens 89px down, not 94. The Open dialog opens where it would if the window that opens it hadn't been moved; XP puts its corner on that one's client area, within the work area.
- **fix** The Compressed (zipped) Folders' question (scene `zip-replace`) has no buttons in its title bar in XP, ours all three; and what Send To's My Documents asks and shows while it copies has a taskbar button in XP, none in ours.
- **fix** XP puts each new Display Properties 22px right and 29 down from the last window it placed so; ours always opens where XP's first goes.
- **fix** A screen saver's Settings message opens at 245,250 in XP, over Display Properties at 22,29 (scene `display-saver-settings`); ours opens where any message of its owner's does. Find what XP places it by.
- **fix** When the resolution changes, XP moves windows to be as far across the screen and down it as they were (Display Properties from 22,29 to 28,37, from 800x600 to 1024x768); ours stay (scene `display-settings-ask`).
- **check** What XP does when the desktop is clicked behind a message box (ours: the box stays active, in silence).

### window-commands

labwc gives clients no way to do these: it takes a patch.

- **build** Move and Size, in the task button's menu and the window menu.
- **build** Cascade and Tile, in the taskbar's and the groups' menus.

### caption-buttons

- **build** A pressed caption button (labwc has none).
- **check** Hovered buttons.

### switcher

- **fix** Closing the Start menu with Esc makes the window active again, where XP keeps it inactive, the taskbar holding the keyboard.
- **check** Alt+Shift+Tab's first press (ours selects the last window).
- **check** A title too long for the field (ours ends it with an ellipsis 4px before the field's right edge).
- **check** More than 21 windows (XP's CoolSwitchRows is 3; ours adds rows).
- **check** Where XP puts minimized windows when several are.
- **check** Whether XP flashes the switcher on a quick Alt+Tab (ours shows it until it has the keyboard).
- **check** Keys other than Tab, Esc and Alt.
- **check** A window menu too near the screen's right or bottom.

## Accepted

- **Rounding, by 1 level:** semi-transparent button and icon edges; the window menu's shadow, as the task button's menu's.
