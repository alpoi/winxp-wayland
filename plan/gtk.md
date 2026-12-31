# GTK theme

Code: `themes/gtk/Luna-Blue/`. Scenes: `gtk3-*`, `gtk4-*`, `tooltip`, `run`, `customize-notifications*`, `taskbar-properties*`. `gtk-test` opens the windows they compare.

Look-alikes for both GTKs, from XP's colours and metrics; with extracted assets, Luna's bitmaps. Compared with XP: buttons, check boxes, radios, scroll bars, progress bars, tooltips, the Find dialog, menus and menu bars; and in the shell's dialogs, GTK 4's combo box with an entry, drop-down list, and notebook with its tabs on top.

## Tasks

### gtk-fixes

- **fix** A focused button's dotted rectangle: GTK starts its dots at the corner, XP a pixel later, and XP inverts what's under them where ours are black (scenes `message-box-run`, `browse-key`).
- **fix** Buttons of an even width (Yes and No, 80px: scenes `message-box-delete`, `open-with-caution`; Cancel, 60px: `copy-progress`; 144px and 152px: `photo-printer`, `photo-printing`) blur a column of the top and bottom edges in the middle, by up to 60 levels: the halves' widths, `calc(50% - 7.5px)`, are whole only at odd ones.
- **fix** Check boxes' and radios' labels are 1px right of XP's. Open With, its question and Run As make up for it in `shell/data/style.css`: drop those rules then.
- **fix** A link's underline is a pixel higher than XP's (scene `open-with`).
- **fix** A focused check box or radio shows no focus: XP's has the dotted rectangle around its label, 15px high (scenes `extract-done`, `open-with-tab`, `run-as-key`).
- **fix** Progress bars, GTK 4: the track's far edge (4px from a horizontal bar's end, a vertical one's bottom) is flat where XP has a shading gradient along it, by up to 12 levels (its piece is one row). GTK 3 is within 2 (a linear stretch).
- **fix** Vertical progress bars: XP draws that shading line again just past the last chunk. Unchecked in a horizontal one, hidden there by the chunk rounding (Accepted).
- **fix** Notebooks: the last tab's bottom row, unselected, by 1 level over 8 pixels at the right of its middle. XP draws the last tab from [Tab.TabItemRightEdge]'s bitmap (its right edge 1px further in, and its middle's last column a level darker in that row), ours from [Tab.TabItem]'s cut short.
- **fix** A focused drop-down list shows no dotted rectangle; XP's has one around its highlight (scenes `photo-printer`, `photo-no-printer`).
- **fix** Text that changes or goes in place, as on going back in a wizard, leaves its top row behind and is itself drawn without it (scene `photo-back`, 38 pixels): GTK repaints the text's bounds, which `gsk_get_glyph_string_extents` measures without hinting, but draws it hinted, up to a row higher. It takes a GTK patch.
- **fix** GTK 3's menu shadow shows 2px above the menu.

### gtk-states

Hold a button with `down` on both VMs.

- **check** Pressed states; the scroll bar shaft's hot and pressed states.
- **check** The gripper on thumbs of 16px or less, which XP leaves out.
- **check** Focus on a button other than the default (XP takes the default look off the default button; ours keeps it).
- **check** The default button once the focus goes to a check box: XP's blue changes, by up to 19 levels (scene `open-with-tab`); ours doesn't.
- **check** The drop-down button's hot, pressed and disabled states.

### gtk-widgets

- **build** GTK 3's notebooks (unstyled).
- **check** GTK 3's combo boxes; GTK 3's and the deprecated GTK 4 ones without an entry.
- **check** A drop-down list long enough to scroll.
- **check** Lists, and every widget not in the scenes above.
- **check** Notebooks: tabs other than on top, more than two tabs (which XP draws narrower: seen only on the last), disabled tabs, and keyboard focus on a tab.

## Accepted

CSS can't reach these; they would take a patched GTK, which we don't carry.

- **Rounding, by 1 level:** translucent edges of buttons, check boxes and radios.
- **Buttons:**
  - In GTK 3, the top and bottom shadow is 6-8 levels light over the right half (a border image can't split it as XP does).
  - Disabled buttons and labels don't underline access keys (scene `run-as-key`), nor does a button enabled after it was made disabled.
- **Scroll bars:**
  - The thumb, normal and hot, by up to 4 levels: XP stretches its middle by nearest neighbour, GTK linearly.
  - GTK places the thumb rounding down, XP to nearest, so it can sit 1px before XP's.
  - The gripper is sharp only on thumbs of odd length (GTK doesn't round a background's position).
  - XP squeezes the thumb's ends on its smallest, 8px thumb; ours don't.
  - GTK 4's have no arrow buttons, so ours are drawn and do nothing, and show neither hot nor pressed.
  - With nothing to scroll, GTK shows a full-length thumb where XP disables it (Notepad's).
- **Progress bars:** XP fills a bar in whole chunks, rounding up, where GTK can end on a part of one.
- **Menus:**
  - GTK 4 starts the shortcut column after the widest label that has a shortcut, XP after the widest of all labels, so a menu whose widest label has none is narrower than XP's (Notepad's File menu: 130px, XP's 150px).
  - GTK 3 draws shortcuts inside each item's label, flush right, so its menus come out wider (Notepad's File menu by 9px, its shortcuts 7px right of XP's).
- **Combo boxes:** up to 3 levels on 7 pixels of the drop-down button's glyph.
- **Drop-down lists:** one shorter than 42px (3 items) is 42px tall: GTK makes room for its scroll bar's arrows even when it shows none (Customize Notifications turns its scroll bar off).
- **Notebooks:**
  - The pane's middle, which shows 2px wide left of the page, by 1 level in some pixels (GTK stretches it linearly, XP by nearest neighbour).
  - A group box (GtkFrame) on a page puts its label on a patch of the dialog's colour, where XP's shows the page through it (the shell draws its own, `group_box.rs`).
