#!/usr/bin/env python3
"""Tray icons as XP's notification area shows them, to compare ours with it (tools/scenes/tray*).

  tray-test         XP's three: Volume, Safely Remove Hardware and Windows Security Alerts,
                    each with XP's menu
  tray-test --more  and a fourth, whose menu has a submenu, check marks, radio items, a
                    disabled item, an icon and a separator; clicking it toggles NeedsAttention

Run it in the test VM's session with dev/vm/ctl run tray-test; nix/vm.nix wraps it with
PyGObject. Each is a StatusNotifierItem with a dbusmenu, registered with the shell's watcher in
the order XP added them (it adds each new icon on the left). What the shell asks of them
(Activate, SecondaryActivate, Scroll, ContextMenu and menu clicks) is printed; ctl run discards
that (dev/vm/README.md says how to read it). Their icons are named, as XP's in the
extracted icon theme.
"""

import os
import sys

from gi.repository import Gio, GLib

ITEM_XML = """<node><interface name="org.kde.StatusNotifierItem">
  <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
  <property name="Category" type="s" access="read"/>
  <property name="Id" type="s" access="read"/>
  <property name="Title" type="s" access="read"/>
  <property name="Status" type="s" access="read"/>
  <property name="IconName" type="s" access="read"/>
  <property name="AttentionIconName" type="s" access="read"/>
  <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
  <property name="ItemIsMenu" type="b" access="read"/>
  <property name="Menu" type="o" access="read"/>
  <signal name="NewIcon"/>
  <signal name="NewStatus"><arg type="s"/></signal>
</interface></node>"""

MENU_XML = """<node><interface name="com.canonical.dbusmenu">
  <method name="GetLayout">
    <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
    <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
  </method>
  <method name="Event">
    <arg type="i" direction="in"/><arg type="s" direction="in"/>
    <arg type="v" direction="in"/><arg type="u" direction="in"/>
  </method>
  <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
  <property name="Version" type="u" access="read"/>
  <property name="Status" type="s" access="read"/>
</interface></node>"""

# (title, icon, menu): XP's own, its menus as xp.sh probe items lists them. A menu entry is a
# label, None for a separator, or (label, properties, children).
ITEMS = [
    (
        "Windows Security Alerts",
        "security-low",
        ["Open Security Center", "Go to Microsoft Security Web Site"],
    ),
    ("Safely Remove Hardware", "media-eject", ["_Safely Remove Hardware"]),
    ("Volume", "audio-volume-high", ["_Open Volume Control", "_Adjust Audio Properties"]),
]
MORE = (
    "Everything",
    "computer",
    [
        ("_Checked", {"toggle-type": "checkmark", "toggle-state": 1}, []),
        ("_Unchecked", {"toggle-type": "checkmark", "toggle-state": 0}, []),
        None,
        ("_Radio on", {"toggle-type": "radio", "toggle-state": 1}, []),
        ("Radio _off", {"toggle-type": "radio", "toggle-state": 0}, []),
        None,
        ("_Disabled", {"enabled": False}, []),
        ("_Hidden", {"visible": False}, []),
        ("With an _icon (left out)", {"icon-name": "folder"}, []),
        ("_More", {}, ["_First", "_Second"]),
    ],
)

TYPES = {"toggle-type": "s", "toggle-state": "i", "enabled": "b", "visible": "b", "icon-name": "s"}


def layout(entries, ids):
    """The menu's children as dbusmenu nodes, numbering them from ids' next."""
    nodes = []
    for entry in entries:
        if entry is None:
            entry = ("", {"type": "separator"}, [])
        elif isinstance(entry, str):
            entry = (entry, {}, [])
        label, props, children = entry
        node_id = next(ids)
        values = {"label": GLib.Variant("s", label)}
        for key, value in props.items():
            values[key] = GLib.Variant(TYPES.get(key, "s"), value)
        if children:
            values["children-display"] = GLib.Variant("s", "submenu")
        nodes.append(GLib.Variant("(ia{sv}av)", (node_id, values, layout(children, ids))))
    return nodes


