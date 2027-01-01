//! The XSETTINGS manager: GTK 3 programs on Xwayland read their settings (font, text rendering,
//! cursors, sounds ...) from it, not from dconf as on Wayland. Without one they draw with GTK's
//! defaults: Sans 10, medium hinting, Adwaita's cursors.
//!
//! It owns `_XSETTINGS_S0` and serves the dconf keys GTK 3 reads on Wayland (its
//! `gdkscreen-wayland.c`), under the names GTK 3 reads on X11 (`gdksettings.c`), so a program
//! draws the same on either. It follows changes to them, as GTK does on Wayland.

use std::cell::{Cell, RefCell};

use gio::prelude::*;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME};

use crate::Error;

/// The shell's fontconfig file, of Display Properties' Effects (shell/src/font_smoothing.rs).
fn fonts_conf() -> std::path::PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("winxp-wayland/fonts.conf")
}

const INTERFACE: &str = "org.gnome.desktop.interface";

/// Each setting GTK 3 reads from dconf on Wayland, as it's named in XSETTINGS: its schema and
/// key. Booleans are served as 0 or 1, enums as their nicks.
const KEYS: &[(&str, &str, &str)] = &[
    ("Net/ThemeName", INTERFACE, "gtk-theme"),
    ("Gtk/KeyThemeName", INTERFACE, "gtk-key-theme"),
    ("Net/IconThemeName", INTERFACE, "icon-theme"),
    ("Gtk/CursorThemeName", INTERFACE, "cursor-theme"),
    ("Gtk/CursorThemeSize", INTERFACE, "cursor-size"),
    ("Gtk/FontName", INTERFACE, "font-name"),
    ("Net/CursorBlink", INTERFACE, "cursor-blink"),
    ("Net/CursorBlinkTime", INTERFACE, "cursor-blink-time"),
    ("Gtk/CursorBlinkTimeout", INTERFACE, "cursor-blink-timeout"),
    ("Gtk/IMModule", INTERFACE, "gtk-im-module"),
    ("Gtk/EnableAnimations", INTERFACE, "enable-animations"),
    (
        "Gtk/EnablePrimaryPaste",
        INTERFACE,
        "gtk-enable-primary-paste",
    ),
    ("Gtk/OverlayScrolling", INTERFACE, "overlay-scrolling"),
    (
        "Net/DoubleClickTime",
        "org.gnome.desktop.peripherals.mouse",
        "double-click",
    ),
    (
        "Net/DndDragThreshold",
        "org.gnome.desktop.peripherals.mouse",
        "drag-threshold",
    ),
    (
        "Net/SoundThemeName",
        "org.gnome.desktop.sound",
        "theme-name",
    ),
    (
        "Net/EnableEventSounds",
        "org.gnome.desktop.sound",
        "event-sounds",
    ),
    (
        "Net/EnableInputFeedbackSounds",
        "org.gnome.desktop.sound",
        "input-feedback-sounds",
    ),
    (
        "Gtk/RecentFilesMaxAge",
        "org.gnome.desktop.privacy",
        "recent-files-max-age",
    ),
    (
        "Gtk/RecentFilesEnabled",
        "org.gnome.desktop.privacy",
        "remember-recent-files",
    ),
    (
        "Gtk/DecorationLayout",
        "org.gnome.desktop.wm.preferences",
        "button-layout",
    ),
    (
        "Gtk/TitlebarDoubleClick",
        "org.gnome.desktop.wm.preferences",
        "action-double-click-titlebar",
    ),
    (
        "Gtk/TitlebarMiddleClick",
        "org.gnome.desktop.wm.preferences",
        "action-middle-click-titlebar",
    ),
    (
        "Gtk/TitlebarRightClick",
        "org.gnome.desktop.wm.preferences",
        "action-right-click-titlebar",
    ),
    (
        "Gtk/KeynavUseCaret",
        "org.gnome.desktop.a11y",
        "always-show-text-caret",
    ),
];

#[derive(Clone, PartialEq)]
enum Value {
    Int(i32),
    Str(String),
}

