//! How every program smooths its fonts: Effects' method, or not at all (effects.rs).
//!
//! All of them ask fontconfig, so it's set in a file that winxp-session's includes last,
//! `~/.local/state/winxp-wayland/fonts.conf`. GTK only follows that to smooth less than its own
//! setting, GNOME's `font-antialiasing`, so that's set too. A program that starts reads both.
//! Those running are told that the file changed:
//!
//! - GTK 4 by the settings portal, which watches fontconfig's files.
//! - GTK 3 by `org.gtk.Settings`, which GNOME's settings daemon has elsewhere, once the portal has
//!   seen it: that's a GTK 3 program itself, and told first, it finds nothing new in the files
//!   and tells nobody. On Xwayland, by winxp-xembed's XSETTINGS.
//! - Qt by our platform theme (qt/theme.cpp), which watches the file.
//! - labwc, for its title bars, by SIGHUP (compositor/labwc/patches/font-reload.patch).

use std::cell::{Cell, RefCell};

use gtk::gdk;
use gtk::glib::translate::{IntoGlib, ToGlibPtr};
use gtk::prelude::*;
use gtk4_layer_shell::LayerShell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Smoothing {
    /// Only black and white.
    None,
    /// Greys, at the sizes the font's gasp table allows.
    Standard,
    /// By the thirds of an LCD's pixels, at every size.
    ClearType,
}

const INTERFACE: &str = "org.gnome.desktop.interface";
const NAME: &str = "org.gtk.Settings";
const PATH: &str = "/org/gtk/Settings";
const XML: &str = r#"<node><interface name="org.gtk.Settings">
  <property name="FontconfigTimestamp" type="x" access="read"/>
</interface></node>"#;

thread_local! {
    /// When the portal last saw fontconfig's files change, in microseconds, as
    /// `org.gtk.Settings` gives it.
    static CHANGED: Cell<i64> = const { Cell::new(0) };
    static CLEARTYPE: Cell<bool> = const { Cell::new(false) };
    static PORTAL: RefCell<Option<gio::SignalSubscription>> = const { RefCell::new(None) };
}

impl Smoothing {
    /// The file. It comes after the gasp tables' rules (tools/gasp-fontconfig.py), which
    /// ClearType keeps only for the hints. Its filter is GDI's, a pixel wide.
    fn conf(self) -> String {
        let edits: &[&str] = match self {
            Self::None => &[r#"<edit name="antialias" mode="assign"><bool>false</bool></edit>"#],
            Self::Standard => &[],
            Self::ClearType => &[
                r#"<edit name="antialias" mode="assign"><bool>true</bool></edit>"#,
                r#"<edit name="rgba" mode="assign"><const>rgb</const></edit>"#,
                r#"<edit name="lcdfilter" mode="assign"><const>lcdlight</const></edit>"#,
            ],
        };
        let rule = if edits.is_empty() {
            String::new()
        } else {
            format!(
                "  <match target=\"font\">\n    {}\n  </match>\n",
                edits.join("\n    ")
            )
        };
        format!(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n\
             <!-- Written by winxp-shell: Display Properties' Effects -->\n\
             <fontconfig>\n{rule}</fontconfig>\n"
        )
    }

    /// Set it in every program.
    pub fn apply(self) {
        let path = crate::state_path("fonts.conf");
        let conf = self.conf();
        if std::fs::read_to_string(&path).is_ok_and(|kept| kept == conf) {
            return;
        }
        crate::save_state(&path, &conf);
        self.set_in_gtk();
        let interface = gio::SettingsSchemaSource::default()
            .and_then(|source| source.lookup(INTERFACE, true))
            .map(|_| gio::Settings::new(INTERFACE));
        if let Some(interface) = interface {
            // Without one of the user's own, session/dconf has Standard's.
            let set = match self {
                Self::None => interface.set_string("font-antialiasing", "none"),
                Self::Standard => {
                    interface.reset("font-antialiasing");
                    Ok(())
                }
                Self::ClearType => interface.set_string("font-antialiasing", "rgba"),
            };
            if let Err(e) = set {
                log!("cannot set GTK's smoothing of fonts: {e}");
            }
        }

        // GTK reads fontconfig's files anew when this changes.
        if let Some(settings) = gtk::Settings::default() {
            let seconds = u32::try_from(glib::real_time() / 1_000_000).unwrap_or(u32::MAX);
            settings.set_property("gtk-fontconfig-timestamp", seconds);
        }
        if let Some(labwc) = std::env::var("LABWC_PID")
            .ok()
            .and_then(|pid| pid.parse().ok())
        {
            // SAFETY: only sends a signal, to the compositor that started the shell.
            unsafe { libc::kill(labwc, libc::SIGHUP) };
        }
    }

    /// The shell's own GTK, whose text main.rs sets up.
    fn set_in_gtk(self) {
        let cleartype = self == Self::ClearType;
        if CLEARTYPE.replace(cleartype) != cleartype {
            choose_renderer();
            reopen_surfaces();
        }
        for window in gtk::Window::list_toplevels() {
            draw_all(&window);
        }
    }

    /// As the session starts, before the first window.
    pub fn start(self) {
        follow_widgets();
        self.apply();
        self.set_in_gtk();
        gio::bus_own_name(
            gio::BusType::Session,
            NAME,
            gio::BusNameOwnerFlags::NONE,
            |bus, _| match serve(&bus) {
                Ok(()) => PORTAL.set(Some(follow_portal(&bus))),
                Err(e) => log!("cannot serve {NAME}: {e}"),
            },
            |_, _| {},
            |_, _| log!("another program has {NAME}"),
        );
    }
}

/// GTK's renderers on the graphics card have no ClearType, so have the windows that open from now
/// on drawn with its cairo one for that. Only for that: it blurs shadows less like XP's. Not by
/// `GSK_RENDERER`, which every program the shell starts would take over.
fn choose_renderer() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let renderer = if CLEARTYPE.get() {
        c"cairo".as_ptr()
    } else {
        std::ptr::null()
    };
    let display: *mut gdk::ffi::GdkDisplay = display.to_glib_none().0;
    // SAFETY: GTK reads this key as a C string or null (gskrenderer.c), and this one is static.
    unsafe {
        glib::gobject_ffi::g_object_set_data(
            display.cast(),
            c"gsk-renderer".as_ptr(),
            renderer.cast_mut().cast(),
        );
    }
}