def labels(entries, ids, out):
    """Each item's label by its id, numbered as layout numbers them."""
    for entry in entries:
        if isinstance(entry, tuple):
            out[next(ids)] = entry[0]
            labels(entry[2], ids, out)
        else:
            out[next(ids)] = entry or "-"
    return out


def counter():
    n = 1
    while True:
        yield n
        n += 1


class Item:
    def __init__(self, bus, n, title, icon, menu):
        self.title, self.icon, self.menu = title, icon, menu
        self.status = "Active"
        self.path = f"/tray_test/{n}"
        self.bus = bus
        item = Gio.DBusNodeInfo.new_for_xml(ITEM_XML).interfaces[0]
        bus.register_object(self.path, item, self.call, self.get, None)
        menu_info = Gio.DBusNodeInfo.new_for_xml(MENU_XML).interfaces[0]
        bus.register_object(self.path + "/menu", menu_info, self.menu_call, self.menu_get, None)

    def say(self, *words):
        print(self.title + ":", *words, flush=True)

    def call(self, _bus, _sender, _path, _iface, method, params, invocation):
        self.say(method, *params.unpack())
        if method == "Activate" and self.title == MORE[0]:
            self.status = "Active" if self.status == "NeedsAttention" else "NeedsAttention"
            self.bus.emit_signal(
                None, self.path, "org.kde.StatusNotifierItem", "NewStatus",
                GLib.Variant("(s)", (self.status,)),
            )  # fmt: skip
        invocation.return_value(None)

    def get(self, _bus, _sender, _path, _iface, name):
        values = {
            "Category": ("s", "Hardware"),
            "Id": ("s", self.title),
            "Title": ("s", self.title),
            "Status": ("s", self.status),
            "IconName": ("s", self.icon),
            "AttentionIconName": ("s", "security-low"),
            "ToolTip": ("(sa(iiay)ss)", ("", [], self.title, "")),
            "ItemIsMenu": ("b", False),
            "Menu": ("o", self.path + "/menu"),
        }
        return GLib.Variant(*values[name])

    def menu_call(self, _bus, _sender, _path, _iface, method, params, invocation):
        if method != "Event":
            self.say(method, *params.unpack())
        if method == "GetLayout":
            root = (0, {}, layout(self.menu, counter()))
            invocation.return_value(GLib.Variant("(u(ia{sv}av))", (1, root)))
        elif method == "Event":
            node_id, event = params.unpack()[:2]
            self.say("menu", event, labels(self.menu, counter(), {}).get(node_id, node_id))
            invocation.return_value(None)
        else:
            invocation.return_value(GLib.Variant("(b)", (False,)))

    def menu_get(self, _bus, _sender, _path, _iface, name):
        return GLib.Variant("u", 3) if name == "Version" else GLib.Variant("s", "normal")


def main():
    args = sys.argv[1:]
    if args not in ([], ["--more"]):
        sys.exit(__doc__.strip())
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    items = ITEMS + ([MORE] if args else [])
    kept = [Item(bus, n, *spec) for n, spec in enumerate(items)]
    # The first under a bus name, at /StatusNotifierItem, as KDE's programs register; the
    # others by object path, as libappindicator's do.
    first = kept[0]
    name = f"org.kde.StatusNotifierItem-{os.getpid()}-1"
    item = Gio.DBusNodeInfo.new_for_xml(ITEM_XML).interfaces[0]
    bus.register_object("/StatusNotifierItem", item, first.call, first.get, None)
    Gio.bus_own_name_on_connection(bus, name, Gio.BusNameOwnerFlags.NONE, None, None)

    def register(services):
        if not services:
            return
        bus.call(
            "org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher",
            "org.kde.StatusNotifierWatcher", "RegisterStatusNotifierItem",
            GLib.Variant("(s)", (services[0],)), None, Gio.DBusCallFlags.NONE, -1, None,
            lambda b, r: (b.call_finish(r), GLib.timeout_add(100, register, services[1:])),
        )  # fmt: skip

    register([name] + [i.path for i in kept[1:]])
    GLib.MainLoop().run()


main()
