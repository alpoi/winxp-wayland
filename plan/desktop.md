# Desktop icons

Code: `shell/src/desktop.rs`, `desktop_icon.rs`, `desktop_grid.rs`, `display_properties.rs`, `display_settings.rs`, `display_saver.rs`, `display_appearance.rs`, `display_themes.rs`, `themes.rs`, `effects.rs`, `font_smoothing.rs`, `screen_saver.rs`, `idle.rs`, `spin_box.rs`, `outputs.rs`, `slider.rs`, `background.rs`, `color_button.rs`, `color_dialog.rs`, `desktop_items.rs`, `change_icon.rs`, `icon_file.rs`, `own_icons.rs`, `rename_box.rs`, `own_names.rs`, `file_clipboard.rs`, `file_ops.rs`, `file_progress.rs`, `recycle_bin.rs`, `shortcut.rs`, `shortcut_wizard.rs`, `browse.rs`, `file_types.rs`, `open_with.rs`, `print.rs`, `photo_wizard.rs`, `photo_lists.rs`, `photo_layouts.rs`, `zip_folder.rs`, `wizard.rs`, `extraction_wizard.rs`, `unzip.rs`, `mail.rs`, `send_pictures.rs`, `run_as.rs`, `user_box.rs`, `undo.rs`, `file_properties.rs`, `shortcut_properties.rs`, `shortcut_fields.rs`, `shortcut_start.rs`, `hot_key.rs`, `web_document.rs`. Scenes: `desktop*`, `display-desktop*`, `display-settings*`, `display-saver*`, `display-appearance*`, `display-effects*`, `display-themes*`, `color-dialog*`, `change-icon*`, `shortcut-wizard*`, `shortcut-gone*`, `browse*`, `copy-progress`, `replace-*`, `move-read-only`, `paste-in-place`, `delete-for-good*`, `confirm-delete-*`, `empty-bin*`, `zip-*`, `extract*`, `open-with*`, `run-as*`, `photo*`, `mail-*`, `send-to-folder`, `file-properties*`, `shortcut-properties*`, `web-document*`.