/// Open the taskbar, the desktop and the shell's other surfaces again, as a window keeps the
/// renderer it opened with. Dialogs keep theirs until they're closed.
fn reopen_surfaces() {
    for window in gtk::Window::list_toplevels() {
        let Ok(window) = window.downcast::<gtk::Window>() else {
            continue;
        };
        if window.is_layer_window() && window.is_realized() {
            let visible = window.is_visible();
            window.set_visible(false);
            WidgetExt::unrealize(&window);
            window.set_visible(visible);
        }
    }
}

/// Have `widget` draw its text with ClearType, or as GTK's settings say. GTK 4 only ever asks for
/// greys itself, but lets a widget ask for more.
#[expect(deprecated, reason = "GTK 4 has no other way to ClearType")]
fn draw(widget: &gtk::Widget) {
    let options = CLEARTYPE.get().then(|| {
        let mut options = gtk::cairo::FontOptions::new()?;
        options.set_antialias(gtk::cairo::Antialias::Subpixel);
        options.set_subpixel_order(gtk::cairo::SubpixelOrder::Rgb);
        Ok::<_, gtk::cairo::Error>(options)
    });
    widget.set_font_options(options.and_then(Result::ok).as_ref());
}

fn draw_all(widget: &gtk::Widget) {
    draw(widget);
    widget.queue_draw();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        draw_all(&widget);
        child = widget.next_sibling();
    }
}

/// Call `draw` on each widget as it's realized from now on, before it's first drawn.
fn follow_widgets() {
    unsafe extern "C" fn realized(
        _: *mut glib::gobject_ffi::GSignalInvocationHint,
        _: std::ffi::c_uint,
        values: *const glib::gobject_ffi::GValue,
        _: glib::ffi::gpointer,
    ) -> glib::ffi::gboolean {
        // SAFETY: the first value of a signal is the object it's emitted on.
        let widget = unsafe { &*values.cast::<glib::Value>() }.get::<gtk::Widget>();
        if let Ok(widget) = widget
            && CLEARTYPE.get()
        {
            draw(&widget);
        }
        glib::ffi::GTRUE
    }
    // The signal is there once its class is.
    let class = glib::Class::<gtk::Widget>::from_type(gtk::Widget::static_type());
    // SAFETY: the hook keeps no data, and GTK emits this only on the main thread.
    unsafe {
        let signal = glib::gobject_ffi::g_signal_lookup(
            c"realize".as_ptr(),
            gtk::Widget::static_type().into_glib(),
        );
        glib::gobject_ffi::g_signal_add_emission_hook(
            signal,
            0,
            Some(realized),
            std::ptr::null_mut(),
            None,
        );
    }
    drop(class);
}

fn serve(bus: &gio::DBusConnection) -> Result<(), glib::Error> {
    let info = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = info.lookup_interface(NAME).expect("its interface");
    bus.register_object(PATH, &interface)
        .property(|_, _, _, _, _| CHANGED.get().to_variant())
        .build()?;
    Ok(())
}

/// Tell GTK 3 when the portal tells GTK 4.
fn follow_portal(bus: &gio::DBusConnection) -> gio::SignalSubscription {
    bus.subscribe_to_signal(
        Some("org.freedesktop.portal.Desktop"),
        Some("org.freedesktop.portal.Settings"),
        Some("SettingChanged"),
        Some("/org/freedesktop/portal/desktop"),
        Some("org.gnome.fontconfig"),
        gio::DBusSignalFlags::NONE,
        |signal| {
            let now = glib::real_time();
            CHANGED.set(now);
            if let Err(e) = tell(signal.connection, now) {
                log!("cannot tell GTK 3 of the fonts' smoothing: {e}");
            }
        },
    )
}

fn tell(bus: &gio::DBusConnection, changed: i64) -> Result<(), glib::Error> {
    let properties = glib::VariantDict::new(None);
    properties.insert("FontconfigTimestamp", changed);
    bus.emit_signal(
        None,
        PATH,
        "org.freedesktop.DBus.Properties",
        "PropertiesChanged",
        Some(&glib::Variant::tuple_from_iter([
            NAME.to_variant(),
            properties.end(),
            Vec::<String>::new().to_variant(),
        ])),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_standard_leaves_the_fonts_rules() {
        assert!(!Smoothing::Standard.conf().contains("<match"));
        assert!(Smoothing::None.conf().contains("<bool>false</bool>"));
        assert!(Smoothing::ClearType.conf().contains("<const>rgb</const>"));
    }
}