pub struct XSettings {
    window: Window,
    property: Atom,
    /// One per schema in `KEYS` that's installed.
    schemas: Vec<gio::Settings>,
    /// The property's serial, and each setting's value and the serial it last changed at.
    serial: Cell<u32>,
    values: RefCell<Vec<(&'static str, Value, u32)>>,
    /// Watches `fonts_conf`.
    fonts: Option<gio::FileMonitor>,
    /// Another program took the selection over.
    lost: Cell<bool>,
}

impl XSettings {
    /// Own the screen's XSETTINGS selection and serve the settings on it. None if another
    /// program already does.
    pub fn new(conn: &RustConnection, screen: usize) -> Result<Option<XSettings>, Error> {
        let selection = conn
            .intern_atom(false, format!("_XSETTINGS_S{screen}").as_bytes())?
            .reply()?
            .atom;
        let property = conn
            .intern_atom(false, b"_XSETTINGS_SETTINGS")?
            .reply()?
            .atom;
        let manager = conn.intern_atom(false, b"MANAGER")?.reply()?.atom;
        let root = conn.setup().roots[screen].root;
        if conn.get_selection_owner(selection)?.reply()?.owner != x11rb::NONE {
            log!("another program is the XSETTINGS manager");
            return Ok(None);
        }

        let window = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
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
        let source = gio::SettingsSchemaSource::default();
        let mut schemas: Vec<gio::Settings> = Vec::new();
        for &(_, id, _) in KEYS {
            if schemas.iter().any(|s| s.schema_id().as_deref() == Some(id)) {
                continue;
            }
            if source.as_ref().and_then(|s| s.lookup(id, true)).is_some() {
                schemas.push(gio::Settings::new(id));
            } else {
                log!("no GSettings schema {id}");
            }
        }
        let settings = XSettings {
            window,
            property,
            schemas,
            serial: Cell::new(0),
            values: RefCell::default(),
            fonts: gio::File::for_path(fonts_conf())
                .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
                .ok(),
            lost: Cell::new(false),
        };
        settings.publish(conn)?;

        conn.set_selection_owner(window, selection, CURRENT_TIME)?;
        if conn.get_selection_owner(selection)?.reply()?.owner != window {
            log!("another program is the XSETTINGS manager");
            conn.destroy_window(window)?;
            return Ok(None);
        }
        let event =
            ClientMessageEvent::new(32, root, manager, [CURRENT_TIME, selection, window, 0, 0]);
        conn.send_event(false, root, EventMask::STRUCTURE_NOTIFY, event)?;
        Ok(Some(settings))
    }

    pub fn window(&self) -> Window {
        self.window
    }

    /// Call `changed` whenever one of the settings may have changed.
    pub fn watch(&self, changed: impl Fn() + Clone + 'static) {
        for schema in &self.schemas {
            let changed = changed.clone();
            schema.connect_changed(None, move |_, _| changed());
        }
        if let Some(fonts) = &self.fonts {
            fonts.connect_changed(move |_, _, _, _| changed());
        }
    }

    /// Another program took the selection: stop serving.
    pub fn lose(&self) {
        log!("another program took over XSETTINGS");
        self.lost.set(true);
    }

    /// Read the settings, and write them to the property if they changed.
    pub fn publish(&self, conn: &RustConnection) -> Result<(), Error> {
        if self.lost.get() {
            return Ok(());
        }
        let current = self.read();
        let mut values = self.values.borrow_mut();
        let first = values.is_empty();
        let unchanged = current.len() == values.len()
            && current
                .iter()
                .zip(values.iter())
                .all(|((name, value), (old_name, old, _))| name == old_name && value == old);
        if !first && unchanged {
            return Ok(());
        }
        let serial = if first { 0 } else { self.serial.get() + 1 };
        self.serial.set(serial);
        let old = std::mem::take(&mut *values);
        *values = current
            .into_iter()
            .map(|(name, value)| {
                let last = old
                    .iter()
                    .find(|(n, v, _)| *n == name && *v == value)
                    .map_or(serial, |&(_, _, last)| last);
                (name, value, last)
            })
            .collect();
        conn.change_property8(
            PropMode::REPLACE,
            self.window,
            self.property,
            self.property,
            &encode(serial, &values),
        )?;
        Ok(())
    }

