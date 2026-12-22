//! winxp-xembed: the X11 system tray (freedesktop's System Tray and XEmbed protocols), for
//! programs that have no StatusNotifierItem (GTK 3's `GtkStatusIcon`, older toolkits, Wine).
//! Each icon they dock becomes a StatusNotifierItem, which the shell's tray shows as any other.
//!
//! It owns `_NET_SYSTEM_TRAY_S0` and embeds each icon window at XP's tray icon size, 16px, in a
//! container window of its own: 32-bit, so icons draw with alpha (`_NET_SYSTEM_TRAY_VISUAL`),
//! transparent, and with an empty input shape, which Xwayland makes the surface's input region,
//! so the container is never seen and the pointer goes through it to the shell. The icon is
//! redirected (Composite), and read back whenever it changes (Damage) as the item's pixmap.
//!
//! A click on the item is replayed on the icon: the container moves under the click, takes the
//! pointer for it, and XTest (in Xwayland, the X server's own) moves the X pointer there and
//! presses the button. The program then finds its icon, and the pointer, where the user
//! clicked, and opens its menu there, as XP's programs open theirs at the pointer.
//!
//! Each item has a bus connection of its own, so an icon that goes away (or hides, with
//! XEmbed's mapped flag) takes its item with it: the watcher forgets an item when its name goes.
//!
//! As an X client for the session's length, it's also the XSETTINGS manager (`xsettings.rs`).

mod xsettings;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::process::ExitCode;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gio::prelude::*;
use x11rb::connection::Connection;
use x11rb::protocol::composite::{self, ConnectionExt as _};
use x11rb::protocol::damage::{self, ConnectionExt as _};
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::{ErrorKind, Event};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use xsettings::XSettings;

/// XP's tray icons are 16px (`ctl tree` and `xp.sh probe items`: tray.rs).
const SIZE: u16 = 16;
/// How long a changed icon waits before it's read back, so an animation's frames come in one.
const CAPTURE_DELAY: Duration = Duration::from_millis(20);

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";

const ITEM_XML: &str = r#"<node><interface name="org.kde.StatusNotifierItem">
  <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
  <property name="Category" type="s" access="read"/>
  <property name="Id" type="s" access="read"/>
  <property name="Title" type="s" access="read"/>
  <property name="Status" type="s" access="read"/>
  <property name="IconPixmap" type="a(iiay)" access="read"/>
  <property name="ItemIsMenu" type="b" access="read"/>
  <signal name="NewIcon"/>
  <signal name="NewTitle"/>
</interface></node>"#;

// System Tray protocol opcodes and XEmbed messages and flags.
const SYSTEM_TRAY_REQUEST_DOCK: u32 = 0;
const XEMBED_EMBEDDED_NOTIFY: u32 = 0;
const XEMBED_MAPPED: u32 = 1;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        MANAGER,
        UTF8_STRING,
        _NET_SYSTEM_TRAY_OPCODE,
        _NET_SYSTEM_TRAY_ORIENTATION,
        _NET_SYSTEM_TRAY_VISUAL,
        _NET_SYSTEM_TRAY_ICON_SIZE,
        _NET_SYSTEM_TRAY_PADDING,
        _NET_WM_NAME,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NOTIFICATION,
        _XEMBED,
        _XEMBED_INFO,
    }
}

type Error = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("winxp-xembed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Error> {
    let (conn, screen) = x11rb::connect(None)?;
    let main_loop = glib::MainLoop::new(None, false);
    let tray = Tray::new(conn, screen, main_loop.clone())?;
    let fd = tray.conn.stream().as_raw_fd();
    if let Some(xsettings) = &tray.xsettings {
        let weak = Rc::downgrade(&tray);
        xsettings.watch(move || {
            if let Some(tray) = weak.upgrade() {
                tray.publish_settings();
            }
        });
    }
    let weak = Rc::downgrade(&tray);
    let _source = glib_unix::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
        if let Some(tray) = weak.upgrade() {
            tray.pump();
        }
        glib::ControlFlow::Continue
    });
    // Events read with a reply before the loop started wait in the connection's queue.
    tray.pump();
    main_loop.run();
    Ok(())
}

