# GTK theme

Code: `themes/gtk/Luna-Blue/`. Scenes: `gtk3-*`, `gtk4-*`, `tooltip`, `run`, `customize-notifications*`, `taskbar-properties*`. `gtk-test` opens the windows they compare.

Look-alikes for both GTKs, from XP's colours and metrics; with extracted assets, Luna's bitmaps. Compared with XP: buttons, check boxes, radios, scroll bars, progress bars, tooltips, the Find dialog, menus and menu bars; and in the shell's dialogs, GTK 4's combo box with an entry, drop-down list, and notebook with its tabs on top.

## Tasks

### gtk-states

Hold a button with `down` on both VMs.

- **check** Pressed states; the scroll bar shaft's hot and pressed states.
- **fix** The gripper on thumbs of 16px or less, which XP leaves out: ours has it (seen on one of 15px, scene `display-desktop`).
- **check** Focus on a button other than the default (XP takes the default look off the default button; ours keeps it).
- **check** The default button once the focus goes to a check box: XP's blue changes, by up to 19 levels (scene `open-with-tab`), as with the focus in a list (`display-desktop`); ours doesn't.
- **check** The drop-down button's hot and pressed states.
- **fix** A click on a tab hides the access keys on its page in Desktop Items and Display Properties, as in files' Properties (scene `desktop-items-web`); ours does there alone. Probably in Taskbar and Start Menu Properties too.
- **fix** The focus rectangle of a check box on a notebook's page: ours is black, as on a dialog; XP's dots invert the page, so differ by up to 55 levels (scenes `desktop-items`, `file-properties-text`).
- **check** The focus rectangle of Run As's Protect box: which pixels its dots are.

### gtk-widgets

- **build** GTK 3's notebooks (unstyled).
- **fix** XP's tabs are at least 42px wide, the title 6px in; ours fit the title (Desktop Items sets its own).
- **check** GTK 3's combo boxes; GTK 3's and the deprecated GTK 4 ones without an entry.
- **fix** With a drop-down list open, XP's box shows the row the keys are on, which has a dotted focus rectangle; ours shows the choice until Enter, and has no rectangle (scene `shortcut-properties-run`).
- **fix** With the list closed, the arrows, Home, End and letters choose in XP, and Enter presses the default button. Ours opens the list, but in a shortcut's Run (`dialogs::combo_keys`).
- **check** A drop-down list long enough to scroll.
- **fix** A drop-down list that doesn't fit above the taskbar opens upwards, as labwc keeps popups in the work area; XP's goes over the taskbar (scene `open-dialog-types`).
- **fix** What's behind shows through GTK's own file dialog, which other programs open from the desktop portal: its bars and side pane have no background, with their text white.
- **check** Lists, and every widget not in the scenes above.
- **check** Notebooks: tabs other than on top, more than two tabs (which XP draws narrower: seen only on the last), disabled tabs, and keyboard focus on a tab.

## Accepted

CSS can't reach these; they would take a patched GTK, which we don't carry.

- **Glyphs, FreeType against GDI:** the "M" in "Match case" has a pixel more (Microsoft Sans Serif).
- **Rounding, by 1 level:** translucent edges of buttons, check boxes and radios.
- **Buttons:**
  - In GTK 3, the top and bottom shadow is 6-8 levels light over the right half (a border image can't split it as XP does).
  - In GTK 3, the focus rectangle's dots are black, smoothed, and start at the corner, a pixel before XP's (GTK draws them, and a border image covers any others).
  - Focused and hovered, the dots at the sides are one colour where XP's follow the bitmap, by up to 58 levels (over orange, no blend mode gives XP's). Focused and pressed, the first dots from each corner, by up to 10 levels.
  - Focused, in a height other than 23px, the side dots' colours are stretched linearly.
  - Disabled buttons and labels don't underline access keys (scene `run-as-key`), nor does a button enabled after it was made disabled.
- **Scroll bars:**
  - The thumb, normal and hot, by up to 4 levels: XP stretches its middle by nearest neighbour, GTK linearly.
  - GTK places the thumb rounding down, XP to nearest, so it can sit 1px before XP's.
  - The gripper is sharp only on thumbs of odd length (GTK doesn't round a background's position).
  - XP squeezes the thumb's ends on its smallest, 8px thumb; ours don't.
  - GTK 4's have no arrow buttons, so ours are drawn and do nothing, and show neither hot nor pressed.
  - With nothing to scroll, GTK shows a full-length thumb where XP disables it (Notepad's).
- **Progress bars:** XP fills a bar in whole chunks, rounding up, where GTK can end on a part of one. A bar of a thickness other than 18px has the shading at its far edge stretched; XP, at 18px, cuts it instead.
- **Check boxes and radios:**
  - The focus rectangle goes round the label's whole allocation, which GTK stretches over a button larger than it needs; XP's goes round the text (the shell's do too: `check_box` in `dialogs.rs`). In GTK 3 it's always a row taller than XP's.
  - Its dots start at the corner, as in XP's 16px controls. XP counts them from the control's corner, so in others they can start a pixel later (Run As's are set right in the shell).
- **Menus:**
  - The shadow, by up to 7 levels in GTK 4 and 5 in GTK 3 (their blurs aren't Gaussian).
  - GTK 4 starts the shortcut column after the widest label that has a shortcut, XP after the widest of all labels, so a menu whose widest label has none is narrower than XP's (Notepad's File menu: 130px, XP's 150px).
  - GTK 3 draws shortcuts inside each item's label, flush right, so its menus come out wider (Notepad's File menu by 9px, its shortcuts 7px right of XP's).
- **Combo boxes:** up to 3 levels on 7 pixels of the drop-down button's glyph.
- **Drop-down lists:** one shorter than 42px (3 items) is 42px tall: GTK makes room for its scroll bar's arrows even when it shows none (Customize Notifications turns its scroll bar off).
- **Notebooks:**
  - The pane's middle, which shows 2px wide left of the page, by 1 level in some pixels (GTK stretches it linearly, XP by nearest neighbour).
  - A group box (GtkFrame) on a page puts its label on a patch of the dialog's colour, where XP's shows the page through it (the shell draws its own, `group_box.rs`).
