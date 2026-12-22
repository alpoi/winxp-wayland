//! The notification area's icons: programs' StatusNotifierItems, shown as XP shows its tray
//! icons. The shell is both the StatusNotifierWatcher, which programs register their items
//! with, and the host that shows them, so it needs nothing else on the bus.
//!
//! Measured against XP's tray (`xp.sh probe items` on its "Notification Area" toolbar): each
//! icon is drawn at 16px in an 18px square, the squares side by side from the tray's content
//! margin to the clock, 6px down. A new icon goes on the left of the others, as XP adds them
//! (scene `tray`). A click or right-click acts on release, as XP's programs do; the menu opens
//! as XP's programs open theirs, with TrackPopupMenu at the pointer (scene `tray-menu`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, pango};

use crate::idle::Idle;
use crate::popup_menu::{self, Entry, Item as MenuItem};
use crate::tray_area::Area;
use crate::tray_icons;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const DBUSMENU: &str = "com.canonical.dbusmenu";
const TIMEOUT_MS: i32 = 5000;

const WATCHER_XML: &str = r#"<node><interface name="org.kde.StatusNotifierWatcher">
  <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
  <method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
  <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
  <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
  <property name="ProtocolVersion" type="i" access="read"/>
  <signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
  <signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
  <signal name="StatusNotifierHostRegistered"/>
  <signal name="StatusNotifierHostUnregistered"/>
</interface></node>"#;

thread_local! {
    /// The tray, for the Customize Notifications dialog.
    static TRAY: RefCell<Weak<Tray>> = RefCell::default();
}

/// An icon in the tray now, as the Customize Notifications dialog lists it.
pub struct Current {
    pub id: String,
    pub name: String,
    pub icon: Option<gdk::Paintable>,
}

/// The icons in the tray, left to right, hidden ones included.
pub fn current() -> Vec<Current> {
    let Some(tray) = TRAY.with_borrow(Weak::upgrade) else {
        return Vec::new();
    };
    let items = tray.items.borrow();
    tray.shared
        .area
        .icons()
        .iter()
        .filter_map(|icon| {
            items
                .values()
                .find(|item| item.image.upcast_ref::<gtk::Widget>() == icon)
        })
        .filter_map(|item| {
            let id = item.id.borrow().clone()?;
            Some(Current {
                name: item.name(),
                icon: item.icon.borrow().clone(),
                id,
            })
        })
        .collect()
}

/// The icons' behaviours changed: hide or show them as they now say.
pub fn behaviours_changed() {
    if let Some(tray) = TRAY.with_borrow(Weak::upgrade) {
        tray.update_hidden();
    }
}

struct Tray {
    connection: gio::DBusConnection,
    shared: Rc<Shared>,
    /// By the key programs registered them under ("bus name/object path").
    items: RefCell<HashMap<String, Rc<Item>>>,
    watches: RefCell<HashMap<String, gio::WatcherId>>,
}

/// What the tray's items share.
struct Shared {
    area: Rc<Area>,
    tip: Rc<Tip>,
}

/// One program's icon.
struct Item {
    connection: gio::DBusConnection,
    /// The owner's unique name.
    bus: String,
    path: String,
    image: gtk::Image,
    shared: Rc<Shared>,
    /// Shown in the area, once its properties came.
    added: Cell<bool>,
    /// Its `Id`, else its title, which tray_icons.rs remembers it by.
    id: RefCell<Option<String>>,
    /// It asks not to be shown (status `Passive`).
    passive: Cell<bool>,
    /// Its icon, as the dialog shows it.
    icon: RefCell<Option<gdk::Paintable>>,
    /// Its dbusmenu's object path.
    menu: RefCell<Option<String>>,
    /// The item would rather show its menu than be activated.
    is_menu: Cell<bool>,
    tooltip: RefCell<Option<String>>,
    _changes: RefCell<Option<gio::SignalSubscription>>,
}

/// The icons' tooltip, placed as XP's toolbar places its tooltips when there's no room below
/// the pointer: its left edge at the pointer, its bottom on the icon's top. GTK's own would be
/// centred on the icon. Measured against XP's Volume icon's: 40x17 for "Volume", with a drop
/// shadow as its menus' (the clock's has none).
struct Tip {
    popover: gtk::Popover,
    label: gtk::Label,
    /// The icon it's shown for.
    shown: RefCell<Option<gtk::Widget>>,
    timer: RefCell<Option<glib::SourceId>>,
}

