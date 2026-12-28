# Run, Turn Off and message boxes

Code: `shell/src/dialogs.rs`. Scenes: `run*`, `turn-off*`.

Works: Run, from Win+R or the Start menu, with XP's history and Browse; msgina's Turn Off dialog, with its buttons' focus, hover and Tab order.

## Tasks

### message-boxes

One box for the shell (icon, text, buttons, sound), measured from XP's, then its uses.

- **build** The message box.
- **build** Confirm Delete, before a file moves to the Recycle Bin.
- **build** Explain why a renamed icon can't have its new name (taken, or with `/`). Ours logs it and keeps the old one.
- **fix** A command Run can't start gives no error message, and is saved to the history; XP says it can't find it.

### run-dialog

- **check** The open drop-down list (GTK's popover).
- **check** The Browse dialog (GTK's, not XP's).
- **check** What runs a URL or a document (`xdg-open`).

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

- **Rounding, by 1 level:** the translucent edges of Run's icon and buttons and Turn Off's Cancel.
- Run's combo box's glyph, by up to 3 levels on 7 pixels (the GTK theme's).
- Turn Off's title's glyphs (FreeType against GDI): msgina asks for "Franklin Gothic" 14pt, which GDI gives as Arial 19px, as ours.
- After the first key press, XP repaints Cancel without erasing it, blending its translucent edges twice; ours stays as first drawn.
- XP's screenshots show a faint 1-level ghost over Turn Off's middle right (about 401-556, 178-290); ours is msgina's bitmap there.