struct Tray {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
    /// The 32-bit visual and its colormap, for the containers and the icons that ask.
    visual: Visualid,
    colormap: Colormap,
    /// The window that owns the tray selection.
    manager: Window,
    /// The session bus's address, for each item's connection.
    bus: String,
    icons: RefCell<HashMap<Window, Rc<Icon>>>,
    xsettings: Option<XSettings>,
    main_loop: glib::MainLoop,
}

/// A docked icon.
struct Icon {
    tray: Weak<Tray>,
    window: Window,
    container: Window,
    damage: damage::Damage,
    /// Its pixels, as an item's `IconPixmap`: width, height, ARGB32 in network byte order.
    pixmap: RefCell<(i32, i32, Vec<u8>)>,
    /// A read-back is due.
    capture: Cell<Option<glib::SourceId>>,
    title: RefCell<String>,
    id: String,
    /// Its item, while it's mapped.
    item: RefCell<Option<Item>>,
}

/// An icon's StatusNotifierItem, on a bus connection of its own.
struct Item {
    connection: gio::DBusConnection,
    registration: Option<gio::RegistrationId>,
    watch: Option<gio::WatcherId>,
}

impl Drop for Item {
    fn drop(&mut self) {
        if let Some(watch) = self.watch.take() {
            gio::bus_unwatch_name(watch);
        }
        if let Some(registration) = self.registration.take() {
            let _ = self.connection.unregister_object(registration);
        }
        self.connection.close(gio::Cancellable::NONE, |_| {});
    }
}

impl Tray {
    fn new(
        conn: RustConnection,
        screen: usize,
        main_loop: glib::MainLoop,
    ) -> Result<Rc<Tray>, Error> {
        conn.composite_query_version(0, 4)?.reply()?;
        conn.damage_query_version(1, 1)?.reply()?;
        conn.xfixes_query_version(5, 0)?.reply()?;
        conn.shape_query_version()?.reply()?;
        conn.xtest_get_version(2, 2)?.reply()?;
        let atoms = Atoms::new(&conn)?.reply()?;
        let selection = conn
            .intern_atom(false, format!("_NET_SYSTEM_TRAY_S{screen}").as_bytes())?
            .reply()?
            .atom;
        let root_screen = &conn.setup().roots[screen];
        let root = root_screen.root;
        let visual = root_screen
            .allowed_depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| &d.visuals)
            .find(|v| v.class == VisualClass::TRUE_COLOR)
            .ok_or("the X server has no 32-bit visual")?
            .visual_id;
        let colormap = conn.generate_id()?;
        conn.create_colormap(ColormapAlloc::NONE, colormap, root, visual)?;