/// XP's initial tooltip delay, the double-click time.
const TIP_DELAY_MS: u64 = 500;

impl Tip {
    fn new(icons: &gtk::Box) -> Rc<Tip> {
        let label = gtk::Label::new(None);
        let popover = gtk::Popover::builder()
            .has_arrow(false)
            .autohide(false)
            .can_target(false)
            .position(gtk::PositionType::Top)
            .halign(gtk::Align::Start)
            .css_classes(["tray-tip"])
            .child(&label)
            .build();
        popover.set_parent(icons);
        Rc::new(Tip {
            popover,
            label,
            shown: RefCell::default(),
            timer: RefCell::default(),
        })
    }

    /// Show `text` for `widget` when the pointer rests on it, until it leaves.
    fn follow(
        self: &Rc<Self>,
        widget: &impl IsA<gtk::Widget>,
        text: impl Fn() -> Option<String> + 'static,
    ) {
        let motion = gtk::EventControllerMotion::new();
        let text = Rc::new(text);
        // A pointer that jumps onto it brings only an enter.
        for enter in [true, false] {
            let (tip, text) = (Rc::downgrade(self), text.clone());
            let moved = move |motion: &gtk::EventControllerMotion, x: f64, _: f64| {
                if let (Some(tip), Some(widget)) = (tip.upgrade(), motion.widget()) {
                    tip.moved(&widget, x, text());
                }
            };
            if enter {
                motion.connect_enter(moved);
            } else {
                motion.connect_motion(moved);
            }
        }
        let tip = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(tip) = tip.upgrade() {
                tip.hide();
            }
        });
        widget.add_controller(motion);
    }

    /// The pointer moved to `x` over `icon`: once it rests, show `text` there. Moving to
    /// another icon while it shows moves it at once.
    fn moved(self: &Rc<Self>, icon: &gtk::Widget, x: f64, text: Option<String>) {
        let Some(text) = text else {
            self.hide();
            return;
        };
        let shown = self.shown.borrow().clone();
        match shown {
            Some(w) if &w == icon => {}
            Some(_) => self.show(icon, x, &text),
            None => {
                self.cancel();
                let (tip, icon) = (Rc::downgrade(self), icon.downgrade());
                let id = glib::timeout_add_local_once(
                    std::time::Duration::from_millis(TIP_DELAY_MS),
                    move || {
                        if let (Some(tip), Some(icon)) = (tip.upgrade(), icon.upgrade()) {
                            tip.timer.take();
                            tip.show(&icon, x, &text);
                        }
                    },
                );
                *self.timer.borrow_mut() = Some(id);
            }
        }
    }

    fn show(&self, icon: &gtk::Widget, x: f64, text: &str) {
        let Some(parent) = self.popover.parent() else {
            return;
        };
        let (Some(at), Some(bounds)) = (
            icon.compute_point(&parent, &gtk::graphene::Point::new(x as f32, 0.0)),
            icon.compute_bounds(&parent),
        ) else {
            return;
        };
        self.label.set_text(text);
        // XP keeps it 1px from the screen's right edge. Its width: the text, 2px of padding
        // and a 1px border each side.
        let width = self.label.measure(gtk::Orientation::Horizontal, -1).1 + 6;
        let (origin, screen) = (screen_origin(&parent), screen_width(&parent));
        let x = (at.x() as i32).min(screen - 1 - width - origin.0);
        // Its bottom on the icon's top (its border box's: points count from inside padding).
        self.popover
            .set_pointing_to(Some(&gdk::Rectangle::new(x, bounds.y() as i32, 1, 1)));
        *self.shown.borrow_mut() = Some(icon.clone());
        self.popover.popup();
    }

    fn hide(&self) {
        self.cancel();
        if self.shown.take().is_some() {
            self.popover.popdown();
        }
    }

    fn cancel(&self) {
        if let Some(id) = self.timer.take() {
            id.remove();
        }
    }
}