    /// The settings' current values, as GTK 3 makes them from dconf on Wayland.
    fn read(&self) -> Vec<(&'static str, Value)> {
        let schema = |id: &str| {
            self.schemas
                .iter()
                .find(|s| s.schema_id().as_deref() == Some(id))
        };
        let has = |settings: &gio::Settings, key: &str| {
            settings
                .settings_schema()
                .is_some_and(|schema| schema.has_key(key))
        };
        let mut values = Vec::new();
        for &(name, id, key) in KEYS {
            let Some(settings) = schema(id).filter(|s| has(s, key)) else {
                continue;
            };
            let variant = settings.value(key);
            let value = if let Some(s) = variant.str() {
                // GTK 3 names the application menu "menu".
                if key == "button-layout" {
                    Value::Str(s.replace("appmenu", "menu"))
                } else {
                    Value::Str(s.to_owned())
                }
            } else if let Some(b) = variant.get::<bool>() {
                Value::Int(b.into())
            } else if let Some(i) = variant.get::<i32>() {
                Value::Int(i)
            } else if let Some(u) = variant.get::<u32>() {
                Value::Int(i32::try_from(u).unwrap_or(i32::MAX))
            } else {
                continue;
            };
            values.push((name, value));
        }

        // GTK 3 reads fontconfig's files anew when this changes, as GNOME's settings daemon has it.
        let changed = std::fs::metadata(fonts_conf())
            .and_then(|file| file.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
        if let Some(changed) = changed {
            let seconds = i32::try_from(changed.as_secs()).unwrap_or(i32::MAX);
            values.push(("Fontconfig/Timestamp", Value::Int(seconds)));
        }

        // Text rendering, from the interface's enums, as GTK 3's update_xft_settings.
        if let Some(settings) = schema(INTERFACE)
            && ["font-antialiasing", "font-hinting", "font-rgba-order"]
                .iter()
                .all(|key| has(settings, key))
        {
            let antialiasing = settings.string("font-antialiasing");
            let hinting = settings.string("font-hinting");
            let rgba = if antialiasing == "rgba" {
                settings.string("font-rgba-order").to_string()
            } else {
                "none".to_owned()
            };
            values.push(("Xft/Antialias", Value::Int((antialiasing != "none").into())));
            values.push(("Xft/Hinting", Value::Int((hinting != "none").into())));
            values.push(("Xft/HintStyle", Value::Str(format!("hint{hinting}"))));
            values.push(("Xft/RGBA", Value::Str(rgba)));
        }
        if let Some(settings) = schema(INTERFACE).filter(|s| has(s, "text-scaling-factor")) {
            let dpi = 96.0 * settings.double("text-scaling-factor") * 1024.0;
            values.push(("Xft/DPI", Value::Int(dpi.round() as i32)));
        }
        values
    }
}

/// The `_XSETTINGS_SETTINGS` property's bytes, in our own byte order.
fn encode(serial: u32, values: &[(&str, Value, u32)]) -> Vec<u8> {
    fn pad(bytes: &mut Vec<u8>) {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    let mut bytes = vec![u8::from(cfg!(target_endian = "big")), 0, 0, 0];
    bytes.extend(serial.to_ne_bytes());
    bytes.extend((values.len() as u32).to_ne_bytes());
    for (name, value, last) in values {
        let kind: u8 = match value {
            Value::Int(_) => 0,
            Value::Str(_) => 1,
        };
        bytes.extend([kind, 0]);
        bytes.extend((name.len() as u16).to_ne_bytes());
        bytes.extend(name.as_bytes());
        pad(&mut bytes);
        bytes.extend(last.to_ne_bytes());
        match value {
            Value::Int(i) => bytes.extend(i.to_ne_bytes()),
            Value::Str(s) => {
                bytes.extend((s.len() as u32).to_ne_bytes());
                bytes.extend(s.as_bytes());
                pad(&mut bytes);
            }
        }
    }
    bytes
}