        let manager = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            manager,
            root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            COPY_FROM_PARENT,
            &CreateWindowAux::new().override_redirect(1),
        )?;
        // Horizontal, at 16px, with no padding; icons with alpha.
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms._NET_SYSTEM_TRAY_ORIENTATION,
            AtomEnum::CARDINAL,
            &[0],
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms._NET_SYSTEM_TRAY_VISUAL,
            AtomEnum::VISUALID,
            &[visual],
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms._NET_SYSTEM_TRAY_ICON_SIZE,
            AtomEnum::CARDINAL,
            &[SIZE.into()],
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms._NET_SYSTEM_TRAY_PADDING,
            AtomEnum::CARDINAL,
            &[0],
        )?;

        conn.set_selection_owner(manager, selection, CURRENT_TIME)?;
        if conn.get_selection_owner(selection)?.reply()?.owner != manager {
            return Err("another program is the X11 tray".into());
        }
        // Tell the programs waiting for a tray that there is one.
        let event = ClientMessageEvent::new(
            32,
            root,
            atoms.MANAGER,
            [CURRENT_TIME, selection, manager, 0, 0],
        );
        conn.send_event(false, root, EventMask::STRUCTURE_NOTIFY, event)?;
        let xsettings = XSettings::new(&conn, screen)?;
        conn.flush()?;

        let bus =
            gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE)?
                .to_string();
        Ok(Rc::new(Tray {
            conn,
            root,
            atoms,
            visual,
            colormap,
            manager,
            bus,
            icons: RefCell::default(),
            xsettings,
            main_loop,
        }))
    }

    /// Handle every event that has come in.
    fn pump(self: &Rc<Self>) {
        loop {
            match self.conn.poll_for_event() {
                Ok(Some(event)) => {
                    if let Err(e) = self.handle(event) {
                        eprintln!("winxp-xembed: {e}");
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    eprintln!("winxp-xembed: the X server went away: {e}");
                    self.main_loop.quit();
                    return;
                }
            }
        }
        let _ = self.conn.flush();
    }

    fn handle(self: &Rc<Self>, event: Event) -> Result<(), Error> {
        match event {
            Event::ClientMessage(e)
                if e.window == self.manager && e.type_ == self.atoms._NET_SYSTEM_TRAY_OPCODE =>
            {
                let data = e.data.as_data32();
                if data[1] == SYSTEM_TRAY_REQUEST_DOCK {
                    self.dock(data[2])?;
                }
            }
            Event::SelectionClear(e) if e.owner == self.manager => {
                eprintln!("winxp-xembed: another program took over the X11 tray");
                self.main_loop.quit();
            }
            Event::SelectionClear(e)
                if self.xsettings.as_ref().map(XSettings::window) == Some(e.owner) =>
            {
                if let Some(xsettings) = &self.xsettings {
                    xsettings.lose();
                }
            }
            Event::DamageNotify(e) => {
                self.conn.damage_subtract(e.damage, NONE, NONE)?;
                if let Some(icon) = self.icon(e.drawable) {
                    icon.capture_soon();
                }
            }
            Event::PropertyNotify(e) => {
                if let Some(icon) = self.icon(e.window) {
                    if e.atom == self.atoms._XEMBED_INFO {
                        icon.follow_info()?;
                    } else if e.atom == self.atoms._NET_WM_NAME
                        || e.atom == u32::from(AtomEnum::WM_NAME)
                    {
                        icon.read_title()?;
                    }
                }
            }
            // The icon is a child of its container, which redirects its requests to us.
            Event::ConfigureRequest(e) => {
                if self.icon(e.window).is_some() {
                    self.conn.configure_window(
                        e.window,
                        &ConfigureWindowAux::new()
                            .x(0)
                            .y(0)
                            .width(u32::from(SIZE))
                            .height(u32::from(SIZE)),
                    )?;
                }
            }
            Event::MapRequest(e) => {
                if self.icon(e.window).is_some() {
                    self.conn.map_window(e.window)?;
                }
            }
            Event::DestroyNotify(e) => self.undock(e.window),
            Event::ReparentNotify(e) => {
                if let Some(icon) = self.icon(e.window)
                    && e.parent != icon.container
                {
                    self.undock(e.window);
                }
            }
            // Icons can go at any time, so requests on them can fail: nothing to do.
            Event::Error(e)
                if !matches!(
                    e.error_kind,
                    ErrorKind::Window | ErrorKind::Match | ErrorKind::Drawable
                ) =>
            {
                eprintln!("winxp-xembed: {e:?}");
            }
            _ => {}
        }
        Ok(())
    }

    fn publish_settings(&self) {
        if let Some(xsettings) = &self.xsettings
            && let Err(e) = xsettings.publish(&self.conn)
        {
            eprintln!("winxp-xembed: {e}");
        }
        let _ = self.conn.flush();
    }

    fn icon(&self, window: Window) -> Option<Rc<Icon>> {
        self.icons.borrow().get(&window).cloned()
    }

    fn dock(self: &Rc<Self>, window: Window) -> Result<(), Error> {
        if self.icons.borrow().contains_key(&window) {
            return Ok(());
        }
        let conn = &self.conn;
        conn.change_window_attributes(
            window,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE),
        )?;
        let container = conn.generate_id()?;
        conn.create_window(
            32,
            container,
            self.root,
            0,
            0,
            SIZE,
            SIZE,
            0,
            WindowClass::INPUT_OUTPUT,
            self.visual,
            &CreateWindowAux::new()
                .background_pixel(0)
                .border_pixel(0)
                .colormap(self.colormap)
                .override_redirect(1)
                .event_mask(EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT),
        )?;
        // Not one the compositor would give the keyboard to.
        conn.change_property32(
            PropMode::REPLACE,
            container,
            self.atoms._NET_WM_WINDOW_TYPE,
            AtomEnum::ATOM,
            &[self.atoms._NET_WM_WINDOW_TYPE_NOTIFICATION],
        )?;
        let_through(conn, container)?;
        // The icon must be in a mapped window to draw at all.
        conn.map_window(container)?;
        // If we go, the icon goes back to the root rather than with the container.
        conn.change_save_set(SetMode::INSERT, window)?;
        conn.reparent_window(window, container, 0, 0)?;
        conn.configure_window(
            window,
            &ConfigureWindowAux::new()
                .width(u32::from(SIZE))
                .height(u32::from(SIZE)),
        )?;
        conn.composite_redirect_window(window, composite::Redirect::MANUAL)?;
        let damage = conn.generate_id()?;
        conn.damage_create(damage, window, damage::ReportLevel::NON_EMPTY)?;
        let event = ClientMessageEvent::new(
            32,
            window,
            self.atoms._XEMBED,
            [CURRENT_TIME, XEMBED_EMBEDDED_NOTIFY, 0, container, 0],
        );
        conn.send_event(false, window, EventMask::NO_EVENT, event)?;

        let id = conn
            .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)?
            .reply()
            .ok()
            .and_then(|class| {
                // WM_CLASS is the instance, then the class.
                class
                    .value
                    .split(|&b| b == 0)
                    .nth(1)
                    .map(|s| String::from_utf8_lossy(s).into_owned())
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("xembed-{window:#x}"));
        let icon = Rc::new(Icon {
            tray: Rc::downgrade(self),
            window,
            container,
            damage,
            pixmap: RefCell::new((0, 0, Vec::new())),
            capture: Cell::default(),
            title: RefCell::default(),
            id,
            item: RefCell::default(),
        });
        icon.read_title()?;
        self.icons.borrow_mut().insert(window, icon.clone());
        icon.follow_info()?;
        Ok(())
    }

    fn undock(&self, window: Window) {
        let Some(icon) = self.icons.borrow_mut().remove(&window) else {
            return;
        };
        if let Some(source) = icon.capture.take() {
            source.remove();
        }
        icon.item.take();
        // The icon may be gone already: errors are ignored (`handle`).
        let _ = self.conn.damage_destroy(icon.damage);
        let _ = self.conn.destroy_window(icon.container);
        let _ = self.conn.flush();
    }
}