/// The icons' area, which goes before the clock, empty until programs register their items.
pub fn new(connection: Option<gio::DBusConnection>) -> gtk::Box {
    let area = Area::new();
    let icons = area.widget().clone();
    let tip = Tip::new(&icons);
    connect_chevron(&area, &tip);
    let Some(connection) = connection else {
        eprintln!("winxp-shell: no session bus, so no tray icons");
        return icons;
    };
    let tray = Rc::new(Tray {
        connection: connection.clone(),
        shared: Rc::new(Shared { area, tip }),
        items: RefCell::default(),
        watches: RefCell::default(),
    });
    TRAY.set(Rc::downgrade(&tray));
    // A tick counts if the user wasn't idle through it, as IUserEventTimer's.
    let idle = Idle::watch(tray_icons::TICK);
    let weak = Rc::downgrade(&tray);
    glib::timeout_add_local(tray_icons::TICK, move || {
        let Some(tray) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if !idle.is_idle() {
            tray.tick();
        }
        glib::ControlFlow::Continue
    });
    if let Err(e) = serve(&tray) {
        eprintln!("winxp-shell: can't serve {WATCHER}: {e}");
        return icons;
    }
    gio::bus_own_name_on_connection(
        &connection,
        WATCHER,
        gio::BusNameOwnerFlags::NONE,
        |connection, _| {
            // Programs that started first register again when a host appears.
            let _ = connection.emit_signal(
                None,
                WATCHER_PATH,
                WATCHER,
                "StatusNotifierHostRegistered",
                None,
            );
        },
        |_, name| eprintln!("winxp-shell: {name} is another program's, so no tray icons"),
    );
    icons
}

fn serve(tray: &Rc<Tray>) -> Result<(), glib::Error> {
    let info = gio::DBusNodeInfo::for_xml(WATCHER_XML)?;
    let interface = info
        .lookup_interface(WATCHER)
        .expect("the watcher's interface");
    // The registration lasts as long as the shell, and keeps the tray.
    let (calls, props) = (tray.clone(), tray.clone());
    tray.connection
        .register_object(WATCHER_PATH, &interface)
        .method_call(move |_, sender, _, _, method, params, invocation| {
            if let ("RegisterStatusNotifierItem", Some(sender)) = (method, sender)
                && let Some(service) = params.child_value(0).get::<String>()
            {
                calls.register(sender, &service);
            }
            invocation.return_value(None);
        })
        .property(move |_, _, _, _, name| match name {
            "RegisteredStatusNotifierItems" => props
                .items
                .borrow()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .to_variant(),
            "IsStatusNotifierHostRegistered" => true.to_variant(),
            _ => 0i32.to_variant(),
        })
        .build()?;
    Ok(())
}

impl Tray {
    /// An item registered by `sender`, as a bus name (its object at /StatusNotifierItem) or,
    /// as libappindicator does, as an object path on the sender's connection.
    fn register(self: &Rc<Self>, sender: &str, service: &str) {
        let (bus, path) = if service.starts_with('/') {
            (sender, service)
        } else {
            (service, ITEM_PATH)
        };
        let key = format!("{bus}{path}");
        if self.watches.borrow().contains_key(&key) {
            return;
        }
        let (appeared, vanished) = (Rc::downgrade(self), Rc::downgrade(self));
        let (key_a, key_v, path) = (key.clone(), key.clone(), path.to_string());
        let id = gio::bus_watch_name_on_connection(
            &self.connection,
            bus,
            gio::BusNameWatcherFlags::NONE,
            move |_, _, owner| {
                if let Some(tray) = appeared.upgrade() {
                    tray.add(&key_a, owner, &path);
                }
            },
            move |_, _| {
                if let Some(tray) = vanished.upgrade() {
                    tray.remove(&key_v);
                }
            },
        );
        self.watches.borrow_mut().insert(key, id);
    }

    fn add(&self, key: &str, owner: &str, path: &str) {
        if self.items.borrow().contains_key(key) {
            return;
        }
        let item = Item::new(&self.connection, owner, path, self.shared.clone());
        self.items.borrow_mut().insert(key.to_string(), item);
        let _ = self.connection.emit_signal(
            None,
            WATCHER_PATH,
            WATCHER,
            "StatusNotifierItemRegistered",
            Some(&(key,).to_variant()),
        );
    }

    /// A tick of the user's activity: hide the icons whose time is up.
    fn tick(&self) {
        let items = self.items.borrow();
        let present = items
            .values()
            .filter(|item| item.added.get())
            .filter_map(|item| item.id.borrow().clone())
            .collect();
        tray_icons::tick(&present);
        drop(items);
        self.update_hidden();
    }

