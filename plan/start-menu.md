# Start menu

Code: `shell/src/start_menu.rs`, `columns.rs`, `all_programs.rs`, `recent.rs`, `usage.rs`, `pins.rs`. Scenes: `start-menu*`. `dev/vm/fake-apps`, `recent-test.sh` and `programs-test.sh` fill it.

Works: both panes, All Programs, My Recent Documents, keyboard and mnemonics, most-used list, programs pinned from their shortcuts, account picture, My Documents' and My Computer's right-click menus with Show on Desktop.

## Tasks

### start-recent

- **build** The other items' right-click menus, the Menu key's, and My Documents' and My Computer's Rename, which edits the name in place (ours: disabled); with Pin to and Unpin from Start menu: ours unpins only from the shortcut's own menu, so not once that is gone.
- **build** Pinning a program by dragging it to the Start button or menu, and dragging the pinned ones into another order.
- **fix** The lines between the programs, by up to 9 levels (scene `start-menu-pinned`).
- **fix** XP's shell records a document it opens; ours leaves that to the program, so opening one from My Recent Documents moves it up only if the program records it (GTK programs do).
- **fix** All Programs' and My Recent Documents' shadow: XP's is darker where its bottom edge starts, by up to 106 levels over 5×5px. XP's rule for shadows is in `shell/src/balloon.rs` (`Shape::draw`), and should also take away the menus' and tooltips' last 1 to 3 levels.
- **check** A pinned program that's gone (ours leaves it out).
- **check** A document whose file is gone (ours lists it).
- **check** A menu too wide for the screen's right.
- **check** A long name given to My Documents or My Computer (ours: the menu widens).
- **check** Which folders XP keeps in the Open dialog's My Recent Documents, whose documents have left the list. Ours: those of the documents it lists (`recent::folders`).

### start-classic

- **build** The classic Start menu, with the Start Menu tab's radios.
- **build** Both Customize dialogs (Properties' first Customize... too).

## Accepted

- **Rounding:** the log-off bar's two icons, mostly by 1 level; My Recent Documents' icons, by 1; a lit place, by 2 at most; All Programs' and My Recent Documents' shadow, by 1 or 2 in most of its pixels.
