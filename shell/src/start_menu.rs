//! The two-column Start menu: pinned and recent programs on the left, places on the right.

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::{dialogs, home_uri, launch_uri, spawn, taskbar};

pub struct StartMenu {
    window: gtk::ApplicationWindow,
}

impl StartMenu {
    pub fn new(app: &gtk::Application) -> Self {
        let window = gtk::ApplicationWindow::new(app);
        window.add_css_class("start-menu");
        window.init_layer_shell();
        window.set_namespace(Some("winxp-start-menu"));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_margin(Edge::Bottom, taskbar::HEIGHT);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        window.set_hide_on_close(true);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&header());
        let columns = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        columns.append(&programs_column());
        columns.append(&places_column(app));
        root.append(&columns);
        root.append(&footer(app));
        window.set_child(Some(&root));

        // Close on Escape or when focus moves elsewhere, as XP's menu does.
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed({
            let window = window.downgrade();
            move |_, key, _, _| {
                if key == gtk::gdk::Key::Escape {
                    if let Some(w) = window.upgrade() {
                        w.set_visible(false);
                    }
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        });
        window.add_controller(keys);
        window.connect_is_active_notify(|w| {
            if !w.is_active() {
                w.set_visible(false);
            }
        });

        Self { window }
    }

    pub fn toggle(&self) {
        self.window.set_visible(!self.window.is_visible());
    }

    /// Call `f` with the new state whenever the menu opens or closes.
    pub fn connect_visible(&self, f: impl Fn(bool) + 'static) {
        self.window
            .connect_visible_notify(move |w| f(w.is_visible()));
    }
}

fn header() -> gtk::Widget {
    let name = glib::real_name().to_string_lossy().into_owned();
    let name = if name.is_empty() || name == "Unknown" {
        glib::user_name().to_string_lossy().into_owned()
    } else {
        name
    };
    let header = gtk::Box::builder().css_classes(["header"]).build();
    // TODO: user picture tile
    header.append(&gtk::Label::new(Some(&name)));
    header.upcast()
}

/// An entry that hides the menu, then runs `action`.
fn item(label: &str, action: impl Fn() + 'static) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .css_classes(["item"])
        .build();
    button.connect_clicked(move |b| {
        if let Some(window) = b.root().and_downcast::<gtk::Window>() {
            window.set_visible(false);
        }
        action();
    });
    button
}

fn app_item(info: Option<gio::AppInfo>, fallback: &str) -> gtk::Button {
    let label = info
        .as_ref()
        .map_or(fallback.to_owned(), |i| i.display_name().to_string());
    item(&label, move || {
        if let Some(info) = &info
            && let Err(e) = info.launch(&[], None::<&gio::AppLaunchContext>)
        {
            eprintln!("winxp-shell: cannot launch {}: {e}", info.name());
        }
    })
}

fn programs_column() -> gtk::Widget {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["programs"])
        .build();
    column.append(&app_item(
        gio::AppInfo::default_for_uri_scheme("https"),
        "Internet",
    ));
    column.append(&app_item(
        gio::AppInfo::default_for_uri_scheme("mailto"),
        "E-mail",
    ));
    column.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    // TODO: most-frequently-used programs, then "All Programs" cascading menu
    column.upcast()
}

fn special_dir_uri(dir: glib::UserDirectory) -> String {
    glib::user_special_dir(dir)
        .map(|p| gio::File::for_path(p).uri().to_string())
        .unwrap_or_else(home_uri)
}

fn places_column(app: &gtk::Application) -> gtk::Widget {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["places"])
        .build();
    let places = [
        ("My Documents", glib::UserDirectory::Documents),
        ("My Pictures", glib::UserDirectory::Pictures),
        ("My Music", glib::UserDirectory::Music),
    ];
    for (label, dir) in places {
        let uri = special_dir_uri(dir);
        column.append(&item(label, move || launch_uri(&uri)));
    }
    column.append(&item("My Computer", || launch_uri("file:///")));
    column.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    column.append(&item("Control Panel", || {
        eprintln!("winxp-shell: Control Panel TODO")
    }));
    column.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let a = app.clone();
    column.append(&item("Run...", move || dialogs::run_dialog(&a)));
    column.upcast()
}

fn footer(app: &gtk::Application) -> gtk::Widget {
    let footer = gtk::Box::builder()
        .css_classes(["footer"])
        .halign(gtk::Align::End)
        .build();
    footer.append(&item("Log Off", || spawn("labwc --exit")));
    let a = app.clone();
    footer.append(&item("Turn Off Computer", move || {
        dialogs::turn_off_dialog(&a)
    }));
    footer.upcast()
}