    /// Hide or show each icon as its state says.
    fn update_hidden(&self) {
        for item in self.items.borrow().values().filter(|item| item.added.get()) {
            self.shared.area.set_hidden(&item.image, item.hidden());
        }
    }

    fn remove(&self, key: &str) {
        if let Some(id) = self.watches.borrow_mut().remove(key) {
            gio::bus_unwatch_name(id);
        }
        let Some(item) = self.items.borrow_mut().remove(key) else {
            return;
        };
        if self.shared.tip.shown.borrow().as_ref() == Some(item.image.upcast_ref()) {
            self.shared.tip.hide();
        }
        if item.added.get() {
            // Its last name and image, for the dialog's Past Items.
            item.remember();
            self.shared.area.remove(&item.image);
        }
        let _ = self.connection.emit_signal(
            None,
            WATCHER_PATH,
            WATCHER,
            "StatusNotifierItemUnregistered",
            Some(&(key,).to_variant()),
        );
    }
}

impl Item {
    fn new(
        connection: &gio::DBusConnection,
        bus: &str,
        path: &str,
        shared: Rc<Shared>,
    ) -> Rc<Item> {
        let image = gtk::Image::builder()
            .pixel_size(16)
            .css_classes(["tray-icon"])
            .build();
        let item = Rc::new(Item {
            connection: connection.clone(),
            bus: bus.to_string(),
            path: path.to_string(),
            image,
            shared,
            added: Cell::new(false),
            id: RefCell::default(),
            passive: Cell::new(false),
            icon: RefCell::default(),
            menu: RefCell::default(),
            is_menu: Cell::new(false),
            tooltip: RefCell::default(),
            _changes: RefCell::default(),
        });
        // Any of its New* signals: read it all again.
        let weak = Rc::downgrade(&item);
        *item._changes.borrow_mut() = Some(connection.subscribe_to_signal(
            Some(bus),
            Some(ITEM),
            None,
            Some(path),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| {
                if let Some(item) = weak.upgrade() {
                    glib::spawn_future_local(async move { item.refresh().await });
                }
            },
        ));
        item.connect_pointer();
        glib::spawn_future_local({
            let item = item.clone();
            async move { item.refresh().await }
        });
        item
    }

    async fn refresh(&self) {
        let reply = self
            .connection
            .call_future(
                Some(&self.bus),
                &self.path,
                "org.freedesktop.DBus.Properties",
                "GetAll",
                Some(&(ITEM,).to_variant()),
                Some(glib::VariantTy::new("(a{sv})").expect("a type")),
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
            )
            .await;
        let props = match reply {
            Ok(reply) => glib::VariantDict::new(Some(&reply.child_value(0))),
            Err(e) => {
                eprintln!("winxp-shell: tray item {}{}: {e}", self.bus, self.path);
                return;
            }
        };
        let string = |key: &str| {
            props
                .lookup::<String>(key)
                .ok()
                .flatten()
                .filter(|s| !s.is_empty())
        };
        let status = string("Status").unwrap_or_default();
        let attention = status == "NeedsAttention";
        let theme_path = string("IconThemePath");
        let name = attention
            .then(|| string("AttentionIconName"))
            .flatten()
            .or_else(|| string("IconName"));
        let pixmap = attention
            .then(|| props.lookup_value("AttentionIconPixmap", None))
            .flatten()
            .and_then(|v| texture(&v))
            .or_else(|| {
                props
                    .lookup_value("IconPixmap", None)
                    .and_then(|v| texture(&v))
            });
        self.set_icon(name.as_deref(), theme_path.as_deref(), pixmap);
        let tooltip = props
            .lookup_value("ToolTip", None)
            .and_then(|v| tooltip_text(&v))
            .or_else(|| string("Title"));
        *self.tooltip.borrow_mut() = tooltip;
        *self.menu.borrow_mut() = props
            .lookup::<glib::variant::ObjectPath>("Menu")
            .ok()
            .flatten()
            .map(|p| p.as_str().to_string())
            .filter(|p| p != "/");
        self.is_menu
            .set(props.lookup::<bool>("ItemIsMenu").ok().flatten() == Some(true));
        *self.id.borrow_mut() = string("Id").or_else(|| string("Title"));
        // A passive item asks not to be shown while it has nothing to say: it goes behind the
        // chevron, as an inactive icon. One that wants attention is active, as XP's icons with
        // a balloon to show.
        self.passive.set(status == "Passive");
        if attention && let Some(id) = &*self.id.borrow() {
            tray_icons::attention(id);
        }
        let hidden = self.hidden();
        if self.added.replace(true) {
            self.shared.area.set_hidden(&self.image, hidden);
        } else {
            self.shared.area.add(&self.image, hidden);
            self.remember();
        }
    }

