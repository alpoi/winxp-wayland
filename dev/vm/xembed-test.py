#!/usr/bin/env python3
"""A tray icon through the X11 tray (XEmbed), as programs with no StatusNotifierItem show theirs.

  xembed-test   GTK 3's GtkStatusIcon, on Xwayland: XP's Volume icon, titled "Volume", with a
                menu on right click. A click toggles it to the Safely Remove Hardware icon.

Run it in the test VM's session with dev/vm/ctl run xembed-test; nix/vm.nix wraps it with
PyGObject. winxp-xembed (shell/src/xembed) docks it and gives the shell an item for it. What the
icon gets (clicks, the wheel, menu items) is printed; ctl run discards that
(dev/vm/README.md says how to read it).
"""

import os

os.environ["GDK_BACKEND"] = "x11"

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

ICONS = ("audio-volume-high", "media-eject")


def say(*what):
    print("xembed-test:", *what, flush=True)


def main():
    Gtk.init()
    icon = Gtk.StatusIcon.new_from_icon_name(ICONS[0])
    icon.set_title("Volume")
    icon.set_name("xembed-test")
    menu = Gtk.Menu()
    for label in ("Open Volume Control", "Adjust Audio Properties"):
        item = Gtk.MenuItem.new_with_label(label)
        item.connect("activate", lambda _, label=label: say("menu", label))
        menu.append(item)
    menu.show_all()

    def activate(_):
        name = ICONS[1] if icon.get_icon_name() == ICONS[0] else ICONS[0]
        say("activate, now", name)
        icon.set_from_icon_name(name)

    def popup(_, button, time):
        say("popup-menu", button)
        menu.popup(None, None, Gtk.StatusIcon.position_menu, icon, button, time)

    def press(_, event):
        say("button-press", event.button, int(event.x_root), int(event.y_root))
        return False

    def scroll(_, event):
        say("scroll", event.direction.value_nick)
        return False

    icon.connect("activate", activate)
    icon.connect("popup-menu", popup)
    icon.connect("button-press-event", press)
    icon.connect("scroll-event", scroll)
    Gtk.main()


main()
