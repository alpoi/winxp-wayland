# Run, the Open dialog, Turn Off and message boxes

Code: `shell/src/dialogs.rs`, `open_dialog.rs`, `file_view.rs`, `thumbnails.rs`, `details.rs`, `drives.rs`, `message_box.rs`. Scenes: `run*`, `open-dialog*`, `turn-off*`, `message-box*`, and the desktop's `replace-*`, `move-read-only`, `paste-in-place` and `delete-for-good*`. `xp.sh probe message` opens any message box in XP.

Works: Run, from Win+R or the Start menu, with XP's history, Browse and errors; XP's Open dialog, with its Thumbnails, Tiles, Icons, List and Details views, and My Computer's drives and folders in groups, for the Browse... of Run, Open With, Change Icon and Display Properties; msgina's Turn Off dialog, with its buttons' focus, hover and Tab order; message boxes, laid out and placed by user32's rules, for Run's errors, names an icon can't have, and shell32's questions and errors while files are moved, copied and deleted.

## Tasks

### run-dialog

- **check** The open drop-down list (GTK's popover).
- **check** Access keys stay underlined once Alt is pressed, as in XP's Create Shortcut wizard (ours: until it's let go; `dialogs::keep_access_keys` does it).
- **fix** A letter typed in a list shows its focus rectangle in ours; XP's shows once Tab or an arrow is pressed (scene `display-desktop-bad`).
- **fix** A button pressed by its access key or Enter acts after 250 ms, GTK's, and ignores the key meanwhile; XP's acts at once. The Color dialog's Add to Custom Colors does (`color_dialog.rs`).
- **check** A button pressed with the pointer keeps the focus and so looks the default one in XP. Ours do only in Display Properties and the Color dialog (`dialogs::default_follows_focus`).
- **check** What runs a URL or a document (`xdg-open`), and what XP says of a document no program opens (ours only logs it).

### open-dialog-menus

- **build** Right-clicking in the Open dialog's list, on a file and beside, and dragging from and to it.
- **build** The names File name suggests as one is typed, and those in its list.
- **build** Renaming in the list (F2, or clicking the selected name again) and Delete. Ours names only a new folder.
- **build** In Details, dragging a column's title to move it, and right-clicking the titles for the menu of columns.
- **build** My Computer's empty drives (a CD drive without a disc, a floppy drive), which XP lists, without sizes: ours lists only what's mounted, in Look in and Browse For Folder too.
- **fix** In My Computer, a DVD drive is a CD Drive in ours: XP names it by what it writes (DVD Drive, DVD-RAM Drive, DVD/CD-RW Drive). Cameras and phones are among ours with removable storage: XP has Scanners and Cameras for them.
- **check** The pointer on the edge of a column closed to nothing (comctl32's cursor 107?). Ours: as on any edge.
- **fix** In Icons and Thumbnails, the box to name a folder in wraps a name wider than 71px, as the desktop's; ours stays on one line.
- **fix** In Tiles, a picture that can't be read has only its type under its name; ours has its size too (scene `open-dialog-tiles-shortcut`).
- **check** In Thumbnails: a camera's JPEG, whose Exif thumbnail ours uses as it does Photoshop's (XP's pictures have only that), and what else XP shows a thumbnail of: web pages, videos, Office's documents. Ours: pictures and folders alone.
- **check** XP puts a selected file's name in File name without its extension, even one no program opens (`h14` for `h14.xyz`); ours keeps it. When does it?

### turn-off-fade

- **build** XP fades the screen around the dialog to grey; ours isn't dimmed.

### turn-off

Needs: `balloon-tips`

- **build** The buttons' balloon tips.
- **build** Hibernate (XP shows it in Stand By's place while Shift is held).
- **ask** The 256-colour bitmaps (msgina's 20140, 20141): worth having?
- **check** The pressed states, with `down` on both VMs. Release off the button: XP would shut down.
- **check** That an access key alone (S, U, R) presses its button, as in other Win32 dialogs, and Enter. Testing it in XP shuts it down.

## Accepted

- **Message boxes:** the icons' translucent edges, by 1 level, 2 at most where shell32 stretches them.
- XP's first box opened by a key after Explorer starts lacks the focus rectangle on its button, though it underlines the access keys; the later ones have it, as all of ours (scenes `delete-for-good*`, played alone).
- Yes's and No's corners in the boxes about one file, and the progress dialog's Cancel's, in one pixel column each: up to 59 levels on 35 pixels.
- **The Open dialog:**
  - XP opens the next one where the last was, until the program that opened them ends: ours opens at its first place, as a Wayland program can't know where its window is. Its size is kept.
  - **Rounding, by 1 level:** the translucent edges of its buttons, tools, places and Look in's icons; 2 pixels of the View button's image by 13 and 19 levels.
  - Glyphs (FreeType against GDI): 1 pixel in some of Look in's names, 4 in the places' labels.
  - XP draws the clear pixels of an icon without an alpha channel (the unknown file's) 4 levels darker than the white around it, in Icons and Tiles.
  - A program's tile has its type and size: XP's has its description and company, which Linux's programs don't have.
  - XP keeps thumbnails in Thumbs.db as JPEGs, and shows those from a picture's second visit on, by up to 24 levels off: ours always shows pictures as at first. Folders' have the JPEG's traces in both.
  - **Thumbnails, by rounding:** 1 level, 2 at most, in pictures with a palette; up to 9 on a folder with a `folder.jpg`; 1 in the large arrow of a shortcut, in Tiles too. The scroll bar's thumb is up to a pixel off, in Icons two.
  - XP shows the caret after the selected text in File name and a new folder's, GTK none.
  - **My Computer's groups:** where a view begins when it's picked from Tiles, Icons or Thumbnails, and not List or Details, XP keeping some of the last one's scrolling: up to 35px. Tiles picked from List too, by 32px, if the focused one is far down. Grouping by another column leaves XP's Details 20px lower at times.
  - In Icons' groups, XP's Page Up from an item with none above it in its column goes to the last group's first at times; ours stays.
  - Its scroll bar, by up to 5 levels, as the GTK theme's, whose arrows do nothing.
- **Rounding, by 1 level:** the translucent edges of Run's icon and buttons and Turn Off's Cancel.
- Run's combo box's glyph, by up to 3 levels on 7 pixels (the GTK theme's).
- Turn Off's title's glyphs (FreeType against GDI): msgina asks for "Franklin Gothic" 14pt, which GDI gives as Arial 19px, as ours.
- After the first key press, XP repaints Cancel without erasing it, blending its translucent edges twice; ours stays as first drawn.
- XP's screenshots show a faint 1-level ghost over Turn Off's middle right (about 401-556, 178-290); ours is msgina's bitmap there.