    /// Its name, as XP lists it: the tooltip's first line, else its id.
    fn name(&self) -> String {
        self.tooltip
            .borrow()
            .as_deref()
            .and_then(|tip| tip.lines().next())
            .map(str::to_owned)
            .or_else(|| self.id.borrow().clone())
            .unwrap_or_default()
    }

    /// Keep its name and image, which the dialog lists once it's gone.
    fn remember(&self) {
        if let Some(id) = &*self.id.borrow() {
            let png = self.icon.borrow().as_ref().and_then(png);
            tray_icons::seen(id, &self.name(), png.as_deref());
        }
    }

    /// Whether it hides while the tray is collapsed.
    fn hidden(&self) -> bool {
        // Asked first, as it remembers a new icon.
        let inactive =
            self.passive.get() || self.id.borrow().as_deref().is_some_and(tray_icons::hidden);
        inactive && tray_icons::hiding()
    }

    /// The user clicked it: it shows.
    fn clicked_on(&self) {
        if let Some(id) = &*self.id.borrow() {
            tray_icons::clicked(id);
        }
        if self.added.get() {
            self.shared.area.set_hidden(&self.image, self.hidden());
        }
    }

    /// The icon by name from the icon theme (or a file), else the pixels it sent.
    fn set_icon(&self, name: Option<&str>, theme_path: Option<&str>, pixmap: Option<gdk::Texture>) {
        let theme = gtk::IconTheme::for_display(&self.image.display());
        if let Some(dir) = theme_path
            && !theme.search_path().iter().any(|p| p.as_os_str() == dir)
        {
            theme.add_search_path(dir);
        }
        let icon: Option<gdk::Paintable> = match name {
            Some(file) if file.starts_with('/') => match gdk::Texture::from_filename(file) {
                Ok(t) => Some(t.upcast()),
                Err(_) => pixmap.map(Cast::upcast),
            },
            Some(name) if theme.has_icon(name) || pixmap.is_none() => {
                self.image.set_icon_name(Some(name));
                let icon = theme.lookup_icon(
                    name,
                    &[],
                    16,
                    1,
                    gtk::TextDirection::None,
                    gtk::IconLookupFlags::empty(),
                );
                *self.icon.borrow_mut() = Some(icon.upcast());
                return;
            }
            _ => pixmap.map(Cast::upcast),
        };
        self.image.set_paintable(icon.as_ref());
        *self.icon.borrow_mut() = icon;
    }