The Recycle Bin, and My Documents, My Computer and My Network Places if they're turned on (in Desktop Items, or the first two by the Start menu's Show on Desktop), with the pictures picked for them in Desktop Items' Change Icon, then `~/Desktop`'s files and folders. Works: selecting, opening, arranging (Auto Arrange, Align to Grid and Show Desktop Icons too), dragging and dropping (to copy with Ctrl, to make shortcuts with Alt or Ctrl+Shift, and from other programs), renaming (all but the Recycle Bin, as XP), Delete, Shift+Delete, Cut, Copy and Paste, with XP's questions (about its own icons too), errors and progress dialog, Undo of the last ten of these (in the menu and with Ctrl+Z), Empty Recycle Bin, each file type's verbs (Open, Preview or Play, Edit, Print), the Photo Printing Wizard that Print opens on pictures, Open With's submenu and its dialog, what XP asks on opening a type no program opens, and its warning before one of the system's, Send To (a ZIP file, the desktop, mail, making pictures smaller if asked, My Documents, removable drives and what's in its own folder, `~/.config/winxp-wayland/SendTo`, which Run opens as `sendto`), a ZIP file's Extract All... and its Extraction Wizard, a program's shortcut's Run as (protected, or as another user) and Pin to Start menu, shortcuts (Create Shortcut, Paste Shortcut, dropping XP's own icons on a folder, New's Create Shortcut wizard and its Browse For Folder, asking about one whose file is gone), Properties of files, folders and several of them (the General tab, also with Alt+Enter: renaming, the program that opens the type, Read-only and Hidden), and of shortcuts (their target, folder, hot key, Run, comment and icon, Find Target, and Advanced's Run with different credentials; an Internet shortcut's address), hot keys (the Start menu's programs' too), Display Properties' Themes tab (Windows XP, those saved, which are XP's `.theme` files with the background, the saver and the pictures of XP's own icons, Save As, Delete, and a sample), its Desktop tab (the background, XP's own or My Pictures' or any by Browse..., its position and the desktop's colour, one of twenty or any by the Color dialog, which labels go by; Desktop Items), its Screen Saver tab (Blank or XP's default, Windows XP, which starts after Wait's minutes without input, unless a program holds it off as for a video; Preview), its Appearance tab (its preview, and Effects' smoothing of screen fonts, by Standard, ClearType or not at all, which every program follows, shadows under menus and hidden underlined letters) and its Settings tab (the resolution, which it asks whether to keep, and puts back after 15 s), New, the right-click menus and the keyboard. Menu items still to come are disabled, so grayed.

## Tasks

### desktop-paste-rare

- **check** Moving or deleting a folder that holds read-only files (ours: without asking about them).
- **check** Deleting what no Recycle Bin can take, as on a drive without one (ours: the system's error).
- **check** The menu's Delete with Shift held (ours: to the Recycle Bin).
- **check** What XP says when something in the Recycle Bin can't be deleted (ours: the error for a file, then the sound for emptying it).
- **check** Cancelling while a file is being replaced (ours: the old one stays).
- **check** Dropping on a folder on another drive (ours: copies). The XP VM has only one drive.
- **check** The Extraction Wizard's errors, whose texts are zipfldr's but were never seen: a full disk, a damaged file, an unknown compression method (ours: a warning for each file, and on to the next, but for a full disk). Replacing a read-only file, which has a question of its own (ours: the usual one).
- **check** Cancel while the Extraction Wizard extracts (ours: closes it, leaving out the file it's at), and a path too long for its last page (ours: cut with "...").
- **fix** The Photo Printing Wizard's Picture Selection selects one picture at a time; XP's list selects several with Ctrl, Shift or the rubber band.
- **check** Cancelling the Photo Printing Wizard's printing partway: what its last page says (ours: that pictures might not have printed correctly), and Esc and Close while it prints (ours: ask as Cancel Printing does). XP had sent all 45 pages before the question could be answered, even with its disk slowed to 20 kB/s.
- **check** The Photo Printing Wizard's printer list opened with no printer (ours: one blank row), and what its errors look like, but for the one on cancelling Print to File.
- **fix** XP asks before renaming a read-only file, and before undoing that ("Are you sure you want to rename the read-only file 'b1' to 'ro'?", Confirm File Rename, laid out as the question on moving one); ours renames it.
- **check** Undoing what was done to several files when some are gone (ours: an error, and nothing is undone), a deletion whose folder is gone (ours: an error), and the renaming of My Computer or My Documents (ours: not on Undo's list).
- **check** A picture with transparent parts sent smaller by Mail Recipient (ours: on white, as a JPEG).

### desktop-cleanup

- **build** The Desktop Cleanup Wizard, of Arrange Icons By's Run Desktop Cleanup Wizard (ours: disabled), which moves unused shortcuts to a folder, Unused Desktop Shortcuts. In Desktop Items too, its box and Clean Desktop Now (ours: disabled, the box clear).

### large-icons

- **build** Effects' Use large icons (ours: disabled).

### drag-outline

- **build** Effects' Show window contents while dragging, off, which drags and sizes an outline (ours: disabled, on).

### effects-programs

- **fix** Effects' Show shadows under menus and Hide underlined letters set the shell's alone; XP's set every program's, so GTK's and Qt's too.
- **check** Whether tooltips and balloons lose their shadow with the menus' (ours: the tray's tooltips and balloons do).

### cleartype

Effects' ClearType (scene `display-effects-cleartype`; `xp.sh probe smoothing cleartype`, and `pixels FONT TEXT` for what GDI draws) is FreeType's: coloured, but not GDI's glyphs.

- **fix** The glyphs, in most of their pixels. GDI takes six black or white samples across each pixel, without smoothing between rows, and averages a pixel's width of them around each third of it. It then blends them with a gamma of 1.4 (black on white: 255, 223, 191, 156, 116, 72, 0). FreeType's `lcdlight` filter is as wide, but smooths rows too, and doesn't correct. Drawn GDI's way from FreeType's outlines, some glyphs are exact and the rest differ by their hints: version 35 puts stems on whole pixels, 40 ignores hints across, and hinting at six times the width fits some. It takes a patch to FreeType.
- **fix** Title bars stay grey: labwc draws a title by itself, over the frame's bitmaps, where ClearType needs what's below it.
- **fix** The shell's text, drawn again, can lose the colour at its left and right edges until what's around it is drawn too (14 pixels of a task button's): GTK takes its bounds without the filter's extra pixel.
- **fix** Menus' and tooltips' shadows, by up to 69 levels at their corners: GTK's cairo renderer, the only one with ClearType, blurs them otherwise than the one they're fitted to.
- **fix** The shell's dialogs open at the change, such as Display Properties itself, are grey until they're opened anew.

### appearance-advanced

- **build** Appearance's Advanced (ours: disabled): Advanced Appearance, with what of its items' sizes, colours and fonts shows in the Windows XP style: the desktop's colour, icons' size, spacing and font. Its preview is of the classic style. Its colours have `color_button.rs`, whose Other... opens the Color dialog.

### font-sizes

- **build** Appearance's Font size: Large Fonts and Extra Large Fonts (ours: Normal alone), in the shell, labwc's frames, GTK and Qt.

### display-advanced

- **build** Display Properties' Settings' Advanced (ours: disabled): General's DPI setting, as the screen's scale; Adapter's List All Modes, with the sizes under 800x600 that the slider leaves out; and Monitor's refresh rate (ours: the one the screen prefers, or else the fastest).

### display-monitors

XP's VM has one graphics card, so what its Settings tab shows for several is in `themeui.dll`'s dialogs alone.

- **build** Display Properties' Settings with several screens (ours: the first one's resolution): them all as numbered monitors to drag into place, Display's list, the primary one and "Extend my Windows desktop onto this monitor".
- **check** What a screen saver shows on several screens (ours: the same one on each, its logo moving by itself).

### power-options

- **build** XP's Power Options, which the Screen Saver tab's Power... opens (ours: disabled): what of it a Linux session can set, such as turning the monitor off.

### own-properties

- **build** Properties of My Documents, My Computer (System Properties), My Network Places and the Recycle Bin, on the desktop and in the Start menu (ours: disabled); and of several icons with these among them.

### search

- **build** The menus' Search... (a folder's, a ZIP file's, My Documents' and My Computer's, on the desktop and in the Start menu; ours: disabled): XP's Search Results with its Search Companion, in the shell, starting in the folder clicked (the user's choice).
- **build** My Network Places' Search for Computers..., in the same window.

### file-properties-tabs

- **build** Properties' other tabs (ours: none): Summary, on files and several of them, and Customize, on folders and on files with folders.
- **build** The progress dialog, Applying Attributes..., while Properties sets those of many files (ours: nothing shows).
- **check** Properties of a program's own file, which shell32 gives a "Description:" (ours: any other file's).
- **check** Change on a type nobody knows (ours: Open With with its box for a description, as from the menu).
- **check** Whether renaming in Properties is on Undo's list (ours: yes).

### folder-sharing

- **build** A folder's Sharing and Security... (ours: disabled): its Properties at the Sharing tab, sharing it through Samba's user shares, which the NixOS module sets up (the user's choice).

### network-drives

- **build** Map Network Drive... and Disconnect Network Drive... (ours: disabled): XP's dialogs, in the shell, connecting through GVfs (the user's choice).

### desktop-right-drag

- **build** The rubber band with the right button: on release, XP opens the selection's menu where the button was pressed, not where it was let go.
- **build** Dragging icons with the right button (ours: nothing). **check** first what XP's menu on dropping offers for a file, a folder and XP's own icons.
- **build** Dropping text from another program: XP makes a scrap of it, and shows the plus (ours: refused). A web address too: **check** what XP makes of one.
- **fix** Ctrl+Esc in the middle of a drag opens the Start menu in both, but XP's closes when the button is let go; ours stays open after a click on the desktop.
- **check** Pressing or letting go of a key without moving the pointer while XP's own icons are dragged (ours: the pointer's sign can wait for the next motion).
- **check** On a plain colour, without a background: an icon's drag image, its label while it's renamed, and the insert mark (ours: as on a picture).

### browse-item-menu

- **build** The menu of an item in Browse For Folder's tree (ours: none): XP's for a folder has Open, Explore, Open, Search, Send To, Cut, Copy, Delete, Rename and Properties.
- **check** The menus of its files, drives, My Documents and My Computer.

### infotips

- **build** The desktop icons' info tips.
- **build** My Recent Documents' (the file's type, size and date).
- **build** Browse For Folder's: the whole name of a row that's cut off, over it.
- **build** A sound's artist and album, which its tile in the Open dialog shows too.

### desktop-file-types

- **ask** File names keep their extensions; XP hides known types', in Mail Recipient's message and the Open dialog too. Hide them as XP?
- **fix** New lists `~/Templates`' files (the session makes the folder with `xdg-user-dirs-update`), by name, without their extensions; XP lists its registry's `ShellNew` types (Briefcase, Bitmap Image, Wordpad Document, Rich Text Document, Text Document, Wave Sound, Compressed (zipped) Folder) in its own order. The icons are XP's already.
- **fix** Arrange Icons By's Type sorts by shared-mime-info's type names, and Properties and the Open dialog's Tiles show them, not XP's (a BMP file: XP's "Bitmap Image" first, ours "Windows BMP image" last).
- **fix** Text, audio and video types XP doesn't register (Markdown, Ogg, MKV ...) take XP's text file's or Media Player's icon, where XP shows its unknown file's. Those it registers are checked: text, HTML, XML, CSS, JavaScript, batch, registry, Word and RTF, BMP, JPEG, GIF, PNG, TIFF, ZIP, CAB, audio and video.
- **fix** A type given a program with Open With's "Always use the selected program" keeps its icon; XP's gets the program's small icon on a blank page.
- **fix** A program whose only icon is an SVG file (foot) has none on the desktop, in the Open dialog, in its shortcut's Properties or in Change Icon: gdk-pixbuf, which loads them there, has no SVG loader in the package (librsvg's). GTK's own images show them.
- **fix** An empty file has the unknown file's icon (seen on a `.txt`), whatever its name; XP goes by the extension.
- **fix** A `.dll`'s icon is a program's, on the desktop and in Caution (scene `open-with-caution`); XP's is a page with gears.
- **fix** Enter on Open With's check box should press OK, as in XP: GTK's checks it (`dialogs::enter_presses` makes up for it in Run As and Send Pictures via E-Mail).
- **check** The menu of a program's own file, XP's `.exe` (ours: any other file's, without Run as and Pin to Start menu).
- **check** Explore on a ZIP file with others or folders selected too (ours: from the ZIP file's menu, it alone; from a folder's, the folders alone). On folders and XP's own icons it opens each, as ours.
- **fix** A theme file (`.theme`, `application/x-theme`) has no icon or program of its own: XP's has its own icon.
- **check** What opening a theme file does (XP's probably opens Display Properties with it picked), and do it.
- **check** A font file's icon (ours: the unknown file's; XP's is the Fonts folder's).
- **check** XP's list of backgrounds shows a name all in capitals with only its first so (`HA.bmp` as Ha). Do its icons too? Ours: as the file has it.

### desktop-keys

- **fix** Renaming with several icons selected: XP renames them all, the others with a number after the name ("q", "q (1)"), and Undo takes them back one at a time; ours renames only the focused one.
- **fix** XP shows a focused icon's whole label while it isn't selected (moved to with Ctrl+arrows); ours cuts it to two lines, as an unselected one's.
- **check** Shift+arrows (ours: the range as Shift+click's), Ctrl+Space and Ctrl+A. Ctrl+arrows is checked: the focus alone moves (scene `desktop-menu-key-first`).
- **check** Which icon has the focus before any is clicked (ours: none).
- **fix** When the focused icon goes, as when it's moved or deleted, XP's focus goes to another one (scene `desktop-undo-move`: My Computer); ours goes to none.
- **fix** F2 alone doesn't make XP show the focus rectangle, ours does (scene `desktop-menu-undo`); perhaps no accelerator without Ctrl or Shift does (Delete, F5).
- **fix** Ctrl+D deletes in XP, as Delete.
- **check** Enter on several icons, some of them shortcuts whose files are gone (ours: opens them in turn, by their places in the list, waiting for each question's answer).
- **check** When XP stops showing the focus rectangle: after Ctrl+Esc in the middle of a drag it did (ours: never, until the shell restarts).

### desktop-arrange

- **check** Showing or hiding XP's own icons with Auto Arrange on, once icons were dragged into another order (ours: the new one goes last), and after arranging by another column (ours: sorted by that again).
- **check** Why XP's label shadows get darker, by up to 62 levels, on My Computer and the Recycle Bin when a file below them is Ctrl+clicked (ours: unchanged; scene `desktop-menu-mixed`). Perhaps XP draws them again over the old ones.
- **check** The order XP puts the shortcuts in that Create Shortcut makes to its own icons and files together. For My Documents, My Computer, the Recycle Bin and Folder: Folder's, My Computer's, My Documents', the Recycle Bin's, perhaps by name (ours: in the selection's order).
- **check** Where XP puts a new item when the cell nearest the menu's point is taken (ours: the first free cell).
- **check** Where icons go when the screen shrinks (ours: those off the grid to the first free cells; with Align to Grid off, they stay, perhaps off the screen).
- **check** While the icons are hidden: dropping files on the desktop (ours: as when they show), and Delete after pasting (ours: nothing is selected).
- **check** Whether taking My Computer or My Documents off the desktop is on Undo's list (ours: no).
- **check** Auto Arrange: where several dragged icons go (ours: together at the mark, in their order), and where XP's mark shows for them.
- **check** Auto Arrange: where a file added to the folder by another program goes (ours: last, as New's).
- **check** Whether XP keeps Auto Arrange and the column across Explorer's restarts (ours does).
- **check** Which column the menu marks before any is chosen (ours: Name).
- **check** Auto Arrange: where a file dropped with Ctrl or Alt goes, whose copy or shortcut is new (ours: last, as New's).

## Accepted

- My Computer's Manage is always disabled, on the desktop and in the Start menu (the user's choice): NixOS sets up services, users and disks from its configuration, so XP's Computer Management would have little to change.
- Arrange Icons By's Lock Web Items on Desktop is always disabled: ours has no web items to lock (the user's choice). XP's is enabled while the icons are hidden (scene `desktop-hidden`).
- **Display Properties' Themes tab:**
  - A white title in its sample is bolder in XP, as in Appearance's preview (`text-smoothing`, session.md). The sample's buttons, Recycle Bin and scroll bar's thumb, by up to 5 levels, and the edges of the tab's buttons, by 1 (scenes `display-themes`, `display-themes-picked`).
  - Glyphs (FreeType against GDI): a pixel in a "(".
  - Browse... opens in My Documents, where themes are saved; XP's opens in Program Files (scene `display-themes-browse`).
  - A file in its list that's no theme leaves what was chosen; XP takes the background away before it says so (scene `display-themes-bad`).
  - After Delete, the list has the focus; XP's goes with the button, and no key does anything until a click.
  - With a theme picked that has no picture, the Desktop tab's monitor shows its colour; XP's shows the colour that's set until Apply.
- **Display Properties' Desktop tab:**
  - A stretched background, by less than 1 level on average, 4 at most (how the mix of four pixels rounds).
  - It doesn't offer Web pages as backgrounds: ours has none on the desktop.
  - The edge round the Color button with the focus is darker in XP, by up to 73 levels: it draws the edge's shadow again over itself each time (scene `display-desktop-colored`).
  - The icons in its list, by 1 level in places, and the list's scroll thumb, by a pixel (rounding).
  - A picture chosen with Browse... isn't tinted in XP though it's selected, as others are (scene `display-desktop-browsed`).
  - While the Color button's palette is open, XP's title bar is inactive, and ours isn't: the palette is a popover, which takes no activation (scenes `display-desktop-colors*`).
- **The Color dialog:**
  - Its button Define Custom Colors >>, disabled as it opens in full, doesn't underline its access key, as in GTK's programs.
  - Glyphs (FreeType against GDI): 3 pixels in a "7". The buttons' edges by 1 level, and by up to 19 once a key is pressed, as XP draws them again over themselves.
  - XP leaves the focus rectangle behind on a custom colour that's added to with its access key, one for each.
- **Display Properties' Settings tab:**
  - Its one colour quality is Highest (32 bit), which every Wayland screen here has. XP's VM has Medium (16 bit) and High (24 bit).
  - Troubleshoot... is always disabled, as there's no Help and Support Center.
  - Glyphs (FreeType against GDI): a pixel in "More", 3 in a "7".
  - The icon and buttons of its question, by 1 level (scene `display-settings-ask`).
- **Display Properties' Screen Saver tab:**
  - The Windows XP saver's logo on its monitor, by up to 66 levels at its edges: GDI shrinks it with a filter that no common one fits (scene `display-saver`). On the whole screen it's exact.
  - Wait's edit when disabled and a few pixels of the groups' edges, by 1 to 5 levels (scene `display-saver-none`).
- **Display Properties' Appearance tab:**
  - Its preview's rounding, by 1 level, and the scroll bar's thumb, by up to 5 (scene `display-appearance`).
  - Once underlined letters always show, a disabled button, such as Apply, has none, as in GTK's programs (scene `display-effects-off`).
- **Effects' smoothing of screen fonts:**
  - ClearType is grey in GTK 4's programs, but for the shell: GTK 4 has none.
  - A GTK 3 program that's open at the change shows it only where it next draws, and ClearType in grey until it's started again: GTK 3 draws nothing anew for it, and keeps its fonts' settings.
- **Desktop Items:**
  - The Web tab's list is empty and all in it disabled, for the same reason; XP lists My Current Home Page.
  - The list's scroll thumb is a pixel shorter, and its pictures differ by 1 level in places (rounding); the "M" of "My" has a pixel more (FreeType against GDI).
- **Change Icon:**
  - XP's files are where `tools/extract-assets` put them, so its paths differ from XP's; without them, it opens at the icon theme's own picture. A name without a folder is looked for among them, where XP looks in its system folders too.
  - It takes PNG and SVG pictures too, and Browse... offers them: Linux programs have no icons inside.
  - A picture picked is copied, so it stays if its file goes; XP reads the file again.
  - The list's scroll thumb is up to a pixel off, and its pictures differ by 1 level in places (rounding).
- While the icons are hidden, dragging the wallpaper shows XP's "no" pointer: Internet Explorer draws it then, and drags it as a picture. Ours keeps the arrow.
- Undoing a deletion when another file has taken the name: XP replaces that one without asking, and it's lost; ours goes to the Recycle Bin.
- **Rounding:** a shortcut's icons in the question about replacing it, by 1 in under half their pixels, 2 at most; the icons' shadow, by 1 level in about half its pixels (XP's blur isn't exactly a count of the box's pixels, and no simple weighting fits it); a selected icon's tint, by 1; a cut icon, by 1 in most of its opaque pixels, 2 at most (XP's blend: colour premultiplied twice, at half opacity; no integer rounding of it fits exactly); the menus' drop shadow, by 1 or 2 in most of its pixels.
- XP draws some opaque icon pixels 1 level redder than its own bitmap (My Computer: 223 of 683).
- XP doesn't repaint the row 1px below a moved icon's rect, leaving its label's shadow's last row where it was and leaving it out where it lands. Selecting icons with Ctrl, Shift or the rubber band, it likewise leaves that row below the highlight, and leaves it out below an icon Ctrl+V pastes (scene `desktop-paste-key`).
- A drag starts 4px to the left or above, XP's at 5 (GTK's threshold, `drag-threshold` in the session's dconf, is the same both ways), and not within 100ms of the press (GTK's `MIN_TIME_TO_DND`).
- XP's drag image doesn't follow a 1px move; ours follows every move.
- The drag image, by 1 level, 2 at most where it fades (rounding).
- Icons that are dropped level with each other go in the order of the list, where XP has those made since it last sorted at the end; ours has every icon by name.
- **Dragged from another program:**
  - What's dropped goes where the pointer is, as if held by the icon's middle, several diagonally down: a drag doesn't say where in the icon it's held, nor how the icons lay in the window, as XP's does.
  - With Alt or Ctrl+Shift the pointer shows a plus, not the arrow, when the program doesn't offer to ask (Thunar): Wayland has no action for a link. The drop makes the shortcut all the same.
- A click in the rename box on a line that wraps after a space goes by the letters' places in Pango, 1 or 2px right of where they show (as XP's): GTK's text view finds the letter.
- Clicking the taskbar leaves the selection showing: our taskbar never takes the keyboard.
- A shortcut is a symbolic link, or a program's launcher copied: one whose file is moved or renamed leads nowhere, where XP finds the file on the same drive, or offers one like it ("Nearest match based on size, date, and type", with Fix it, Delete it and Cancel): a link knows only its file's path. So one to a folder that's gone shows the unknown file's icon, XP's the folder's. Its number goes before the extension ("t (2).txt"), XP's after the whole name: programs know a link's type by its extension.
- Arrange Icons By's Size and the question about replacing a shortcut go by the link's own size, a few dozen bytes, where XP's `.lnk` files have a few hundred.
- What's pasted from another program's window goes diagonally down, as from XP's Details view; from its other views, XP keeps the places the icons had in the window, which no clipboard here tells.
- The Recycle Bin's shortcut once kept the empty bin's icon in XP while the bin was full, even after Explorer restarted; otherwise it follows the bin, as ours does.
- **The Create Shortcut wizard:**
  - A shortcut can't have the name of a file or folder beside it, which XP's `.lnk` lets it: ours says so. Nor can its name start with a dot, which would hide it.
  - Arguments after a document are dropped: a symbolic link has none.
  - The location takes `~`, where XP's takes `%VARIABLES%`.
  - Its place is always XP's first (22,29), where XP's goes 22px right and 29 down for each window opened.
  - XP shows the caret at the end of the selected text (13px high), GTK none.
- **Files' verbs:**
  - Print is on text, pictures and PDF, what `lp` prints. XP has it on web pages, documents and fonts too, through their programs: a desktop entry can't say how its program prints.
  - Media files have no Queue-It-Up, Add to Playlist, Copy to CD or Device or Record, and web pages no Open in Same Window: no such verb reaches every player or browser here.
  - Edit opens pictures in the first program for them that isn't a viewer by its categories, and is grayed without one; XP always has Paint.
  - Print's question about installing a printer has the title Print, over the desktop; XP's is Notepad's, over its window. Yes opens CUPS' own pages.
- **The Photo Printing Wizard:**
  - Install Printer and Printing Preferences open CUPS' own pages, and the wizard reads the printers again once it's back in front: there are no such dialogs here.
  - The selected paper has its own name; XP's test printer calls it "Unspecified".
  - The preview's pictures: edges a pixel off in the 10 x 15 and wallet layouts (XP's rounding, which no rule tried fits), and where colours meet, by up to 142 levels in a row or column, as XP smooths scaled pictures and the printable area's outline otherwise. Picture Selection's, by 1 level, and by 19 to 77 along their edges and where colours meet.
  - "Generating preview..." and "loading picture" don't show: ours draws the preview at once, and adds each picture once it's read.
  - The layout list's scroll thumb is a pixel shorter (rounding).
- **Open With:**
  - A type is known by its contents too, as GIO has it: a text file of an extension nobody knows opens in the text editor, where XP asks.
  - "Always use the selected program" is for the content type, which can have several extensions (`.dll` and `.exe`); XP's is for the one extension, as ours is for one nobody knew.
  - The web is fileinfo.com's page of the extension: Microsoft's service for it is gone.
  - Browse says "Access is denied." of a file that isn't executable; XP lists any.
  - XP gives an extension the menu's verbs of the program chosen for it, such as Notepad's Edit; a desktop entry has none.
- **Run As:**
  - A protected program can write to `/tmp` and its runtime folder, which are empty and go with it: most need them here. XP denies it every folder.
  - A program protected, or run as another user, gets no session D-Bus, and one that leaves its first process ends with it when protected.
  - The error for a wrong password comes about 2 s later than XP's, PAM's own delay.
  - The administrator is `root`, first in the list, which often has no password here: the error is then the same.
- **Properties:**
  - Advanced... is always disabled: archiving, indexing, and NTFS' compression and encryption have no counterpart in Linux's file systems.
  - Read-only is the write permission: taken from everyone, given back to the owner alone. A symbolic link has none, so on several files with shortcuts it leaves those alone.
  - Hidden is the folder's `.hidden`, which GIO's and KDE's programs follow; others, such as `ls`, still list the file.
  - It opens at XP's first place (22,29), and 22px right and 29 down for each other one open, up to four; XP's goes on from any window opened before.
  - The icon by 2 levels at most, buttons by 1 (rounding). In Microsoft Sans Serif, the "M" has a pixel more (FreeType against GDI).
- **A shortcut's Properties** (scenes `shortcut-properties*`):
  - A link holds nothing but its target, so given a comment, an icon, a hot key or Run it becomes a desktop entry, which the shell follows as a link, but other programs don't. Without them it's a link again.
  - Start in is grayed but for a program's: what opens a file isn't told a folder. Read-only is grayed on a link, which has no permissions.
  - An emptied Target stays as it was. XP makes the shortcut one to My Computer, without asking.
  - A program typed by its name alone stays so; XP writes its path.
  - XP's for a console program has Options, Font, Layout and Colors too, for its console window. Ours opens the user's terminal, which has settings of its own.
  - Ctrl+Alt+F1 to F12 as a hot key do nothing: they switch Linux's terminals.
  - A hot key that several have is always the first's that XP gives it to at logon: the Start menu's, then the desktop's, by name. Until the next logon, XP leaves it to the one that has it.
  - Find Target on a shortcut to one of XP's own places opens the desktop's folder, as XP's does, but a file manager shows none of them there, so nothing is selected.
  - Change Icon with a target in the box that isn't there begins at shell32.dll's first icon; XP's at one that has nothing to do with it (a camera).
  - A grayed edit's ground is 1 level off in most of its pixels (rounding).
- **An Internet shortcut's Properties** (scenes `web-document*`):
  - Make this page available offline is grayed: no browser here keeps pages for it. Visits is always Unknown, where XP has Internet Explorer's count once there is one.
  - Words that aren't an address are refused, as an empty one is; XP makes them a search with MSN, long gone.
  - Given a file's path, it's a shortcut to the file from then on, with the Shortcut page; XP keeps it an Internet shortcut, to `file:///`.
  - Run and the hot key's second press, which brings back the window, work through the program's environment (`shortcut-start.patch`). They don't reach a window opened by a program that was already running (a second folder in Thunar), nor a program run as another user, whose environment labwc can't read.
  - Advanced's icon is on a ground 4 levels off the dialog's colour in XP, an accident of its own (488 pixels, scene `shortcut-properties-advanced`).
  - Compatibility is always as XP has it for its own programs, which can't have any. Its link opens nothing, as there's no Help and Support Center; its focus rectangle goes under the letters that reach it, XP's over them (6 pixels).
- **Send To:**
  - XP lists its floppy drive with no disk in it; ours a drive once there's something in it to copy to, by its label.
  - Without a mail program, Mail Recipient says so in Internet Explorer's words: XP always has Outlook Express. With one, the message is begun through the desktop portal, which knows how each program takes attachments.
  - Its icons, by 1 level (scene `send-to-folder`).
  - The shortcut attached for a folder or a link is a desktop entry, XP's a `.lnk`.
  - A GIF made smaller becomes a PNG, without its animation: gdk-pixbuf writes no GIFs. XP's stays a GIF.
  - Send Pictures via E-Mail (scenes `mail-pictures*`): the picture by up to 8 levels where its colours meet, as XP smooths scaled pictures; 9 pixels of glyphs, FreeType against GDI; the buttons' edges by 1 level, and once Tab is pressed Cancel's and the second radio button's by up to 49, as XP draws them again over themselves.
  - Alt+P goes to its link; XP's presses OK, the next control.
  - While a question or an error of the Compressed (zipped) Folders is open, XP's "Compressing..." still comes up after a second and takes the keyboard from it; ours waits.
  - Cancel stops at once; XP grays the button and goes on to the end of the file it's at. With several files sent, XP's bar is empty while it copies the ZIP file again for the next; ours is written once.
  - A file that can't be read leaves an empty ZIP file behind in XP, none in ours.
  - A shortcut goes into the ZIP file as a symbolic link, XP's as its `.lnk`. Names can have any characters, where XP refuses those outside its code page.
- **The Extraction Wizard:**
  - A ZIP file's Explore opens it as Open does, in the default program: nothing here shows it as a folder.
  - What would land outside the folder is left out, and nothing is written through a link there: XP has no links, and trusts the names.
  - Its place is always XP's first (44,58), as the Create Shortcut wizard's.
- **Browse For Folder:**
  - My Network Places isn't in the tree: what's on the network has no path here, and XP can't choose it either.
  - My Computer's first drive is the whole file system, "Local Disk (/)". A shortcut to it is My Computer's, which opens the same.
  - `*` opens one level, where XP opens all: under `/` that would never end.
  - XP shows the caret beside the selected name of a new folder, GTK none.
  - Left larger than its first size, it opens at that size for a moment.
  - Cancel's translucent edges (XP blends them twice, as Turn Off's), and by 1 level the icons and the other buttons' edges; the scroll bar's thumb, by 5 at most.
- A cut icon fades when files are cut in another program only once the desktop has the keyboard focus, and stays faded until then once they're pasted: Wayland tells only the focused program of the clipboard's changes.
- **The progress dialog:**
  - The time left can be 5 or 10 seconds off XP's, and moves on after a question where XP's stayed: XP's way of averaging the speed isn't known, only that it follows it slowly.
  - An empty file counts as 32 KB in the bar, found from which file each block came at: the blocks at the end of 1500 of them can be one off.
  - While the Recycle Bin is emptied, XP's appears later the slower the disk: 1.6 s after Yes at 1 MB/s, 7.3 s at 400 KB/s. Ours always after 1 s.
  - The Recycle Bin's items go through gvfs, a program of its own, at about 0.5 ms each (1200 in 0.56 s, 0.46 of it gvfs's); XP's 1500 within 0.1 s. So from about 2000 on, ours shows the dialog where XP's is done.
  - XP sometimes blanks a line for a moment between two files, and draws the dialog's first 70ms with an inactive title bar.