/// Give the container an empty input shape, so the pointer goes through it.
fn let_through(conn: &RustConnection, window: Window) -> Result<(), Error> {
    conn.shape_rectangles(
        shape::SO::SET,
        shape::SK::INPUT,
        ClipOrdering::UNSORTED,
        window,
        0,
        0,
        &[],
    )?;
    Ok(())
}

/// An icon's `_XEMBED_INFO`: its protocol version and flags.
fn xembed_info(
    conn: &RustConnection,
    atoms: &Atoms,
    window: Window,
) -> Result<Option<(u32, u32)>, Error> {
    let reply = conn
        .get_property(false, window, atoms._XEMBED_INFO, atoms._XEMBED_INFO, 0, 2)?
        .reply()?;
    let mut values = reply.value32().into_iter().flatten();
    Ok(values.next().zip(values.next()))
}

impl Icon {
    /// Show it, or hide it, as its XEmbed mapped flag says (no `_XEMBED_INFO`: mapped).
    fn follow_info(self: &Rc<Self>) -> Result<(), Error> {
        let Some(tray) = self.tray.upgrade() else {
            return Ok(());
        };
        let mapped = xembed_info(&tray.conn, &tray.atoms, self.window)?
            .is_none_or(|(_, flags)| flags & XEMBED_MAPPED != 0);
        if mapped {
            tray.conn.map_window(self.window)?;
            if self.item.borrow().is_none() {
                // Its item comes once there is something to show.
                self.capture_soon();
            }
        } else {
            tray.conn.unmap_window(self.window)?;
            self.item.take();
        }
        Ok(())
    }

    fn read_title(&self) -> Result<(), Error> {
        let Some(tray) = self.tray.upgrade() else {
            return Ok(());
        };
        let read = |property: Atom, kind: Atom| -> Result<String, Error> {
            let reply = tray
                .conn
                .get_property(false, self.window, property, kind, 0, 1024)?
                .reply()?;
            Ok(String::from_utf8_lossy(&reply.value).into_owned())
        };
        let mut title = read(tray.atoms._NET_WM_NAME, tray.atoms.UTF8_STRING)?;
        if title.is_empty() {
            title = read(AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())?;
        }
        if self.title.replace(title.clone()) != title {
            self.emit("NewTitle");
        }
        Ok(())
    }