    /// Left click activates it (or opens its menu, if it would rather), middle click is its
    /// secondary action, right click opens its menu, and the wheel scrolls it.
    fn connect_pointer(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.shared.tip.follow(&self.image, move || {
            weak.upgrade()
                .and_then(|item| item.tooltip.borrow().clone())
        });

        let click = gtk::GestureClick::builder().button(0).build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |_, _, _, _| {
            if let Some(item) = weak.upgrade() {
                item.shared.tip.hide();
                // XP counts the press, of any button (`_IsClickDown`).
                item.clicked_on();
            }
        });
        let weak = Rc::downgrade(self);
        click.connect_released(move |gesture, _, x, y| {
            let Some(item) = weak.upgrade() else {
                return;
            };
            let button = gesture.current_button();
            glib::spawn_future_local(async move { item.clicked(button, x, y).await });
        });
        self.image.add_controller(click);

        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::BOTH_AXES | gtk::EventControllerScrollFlags::DISCRETE,
        );
        let weak: Weak<Item> = Rc::downgrade(self);
        scroll.connect_scroll(move |_, dx, dy| {
            if let Some(item) = weak.upgrade() {
                // A notch is 120, as Windows and Qt count it, upwards positive.
                let (delta, orientation) = if dy != 0.0 {
                    (-dy, "vertical")
                } else {
                    (-dx, "horizontal")
                };
                item.call(
                    ITEM,
                    "Scroll",
                    (delta as i32 * 120, orientation).to_variant(),
                );
            }
            glib::Propagation::Stop
        });
        self.image.add_controller(scroll);
    }

    async fn clicked(self: Rc<Self>, button: u32, x: f64, y: f64) {
        let (ox, oy) = screen_origin(self.image.upcast_ref());
        let at = (ox + x as i32, oy + y as i32);
        let has_menu = self.menu.borrow().is_some();
        match button {
            gdk::BUTTON_PRIMARY if self.is_menu.get() && has_menu => self.show_menu(x, y).await,
            gdk::BUTTON_PRIMARY => {
                // Items that only have a menu (libappindicator's) refuse Activate.
                if self
                    .call_future(ITEM, "Activate", at.to_variant())
                    .await
                    .is_err()
                    && has_menu
                {
                    self.show_menu(x, y).await;
                }
            }
            gdk::BUTTON_MIDDLE => self.call(ITEM, "SecondaryActivate", at.to_variant()),
            gdk::BUTTON_SECONDARY if has_menu => self.show_menu(x, y).await,
            gdk::BUTTON_SECONDARY => self.call(ITEM, "ContextMenu", at.to_variant()),
            _ => {}
        }
    }

    /// Its dbusmenu, read when it opens, at `x`, `y` in the icon.
    async fn show_menu(self: &Rc<Self>, x: f64, y: f64) {
        let Some(path) = self.menu.borrow().clone() else {
            return;
        };
        let _ = self
            .call_on(&path, DBUSMENU, "AboutToShow", (0i32,).to_variant())
            .await;
        let names: Vec<String> = Vec::new();
        let layout = match self
            .call_on(
                &path,
                DBUSMENU,
                "GetLayout",
                (0i32, -1i32, names).to_variant(),
            )
            .await
        {
            Ok(reply) => reply.child_value(1),
            Err(e) => {
                eprintln!("winxp-shell: tray menu {}{path}: {e}", self.bus);
                return;
            }
        };
        let entries = self.entries(&path, &layout);
        if entries.is_empty() {
            return;
        }
        let origin = screen_origin(self.image.upcast_ref());
        popup_menu::popup_at(&self.image, origin, x, y, entries, false);
    }

    /// A dbusmenu node's children, `(ia{sv}av)` each, as menu entries.
    fn entries(self: &Rc<Self>, path: &str, node: &glib::Variant) -> Vec<Entry> {
        node.child_value(2)
            .iter()
            .filter_map(|child| {
                let child = child.as_variant()?;
                let id = child.child_value(0).get::<i32>()?;
                let props = glib::VariantDict::new(Some(&child.child_value(1)));
                let string = |key: &str| props.lookup::<String>(key).ok().flatten();
                let flag = |key: &str| props.lookup::<bool>(key).ok().flatten();
                if flag("visible") == Some(false) {
                    return None;
                }
                if string("type").as_deref() == Some("separator") {
                    return Some(Entry::Separator);
                }
                let label = string("label").unwrap_or_default();
                let enabled = flag("enabled") != Some(false);
                let children = self.entries(path, &child);
                let mut item = if string("children-display").as_deref() == Some("submenu")
                    || !children.is_empty()
                {
                    MenuItem::submenu(label, enabled, children)
                } else {
                    let (item, path) = (Rc::downgrade(self), path.to_string());
                    MenuItem::new(label, enabled, move || {
                        if let Some(item) = item.upgrade() {
                            let event = (id, "clicked", 0i32.to_variant(), 0u32).to_variant();
                            item.call_at(&path, DBUSMENU, "Event", event);
                        }
                    })
                };
                let on = props.lookup::<i32>("toggle-state").ok().flatten() == Some(1);
                match string("toggle-type").as_deref() {
                    Some("checkmark") => item.checked = on,
                    Some("radio") => item.bullet = on,
                    _ => {}
                }
                // Its icon is left out: XP's programs' tray menus are plain menus.
                Some(Entry::Item(item))
            })
            .collect()
    }

    fn call(&self, interface: &str, method: &str, args: glib::Variant) {
        self.call_at(&self.path, interface, method, args);
    }

    /// A call whose answer doesn't matter.
    fn call_at(&self, path: &str, interface: &str, method: &str, args: glib::Variant) {
        let future = self.call_on(path, interface, method, args);
        glib::spawn_future_local(async move {
            let _ = future.await;
        });
    }

    fn call_future(
        &self,
        interface: &str,
        method: &str,
        args: glib::Variant,
    ) -> impl Future<Output = Result<glib::Variant, glib::Error>> + 'static {
        self.call_on(&self.path, interface, method, args)
    }

    fn call_on(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        args: glib::Variant,
    ) -> impl Future<Output = Result<glib::Variant, glib::Error>> + 'static {
        self.connection.call_future(
            Some(&self.bus),
            path,
            interface,
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
        )
    }
}

