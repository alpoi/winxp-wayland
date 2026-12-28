# Start menu

Code: `shell/src/start_menu.rs`, `columns.rs`, `all_programs.rs`, `recent.rs`, `usage.rs`. Scenes: `start-menu*`. `dev/vm/fake-apps` and `recent-test.sh` fill it.

Works: both panes, All Programs, My Recent Documents, keyboard and mnemonics, most-used list, account picture.

## Tasks

### start-recent

Needs: `desktop-item-menus`

- **build** The items' right-click menus.
- **fix** XP's shell records a document it opens; ours leaves that to the program, so opening one from My Recent Documents moves it up only if the program records it (GTK programs do).
- **fix** All Programs' and My Recent Documents' shadow: XP's is darker where its bottom edge starts, by up to 106 levels over 5×5px. XP's rule for shadows is in `shell/src/balloon.rs` (`Shape::draw`), and should also take away the menus' and tooltips' last 1 to 3 levels.
- **check** A document whose file is gone (ours lists it).
- **check** A menu too wide for the screen's right.
- **check** A long name given to My Documents or My Computer (ours: the menu widens).

### start-classic

- **build** The classic Start menu, with the Start Menu tab's radios.
- **build** Both Customize dialogs (Properties' first Customize... too).

## Accepted

- **Rounding:** the log-off bar's two icons, mostly by 1 level; My Recent Documents' icons, by 1; All Programs' and My Recent Documents' shadow, by 1 or 2 in most of its pixels.