    fn capture_soon(self: &Rc<Self>) {
        if let Some(source) = self.capture.take() {
            self.capture.set(Some(source));
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(CAPTURE_DELAY, move || {
            if let Some(icon) = weak.upgrade() {
                icon.capture.take();
                if let Err(e) = icon.capture() {
                    eprintln!("winxp-xembed: reading icon {:#x}: {e}", icon.window);
                }
                if let Some(tray) = icon.tray.upgrade() {
                    tray.pump();
                }
            }
        });
        self.capture.set(Some(source));
    }

    /// Read its pixels back, and make its item if it has none.
    fn capture(self: &Rc<Self>) -> Result<(), Error> {
        let Some(tray) = self.tray.upgrade() else {
            return Ok(());
        };
        let geometry = tray.conn.get_geometry(self.window)?.reply()?;
        let (w, h) = (geometry.width, geometry.height);
        let image = tray
            .conn
            .get_image(ImageFormat::Z_PIXMAP, self.window, 0, 0, w, h, !0)?
            .reply()?;
        // 32 bits a pixel, least significant byte first (Xwayland's): BGRA, premultiplied, or
        // BGRx for a window without alpha.
        let alpha = geometry.depth == 32;
        let pixels: Vec<u8> = image
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let a = if alpha { p[3] } else { 255 };
                let straight = |c: u8| match a {
                    0 => 0,
                    255 => c,
                    _ => ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8,
                };
                [a, straight(p[2]), straight(p[1]), straight(p[0])]
            })
            .collect();
        let pixmap = (i32::from(w), i32::from(h), pixels);
        let changed = *self.pixmap.borrow() != pixmap;
        *self.pixmap.borrow_mut() = pixmap;
        if self.item.borrow().is_none() {
            self.publish();
        } else if changed {
            self.emit("NewIcon");
        }
        Ok(())
    }

    /// Make its item: a bus connection of its own, with the item on it, registered with the
    /// watcher whenever there is one (the shell's, which may start after us or restart).
    fn publish(self: &Rc<Self>) {
        let Some(tray) = self.tray.upgrade() else {
            return;
        };
        let weak = Rc::downgrade(self);
        let bus = tray.bus.clone();
        glib::spawn_future_local(async move {
            let connection = gio::DBusConnection::for_address_future(
                &bus,
                gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                    | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
                None::<&gio::DBusAuthObserver>,
            )
            .await;
            let connection = match connection {
                Ok(connection) => connection,
                Err(e) => {
                    eprintln!("winxp-xembed: the session bus: {e}");
                    return;
                }
            };
            let Some(icon) = weak.upgrade() else {
                connection.close(gio::Cancellable::NONE, |_| {});
                return;
            };
            if icon.item.borrow().is_some() {
                connection.close(gio::Cancellable::NONE, |_| {});
                return;
            }
            let mut item = Item {
                connection: connection.clone(),
                registration: None,
                watch: None,
            };
            match icon.serve(&connection) {
                Ok(registration) => item.registration = Some(registration),
                Err(e) => {
                    eprintln!("winxp-xembed: {e}");
                    return;
                }
            }
            let name = connection
                .unique_name()
                .map(|n| n.to_string())
                .unwrap_or_default();
            item.watch = Some(gio::bus_watch_name_on_connection(
                &connection,
                WATCHER,
                gio::BusNameWatcherFlags::NONE,
                move |connection, _, _| {
                    connection.call(
                        Some(WATCHER),
                        WATCHER_PATH,
                        WATCHER,
                        "RegisterStatusNotifierItem",
                        Some(&(name.as_str(),).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        -1,
                        gio::Cancellable::NONE,
                        |_| {},
                    );
                },
                |_, _| {},
            ));
            *icon.item.borrow_mut() = Some(item);
        });
    }

    fn serve(
        self: &Rc<Self>,
        connection: &gio::DBusConnection,
    ) -> Result<gio::RegistrationId, Error> {
        let info = gio::DBusNodeInfo::for_xml(ITEM_XML)?;
        let interface = info.lookup_interface(ITEM).ok_or("no item interface")?;
        let (calls, props) = (Rc::downgrade(self), Rc::downgrade(self));
        let registration = connection
            .register_object(ITEM_PATH, &interface)
            .method_call(move |_, _, _, _, method, params, invocation| {
                if let Some(icon) = calls.upgrade() {
                    icon.call(method, &params);
                    // Its round trips may have read events.
                    if let Some(tray) = icon.tray.upgrade() {
                        tray.pump();
                    }
                }
                invocation.return_value(None);
            })
            .property(move |_, _, _, _, name| {
                let Some(icon) = props.upgrade() else {
                    return "".to_variant();
                };
                match name {
                    "Category" => "ApplicationStatus".to_variant(),
                    "Id" => icon.id.to_variant(),
                    "Title" => icon.title.borrow().to_variant(),
                    "Status" => "Active".to_variant(),
                    "IconPixmap" => vec![icon.pixmap.borrow().clone()].to_variant(),
                    "ItemIsMenu" => false.to_variant(),
                    _ => "".to_variant(),
                }
            })
            .build()?;
        Ok(registration)
    }

    fn emit(&self, signal: &str) {
        if let Some(item) = &*self.item.borrow() {
            let _ = item
                .connection
                .emit_signal(None, ITEM_PATH, ITEM, signal, None);
        }
    }

    /// What the shell asked of the item, done to the icon.
    fn call(&self, method: &str, params: &glib::Variant) {
        let point = || params.get::<(i32, i32)>();
        let result = match method {
            "Activate" => point().map(|(x, y)| self.click(&[1], x, y)),
            "SecondaryActivate" => point().map(|(x, y)| self.click(&[2], x, y)),
            "ContextMenu" => point().map(|(x, y)| self.click(&[3], x, y)),
            // A notch is 120, upwards (or leftwards) positive; X's wheel is buttons 4 to 7.
            "Scroll" => params.get::<(i32, String)>().map(|(delta, orientation)| {
                let button = match (orientation.as_str(), delta > 0) {
                    ("horizontal", true) => 6,
                    ("horizontal", false) => 7,
                    (_, true) => 4,
                    (_, false) => 5,
                };
                let notches = (delta.unsigned_abs() / 120).max(1) as usize;
                // The wheel goes to the pointer: where the icon's container last was.
                self.click(&vec![button; notches], i32::MIN, i32::MIN)
            }),
            _ => None,
        };
        if let Some(Err(e)) = result {
            eprintln!("winxp-xembed: {method} on icon {:#x}: {e}", self.window);
        }
    }

    /// Press and release `buttons` on the icon, with the X pointer at `x`, `y` (`i32::MIN`:
    /// where the container is).
    fn click(&self, buttons: &[u8], x: i32, y: i32) -> Result<(), Error> {
        let Some(tray) = self.tray.upgrade() else {
            return Ok(());
        };
        let conn = &tray.conn;
        let (x, y) = if x == i32::MIN {
            let at = conn.get_geometry(self.container)?.reply()?;
            (i32::from(at.x), i32::from(at.y))
        } else {
            (x, y)
        };
        // The container's top left under the pointer, above every other X window, and taking
        // the pointer, so the program finds its icon where the user clicked.
        conn.configure_window(
            self.container,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .stack_mode(StackMode::ABOVE),
        )?;
        conn.shape_mask(shape::SO::SET, shape::SK::INPUT, self.container, 0, 0, NONE)?;
        let (x, y) = (x as i16, y as i16);
        conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, CURRENT_TIME, tray.root, x, y, 0)?;
        for &button in buttons {
            conn.xtest_fake_input(BUTTON_PRESS_EVENT, button, CURRENT_TIME, tray.root, x, y, 0)?;
            conn.xtest_fake_input(
                BUTTON_RELEASE_EVENT,
                button,
                CURRENT_TIME,
                tray.root,
                x,
                y,
                0,
            )?;
        }
        // Once the server has delivered them, let the pointer through again.
        conn.get_input_focus()?.reply()?;
        let_through(conn, self.container)?;
        conn.flush()?;
        Ok(())
    }
}
