#!/usr/bin/env python3
"""GTK windows laid out as XP's, to compare the GTK theme with XP (tools/scenes/gtk*-*).

  gtk-test [--gtk 3|4] find       Notepad's Find dialog, opened with Ctrl+F on "Hello"
  gtk-test [--gtk 3|4] notepad    Notepad's window: its menu bar over an empty text view
  gtk-test [--gtk 3|4] controls   scroll bars and progress bars, as xp.sh probe controls opens
  gtk-test [--gtk 3|4] settings   print the GTK settings the session gives programs
  gtk-test --gtk 3 attention      a window that wants attention 3 s after it opens: open
                                  another meanwhile, and its button flashes. Run it on X11
                                  (env GDK_BACKEND=x11 DISPLAY=:0): it sets the urgency hint

Run it in the test VM's session with dev/vm/ctl run gtk-test ...; nix/vm.nix wraps it with
PyGObject and both GTKs. Each control is put where dev/vm/xp.sh probe finds XP's, at XP's size,
so a difference is the theme's: how it draws a control, or a natural size larger than XP's.
"""

import sys

import gi

args = sys.argv[1:]
version = "4.0"
if args[:1] == ["--gtk"] and len(args) > 1:
    version = {"3": "3.0", "4": "4.0"}[args[1]]
    args = args[2:]
if len(args) != 1 or args[0] not in ("find", "notepad", "controls", "settings", "attention"):
    sys.exit(__doc__.strip())
gi.require_version("Gtk", version)
gi.require_version("Gdk", version)
from gi.repository import Gdk, GLib, Gtk

GTK4 = Gtk.get_major_version() == 4


def window(title, width, height):
    win = Gtk.Window(title=title)
    win.set_default_size(width, height)
    win.set_resizable(False)
    win.connect("destroy", lambda _: quit())
    return win


def set_child(parent, child):
    if GTK4:
        parent.set_child(child)
    else:
        parent.add(child)


def fixed(win, controls):
    """Put each (widget, x, y, width, height) at its client-area rect from XP's probe."""
    box = Gtk.Fixed()
    for widget, x, y, w, h in controls:
        widget.set_size_request(w, h)
        box.put(widget, x, y)
    set_child(win, box)


def label(text):
    return Gtk.Label(label=text, use_underline=True, xalign=0, yalign=0)


def check(text):
    return Gtk.CheckButton(label=text, use_underline=True)


def radio(text, group=None):
    if not GTK4:
        return Gtk.RadioButton.new_with_mnemonic_from_widget(group, text)
    widget = check(text)
    if group:
        widget.set_group(group)
    return widget


