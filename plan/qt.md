# Qt theme

Code: `qt/`, a platform theme (fonts, colours, behaviour) and a style, built against the pinned Qt's private API. Scenes: `qt-*`. `qt-test` opens the windows they compare; `tools/compare-text` checks text metrics over 95 fonts and sizes.

Compared with XP: push buttons, check boxes, radios, group boxes, edits, scroll bars, progress bars, combo boxes, tab widgets, spin boxes, sliders, list and tree views, tool bars and buttons, tooltips, menus and menu bars.

## Tasks

### qt-focus-cues

- **fix** Access keys are always underlined, and focus rectangles always drawn: XP hides both until the keyboard is used (a tab clicked shows ours, scene `qt-tabs-first`; a menu opened with a click, `qt-menu`, and the menu bar, `qt-menubar-hot`).
- **check** A focused button's focus rectangle.

### qt-fixes

- **fix** Tooltips are 2px further right and 11px lower: Qt places them by its pointer's size, which it takes to be 32px.
- **fix** Combo boxes don't show their current item's icon (Qt's file dialog's Look in).
- **fix** A spin box taller than 20px centres its text; XP's edit keeps it at the top.
- **fix** A disabled button that is checked has a grey icon; XP draws a 32-bit icon in full colour there.
- **fix** A window's first line of tool bars is 1px taller, above its buttons (Qt's margins are the same all round), and a bar ends right after its last button, where XP leaves 5px.
- **fix** Tabs on the left and right can be 1px shorter than XP's (General, Options: 49 for 50).

### qt-inputs

Hold a button with `down` on both VMs.

- **check** Buttons: hot, pressed and focused.
- **check** Check boxes, radios and edits: disabled.
- **check** Spin boxes: the down button hot, the up button pressed, a focused one's selected text, without a frame, with plus and minus signs (drawn as arrows).
- **check** Sliders: hot, pressed and focused thumbs other than the one pointing down; ticks closer than a pixel (ours are drawn at most one a pixel).
- **check** Date and time edits (drawn as spin boxes, or combo boxes with a calendar).
- **check** Combo boxes: the button pressed, a focused edit's selected text, a list long enough to scroll, fonts other than Tahoma 8pt.
- **check** Scroll bars: pressed states, the shaft's hot and pressed states.
- **check** Progress bars: busy (no range: the Windows style's), and their text (the Windows style's, beside the bar).

### qt-menus-toolbars

- **check** Menus: check marks, icons, submenus and their arrows, disabled and default items, one long enough to scroll, the shadow over anything but white.
- **check** Tool buttons: the menu part held down, checked with a menu, disabled arrows, icons other than 16px, a menu's arrow beside text and an icon when pressed, text alone in a bar of icons, the keyboard's focus (drawn as hot), arrow buttons (the Windows style's arrows).
- **check** Tool bars: vertical and floating, the chevron pressed.
- **check** Tooltips: over several lines, near the screen's edges, and how long they stay.

### qt-views

- **check** List and tree views: check boxes, disabled items, a current item that isn't selected, a tree's columns past the first, cut-off or wrapped text, a selected icon without the focus (ours is plain), rows of odd height in a tree.
- **check** A list box's icons, and disabled.
- **check** Item views' text margin outside a combo box's list.
- **check** A `QListView`'s icon mode, and tables (the Windows style's, with our headers and selection colours).
- **check** Headers: icons, centred text, text too long beside a sort arrow, vertical ones.

### qt-tabs

- **check** Icons; hot, focused and disabled tabs at the bottom, left and right; a disabled tab (drawn with [Tab.TabItem]'s disabled frame; Win32 has none).
- **check** Tabs too many for the bar (XP's scroll with an up-down control, Qt's with its own buttons).
- **check** A tab bar without a tab widget; document mode.

### qt-mirrored

- **check** Right-to-left spin boxes, scroll bars, tabs, list and tree views, and tool bars.
- **ask** Qt 5 programs aren't themed (Qt 6 only). Leave them?

## Accepted

- **Rounding, by 1 level:** buttons' and radios' translucent edges; tool buttons' icons (XP's blend of 32-bit icons: black is 1,1,1).
- Glyphs' pixels, FreeType against GDI: one of the "M" in "Match case", and in `tools/compare-text`'s line, whose ink is 1px higher in Tahoma 8px (regular and bold), Arial 18px and Franklin Gothic Medium 23px, 1px higher and further left in Lucida Console 8px, and 1px wider in Lucida Console 11px.
- A click on a menu's shadow goes to the menu, which ignores it; XP's shadow lets it through to the window below.
- A vertical slider's least value is at the bottom (Qt's default; `invertedAppearance` turns it over), a Win32 trackbar's at the top.
- Tabs at the bottom, left and right: XP's comctl32 draws them from the top's bitmaps without turning them, apart from the pane, and without text on the left and right. Ours face outwards and join the pane, which reaches 2px further at the bottom and right; on the left the text reads upwards, on the right downwards.