/// The best of an item's pixmaps, `a(iiay)`, for 16px: the smallest at least as large, else
/// the largest. Each is ARGB32 in network byte order.
fn texture(pixmaps: &glib::Variant) -> Option<gdk::Texture> {
    let all: Vec<(i32, i32, glib::Variant)> = pixmaps
        .iter()
        .filter_map(|p| {
            let (w, h) = (
                p.child_value(0).get::<i32>()?,
                p.child_value(1).get::<i32>()?,
            );
            let data = p.child_value(2);
            (w > 0 && h > 0 && data.n_children() == (w * h * 4) as usize).then_some((w, h, data))
        })
        .collect();
    let (w, h, data) = all
        .iter()
        .filter(|(w, _, _)| *w >= 16)
        .min_by_key(|(w, _, _)| *w)
        .or_else(|| all.iter().max_by_key(|(w, _, _)| *w))?;
    let bytes = glib::Bytes::from(data.fixed_array::<u8>().ok()?);
    Some(
        gdk::MemoryTexture::new(*w, *h, gdk::MemoryFormat::A8r8g8b8, &bytes, *w as usize * 4)
            .upcast(),
    )
}

/// `paintable` drawn at 16px, as a PNG.
fn png(paintable: &gdk::Paintable) -> Option<glib::Bytes> {
    Some(texture16(paintable)?.save_to_png_bytes())
}

/// `paintable` drawn at 16px.
pub fn texture16(paintable: &gdk::Paintable) -> Option<gdk::Texture> {
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, 16.0, 16.0);
    let node = snapshot.to_node()?;
    let renderer = gsk::CairoRenderer::new();
    renderer
        .realize_for_display(&gdk::Display::default()?)
        .ok()?;
    let texture = renderer.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, 16.0, 16.0)));
    renderer.unrealize();
    Some(texture)
}

/// A `ToolTip`, `(sa(iiay)ss)`, as XP's one string: its title, then its description, which
/// may be markup, on the next line.
fn tooltip_text(tooltip: &glib::Variant) -> Option<String> {
    let title = tooltip.child_value(2).get::<String>().unwrap_or_default();
    let description = tooltip.child_value(3).get::<String>().unwrap_or_default();
    let description = pango::parse_markup(&description, '\0')
        .map(|(_, text, _)| text.to_string())
        .unwrap_or(description);
    let text = [title, description]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then_some(text)
}

/// The chevron's tooltip, as the icons': "Show hidden icons", or "Hide" while they show.
fn connect_chevron(area: &Rc<Area>, tip: &Rc<Tip>) {
    let chevron = area.chevron();
    let weak = Rc::downgrade(area);
    tip.follow(chevron, move || {
        let open = weak.upgrade()?.is_open();
        Some(if open { "Hide" } else { "Show hidden icons" }.to_string())
    });
    let weak = Rc::downgrade(tip);
    chevron.connect_clicked(move |_| {
        if let Some(tip) = weak.upgrade() {
            tip.hide();
        }
    });
}

fn screen_width(widget: &gtk::Widget) -> i32 {
    widget
        .native()
        .and_then(|n| n.surface())
        .and_then(|s| widget.display().monitor_at_surface(&s))
        .map_or(i32::MAX, |m| m.geometry().width())
}

/// Where `widget`'s top-left corner is on the screen: its window is the taskbar, along the
/// screen's bottom.
pub fn screen_origin(widget: &gtk::Widget) -> (i32, i32) {
    let Some(root) = widget.root() else {
        return (0, 0);
    };
    let root = root.upcast_ref::<gtk::Widget>();
    let at = widget
        .compute_point(root, &gtk::graphene::Point::new(0.0, 0.0))
        .unwrap_or_else(|| gtk::graphene::Point::new(0.0, 0.0));
    let height = root
        .native()
        .and_then(|n| n.surface())
        .and_then(|s| root.display().monitor_at_surface(&s))
        .map_or(0, |m| m.geometry().height());
    (at.x() as i32, height - root.height() + at.y() as i32)
}