def font(win, css):
    """Give a window's text another font, as a program sets its own."""
    provider = Gtk.CssProvider()
    rule = f".gtk-test, .gtk-test * {{ {css} }}"
    if GTK4:
        win.add_css_class("gtk-test")
        provider.load_from_string(rule)
        add = Gtk.StyleContext.add_provider_for_display
        add(Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
    else:
        win.get_style_context().add_class("gtk-test")
        provider.load_from_data(rule.encode())
        add = Gtk.StyleContext.add_provider_for_screen
        add(Gdk.Screen.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)


def find():
    # XP: #32770 "Find" 71,198 360x133, client 74,227 354x101. Find Next, the default button,
    # is disabled while the text is empty.
    win = window("Find", 354, 101)
    # comdlg32's dialogs use "MS Shell Dlg", Microsoft Sans Serif, not the Tahoma of the
    # message font: its advances (tools/text-width.py) match XP's dialog, Tahoma's don't.
    font(win, 'font-family: "Microsoft Sans Serif";')
    entry = Gtk.Entry()
    what = label("Fi_nd what:")
    what.set_mnemonic_widget(entry)
    direction = Gtk.Frame(label="Direction")
    up = radio("_Up")
    down = radio("_Down", up)
    down.set_active(True)
    find_next = Gtk.Button(label="_Find Next", use_underline=True, sensitive=False)
    entry.connect("changed", lambda e: find_next.set_sensitive(bool(e.get_text())))
    cancel = Gtk.Button(label="Cancel")
    cancel.connect("clicked", lambda _: win.close())
    fixed(
        win,
        [
            (what, 6, 13, 63, 13),
            (entry, 71, 11, 192, 20),
            (check("Match _case"), 6, 68, 96, 20),
            (direction, 161, 42, 102, 46),
            (up, 167, 62, 38, 20),
            (down, 207, 62, 53, 20),
            (find_next, 273, 8, 75, 23),
            (cancel, 273, 37, 75, 23),
        ],
    )
    # XP underlines access keys in a dialog opened from the keyboard.
    win.set_mnemonics_visible(True)
    if GTK4:
        win.set_default_widget(find_next)
    else:
        find_next.set_can_default(True)
        find_next.grab_default()
    entry.grab_focus()
    return win


def notepad():
    # XP: Notepad 22,29 600x404: its menu bar at 26,59 592x20, then the edit control filling
    # its client area, 26,79 592x350, bordered, with both scroll bars always there.
    win = window("Untitled - Notepad", 592, 370)
    menus = [
        (
            "_File",
            [
                "_New\tn",
                "_Open...\to",
                "_Save\ts",
                "Save _As...",
                None,
                "Page Set_up...",
                "_Print...\tp",
                None,
                "E_xit",
            ],
        ),
        ("_Edit", ["_Undo", None, "Cu_t", "_Copy", "_Paste", "De_lete"]),
        ("F_ormat", ["_Word Wrap", "_Font..."]),
        ("_View", ["_Status Bar"]),
        ("_Help", ["_Help Topics", None, "_About Notepad"]),
    ]
    text = Gtk.TextView()
    scrolled = Gtk.ScrolledWindow()
    scrolled.set_policy(Gtk.PolicyType.ALWAYS, Gtk.PolicyType.ALWAYS)
    if GTK4:
        scrolled.set_has_frame(True)
    else:
        scrolled.set_shadow_type(Gtk.ShadowType.IN)
    set_child(scrolled, text)
    scrolled.set_vexpand(True)
    if GTK4:
        from gi.repository import Gio

        # Items need an action, or GTK greys them out.
        actions = Gio.SimpleActionGroup()
        actions.add_action(Gio.SimpleAction.new("none", None))
        win.insert_action_group("win", actions)
        model = Gio.Menu()
        for title, items in menus:
            menu, section = Gio.Menu(), Gio.Menu()
            for item in items:
                if item is None:
                    menu.append_section(None, section)
                    section = Gio.Menu()
                else:
                    # "Label\tkey": Ctrl+key, as XP's menus show it.
                    name, _, key = item.partition("\t")
                    entry = Gio.MenuItem.new(name, "win.none")
                    if key:
                        entry.set_attribute_value("accel", GLib.Variant("s", f"<Control>{key}"))
                    section.append_item(entry)
            menu.append_section(None, section)
            model.append_submenu(title, menu)
        bar = Gtk.PopoverMenuBar.new_from_model(model)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        box.append(bar)
        box.append(scrolled)
    else:
        bar = Gtk.MenuBar()
        for title, items in menus:
            top = Gtk.MenuItem(label=title, use_underline=True)
            menu = Gtk.Menu()
            for item in items:
                if item is None:
                    menu.append(Gtk.SeparatorMenuItem())
                    continue
                name, _, key = item.partition("\t")
                entry = Gtk.MenuItem(label=name, use_underline=True)
                if key:
                    entry.get_child().set_accel(
                        Gdk.keyval_from_name(key), Gdk.ModifierType.CONTROL_MASK
                    )
                menu.append(entry)
            top.set_submenu(menu)
            bar.append(top)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        box.pack_start(bar, False, False, 0)
        box.pack_start(scrolled, True, True, 0)
    set_child(win, box)
    return win


def controls():
    # As dev/vm/xp-probe/probe.c's controls window: client 330x175. A Win32 scroll bar's range
    # 0..max is upper max + 1 here, and one with nothing to scroll is disabled.
    win = window("Controls", 330, 175)
    items = []
    for orientation, x, y, w, h in [
        (Gtk.Orientation.VERTICAL, 10, 10, 17, 150),
        (Gtk.Orientation.VERTICAL, 37, 10, 17, 150),
        (Gtk.Orientation.VERTICAL, 64, 10, 17, 150),
        (Gtk.Orientation.HORIZONTAL, 91, 10, 200, 17),
        (Gtk.Orientation.HORIZONTAL, 91, 37, 200, 17),
        (Gtk.Orientation.HORIZONTAL, 91, 64, 200, 17),
    ]:
        upper, page, value = [(100, 20, 30), (1, 1, 0), (1000, 10, 500)][len(items) % 3]
        adjustment = Gtk.Adjustment(value=value, lower=0, upper=upper, page_size=page)
        bar = Gtk.Scrollbar(orientation=orientation, adjustment=adjustment)
        bar.set_sensitive(upper > page)
        items.append((bar, x, y, w, h))
    for y, fraction in [(91, 0), (119, 0.37), (147, 1)]:
        items.append((Gtk.ProgressBar(fraction=fraction), 91, y, 200, 18))
    vertical = Gtk.ProgressBar(fraction=0.37, orientation=Gtk.Orientation.VERTICAL, inverted=True)
    items.append((vertical, 301, 10, 18, 150))
    fixed(win, items)
    return win


def attention():
    win = window("Attention", 300, 100)

    def again():
        win.set_urgency_hint(True)
        return GLib.SOURCE_REMOVE

    GLib.timeout_add(3000, again)
    return win


def settings():
    if GTK4:
        Gtk.init()
    else:
        Gtk.init([])
    values = Gtk.Settings.get_default()
    for spec in sorted(values.list_properties(), key=lambda p: p.name):
        print(spec.name, values.get_property(spec.name))


def quit():
    if GTK4:
        loop.quit()
    else:
        Gtk.main_quit()


if args[0] == "settings":
    settings()
    sys.exit()
win = {"find": find, "notepad": notepad, "controls": controls, "attention": attention}[args[0]]()
if GTK4:
    loop = GLib.MainLoop()
    win.present()
    loop.run()
else:
    win.show_all()
    Gtk.main()
