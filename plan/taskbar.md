# Taskbar

Code: `shell/src/taskbar.rs`, `tasks.rs`, `group_menu.rs`, `clock.rs`; the tray, `tray*.rs` and `winxp-xembed` (`shell/src/xembed/`); its dialogs, `notifications.rs` and `properties.rs`. Scenes: `taskbar*`, `task-*`, `tray*`, `clock`, `customize-notifications*`. `tray-test` and `xembed-test` make tray icons.

Works: the bar, Start button, tray and clock; task buttons in every state, grouped as XP's, with their menus; flashing for windows that want attention. Tray icons from StatusNotifierItems, and from X11 programs through `winxp-xembed`; Hide inactive icons, the chevron and its slide. Customize Notifications, and Taskbar and Start Menu Properties, which disables what can't change yet.

## Tasks

### quick-launch

- **build** Quick Launch (XP's default shows it), its box in Properties, and its part of Properties' taskbar preview.
- **build** The taskbar menu's Toolbars, with its submenu (ours: disabled, no submenu).
- **build** Show the Desktop, in Quick Launch and the taskbar's menu.

### taskbar-options

Unlocking XP's taskbar changes its bands for good (CLAUDE.md): do it only on a throwaway copy of its disk.

- **build** Properties' boxes: auto-hide, unlocking (and the menu's Lock the Taskbar, now checked and disabled), ungrouping, hiding the clock.
- **build** The menus' Task Manager and Adjust Date/Time.
- **check** Properties' keys (Ctrl+Tab and so on).
- **check** Whether Customize Notifications' OK should wait for Properties' OK or Apply (ours applies at once).

### balloon-tips

- **build** The shell takes notifications (org.freedesktop.Notifications) and shows them as XP's balloons, pointing at their tray icon. `shell/src/balloon.rs` draws XP's balloon without a title, icon or Close button.

### tray-system-icons

Needs: `balloon-tips`

- **build** XP's Volume, network and Safely Remove Hardware icons. Now only what programs register shows.

### task-groups

- **build** A flashing window's item in the group menu (`FlashButtonGroupMenu`).
- **check** Which group XP ungroups when the most recently active one wouldn't fit but another would (ours stops).
- **check** A group's menu with more windows than fit on the screen (ours: goes off it). XP's other menus scroll between two arrows, as ours in `tall_menu.rs`.

### tray-behaviour

- **fix** XP leaves the chevron lit while it slides from under the pointer; ours is lit only under it.
- **fix** XP shows an icon's tooltip again only after another's; ours whenever the pointer rests.
- **fix** The tray's background is stretched over less width than XP's.
- **check** What XP does with an icon's double click (ours: two Activates).
- **check** Tooltips over two lines (an item's description).
- **check** The slide's first jump of an icon's width, measured only with two hidden icons side by side; the slide with shown icons between hidden ones.
- **check** XP forgets an icon unseen for `Icon Cleanup Time` (6, its unit unread); ours keeps every icon.

### customize-notifications

- **check** The order of Past Items (ours: last seen first).
- **check** The room to scroll past the last item (21px, measured with two groups of five and one).
- **check** The list's keys but Up, Down, Home and End.
- **check** Whether Restore Defaults also restarts each icon's hour (ours doesn't).

### tray-x11

- **check** Icons that draw without alpha (ignoring `_NET_SYSTEM_TRAY_VISUAL`) or at another size.
- **check** Wine's.

### clock-locales

- **fix** The clock's long-date tooltip outside English locales: XP has a pattern per locale (`xp.sh probe locale 0x407`: "Donnerstag, 17. Dezember 2026"; French "jeudi 17 décembre 2026"; Japanese "2026年12月17日", unpadded), ours derives one from glibc's short date ("17 Dezember 2026"; Japanese padded, "12月07日").

## Accepted

- **Rounding, by 1 level:** the Start button's flag; the chevron in some pixels (its alpha's blend); most of the tray icons' pixels (XP draws each opaque channel of 128 or less 1 level brighter, as (c·255 + 384) / 256, and its blend of the see-through ones differs by 1 too); Customize Notifications' icons in some pixels; Properties' tabs and pane in some pixels (the GTK theme's notebook).
- The menus' drop shadow, by 1 or 2 levels in most of its pixels; the tray tooltips', by 1 to 3.
- FreeType's glyphs against GDI's: "start"; in Properties' "Start Menu", the "M" has a pixel more (Microsoft Sans Serif).
- XP draws two of the Volume icon's see-through edge pixels yellowish in Customize Notifications, selected or not.
- XP shows the default item of a tray icon's menu (what double-clicking does) in bold; a dbusmenu has none, so ours shows none, and the menu is narrower by the bold's width. Its items' icons are left out: XP's programs' tray menus are plain.
- A passive item (SNI `Status`) hides behind the chevron as an inactive icon; XP has no such status.
- After an icon is used while the hidden ones show, XP's tray stayed wide when the pointer left (twice), and a click where the chevron had been left it wide with no chevron, an icon wrapped out of sight; ours shows the used icon among the others and narrows as usual.
- An item's name in Customize Notifications is its tooltip's first line.
- An X11 icon's tooltip is its window's title (`_NET_WM_NAME`), shown by the tray: the program's own never shows, as the pointer never reaches its window. Its item is shown and hidden with XEmbed's mapped flag.
