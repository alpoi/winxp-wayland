//! The two-column Start menu: pinned and recent programs on the left, places on the right.
//! Layout follows luna.msstyles' [StartPanel*] sections; see style.css and luna.rs.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::all_programs::{self, Cascade, Place};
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
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        window.set_hide_on_close(true);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&user_pane());
        let columns = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let (programs, more) = programs_column();
        columns.append(&programs);
        columns.append(&places_column(app));
        root.append(&columns);
        root.append(&log_off_pane(app));
        window.set_child(Some(&root));
        all_programs_menu(app, &window, &root, &more);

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

fn user_name() -> String {
    let name = glib::real_name().to_string_lossy().into_owned();
    if name.is_empty() || name == "Unknown" {
        glib::user_name().to_string_lossy().into_owned()
    } else {
        name
    }
}

/// [StartPanel.UserPane]: the user's picture in its tile, then their name.
fn user_pane() -> gtk::Widget {
    let pane = gtk::Box::builder().css_classes(["user"]).build();
    let tile = gtk::Box::builder().css_classes(["user-tile"]).build();
    let face = glib::home_dir().join(".face");
    if face.is_file() {
        let picture = gtk::Picture::for_filename(face);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_size_request(48, 48);
        tile.append(&picture);
    }
    pane.append(&tile);
    pane.append(&gtk::Label::new(Some(&user_name())));
    pane.upcast()
}

/// An entry that hides the menu, then runs `action`. `detail` is the gray second line that
/// pinned programs have; `bold` is for the first places, as XP has them.
fn item(
    icon: &gio::Icon,
    icon_size: i32,
    label: &str,
    detail: Option<&str>,
    bold: bool,
    action: impl Fn() + 'static,
) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let image = gtk::Image::from_gicon(icon);
    image.set_pixel_size(icon_size);
    image.add_css_class("icon");
    row.append(&image);
    let text = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .build();
    let name = gtk::Label::builder().label(label).xalign(0.0).build();
    if bold {
        name.add_css_class("bold");
    }
    text.append(&name);
    if let Some(detail) = detail {
        let detail = gtk::Label::builder()
            .label(detail)
            .xalign(0.0)
            .css_classes(["detail"])
            .build();
        text.append(&detail);
    }
    row.append(&text);

    let button = gtk::Button::builder()
        .child(&row)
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

/// A pinned program: the user's default handler for `scheme`, as XP pins the default browser
/// and e-mail program.
fn pinned(scheme: &str, label: &str, icon: &str) -> gtk::Button {
    let info = gio::AppInfo::default_for_uri_scheme(scheme);
    let detail = info.as_ref().map(|i| i.display_name().to_string());
    let icon = info
        .as_ref()
        .and_then(|i| i.icon())
        .unwrap_or_else(|| themed(icon));
    item(&icon, 32, label, detail.as_deref(), true, move || {
        if let Some(info) = &info
            && let Err(e) = info.launch(&[], None::<&gio::AppLaunchContext>)
        {
            eprintln!("winxp-shell: cannot launch {}: {e}", info.name());
        }
    })
}

fn themed(name: &str) -> gio::Icon {
    gio::ThemedIcon::new(name).upcast()
}

fn separator() -> gtk::Widget {
    gtk::Box::builder()
        .css_classes(["separator"])
        .build()
        .upcast()
}

/// Open the All Programs menu from `more`, on hover after XP's delay or on click, and close it
/// with the Start menu or when the pointer rests on another item.
fn all_programs_menu(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    root: &gtk::Box,
    more: &gtk::Button,
) {
    let cascade = Rc::new(Cascade::default());
    let done: Rc<dyn Fn()> = {
        let window = window.downgrade();
        Rc::new(move || {
            if let Some(w) = window.upgrade() {
                w.set_visible(false);
            }
        })
    };
    let opener: Rc<dyn Fn() -> Option<Rc<all_programs::Menu>>> = {
        let (app, window, more) = (app.clone(), window.downgrade(), more.downgrade());
        Rc::new(move || {
            let (window, more) = (window.upgrade()?, more.upgrade()?);
            let surface = window.surface()?;
            let monitor = gdk::Display::default()?.monitor_at_surface(&surface)?;
            let m = more.compute_bounds(&window)?;
            // The window sits on the taskbar, at the left edge. As measured in XP, the menu
            // starts 145px into All Programs, its bottom level with the bottom of the
            // highlight ([StartPanel.MorePrograms] ContentMargins: 6 below).
            let window_top = monitor.geometry().height() - taskbar::HEIGHT - window.height();
            let place = Place::Above {
                left: m.x() as i32 + 145,
                bottom: window_top + (m.y() + m.height()) as i32 - 6,
            };
            Some(all_programs::open(
                &app,
                all_programs::entries(),
                &monitor,
                place,
                done.clone(),
            ))
        })
    };

    more.connect_clicked({
        let (cascade, opener) = (cascade.clone(), opener.clone());
        move |b| cascade.activate(b.upcast_ref(), Some(&opener))
    });
    // Resting on All Programs opens it; resting anywhere else in the Start menu closes it.
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion({
        let (cascade, more, root) = (cascade.clone(), more.downgrade(), root.downgrade());
        move |_, x, y| {
            let (Some(more), Some(root)) = (more.upgrade(), root.upgrade()) else {
                return;
            };
            let over_more = more
                .compute_bounds(&root)
                .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
            if over_more {
                cascade.hover(more.upcast_ref(), Some(opener.clone()));
            } else {
                cascade.hover(root.upcast_ref(), None);
            }
        }
    });
    root.add_controller(motion);
    window.connect_visible_notify(move |w| {
        if !w.is_visible() {
            cascade.close();
        }
    });
}

/// [StartPanel.ProgList] and [StartPanel.MorePrograms].
fn programs_column() -> (gtk::Widget, gtk::Button) {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["programs"])
        .build();
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .css_classes(["list"])
        .build();
    list.append(&pinned("https", "Internet", "web-browser"));
    list.append(&pinned("mailto", "E-mail", "internet-mail"));
    list.append(&separator());
    // TODO: most-frequently-used programs.
    list.append(&gtk::Box::builder().vexpand(true).build());
    list.append(&separator());
    column.append(&list);

    let more = gtk::Button::builder().css_classes(["more"]).build();
    let row = gtk::Box::builder().halign(gtk::Align::Center).build();
    row.append(
        &gtk::Label::builder()
            .label("All Programs")
            .use_underline(true)
            .build(),
    );
    row.append(&gtk::Box::builder().css_classes(["arrow"]).build());
    more.set_child(Some(&row));
    column.append(&more);
    (column.upcast(), more)
}

fn special_dir_uri(dir: glib::UserDirectory) -> String {
    glib::user_special_dir(dir)
        .map(|p| gio::File::for_path(p).uri().to_string())
        .unwrap_or_else(home_uri)
}

/// [StartPanel.PlacesList].
fn places_column(app: &gtk::Application) -> gtk::Widget {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["places"])
        .build();
    // GTK clips a repeating background to the content box, so the padding goes on a child.
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .css_classes(["list"])
        .build();
    column.append(&list);
    let places = [
        (
            "My Documents",
            "folder-documents",
            glib::UserDirectory::Documents,
        ),
        (
            "My Pictures",
            "folder-pictures",
            glib::UserDirectory::Pictures,
        ),
        ("My Music", "folder-music", glib::UserDirectory::Music),
    ];
    for (label, icon, dir) in places {
        let uri = special_dir_uri(dir);
        list.append(&item(&themed(icon), 24, label, None, true, move || {
            launch_uri(&uri)
        }));
    }
    list.append(&item(
        &themed("computer"),
        24,
        "My Computer",
        None,
        true,
        || launch_uri("file:///"),
    ));
    list.append(&separator());
    list.append(&item(
        &themed("preferences-system"),
        24,
        "Control Panel",
        None,
        false,
        || eprintln!("winxp-shell: Control Panel TODO"),
    ));
    list.append(&separator());
    let a = app.clone();
    list.append(&item(
        &themed("system-run"),
        24,
        "Run...",
        None,
        false,
        move || dialogs::run_dialog(&a),
    ));
    column.upcast()
}

/// A [StartPanel.Logoff] button: its icon comes from the theme (see luna.rs), by `kind`.
fn log_off_button(kind: &str, label: &str, action: impl Fn() + 'static) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.append(&gtk::Box::builder().css_classes(["icon", kind]).build());
    row.append(&gtk::Label::new(Some(label)));
    let button = gtk::Button::builder()
        .child(&row)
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

fn log_off_pane(app: &gtk::Application) -> gtk::Widget {
    let pane = gtk::Box::builder().css_classes(["logoff"]).build();
    let buttons = gtk::Box::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    buttons.append(&log_off_button("log-off", "Log Off", || {
        spawn("labwc --exit")
    }));
    let a = app.clone();
    buttons.append(&log_off_button(
        "turn-off",
        "Turn Off Computer",
        move || dialogs::turn_off_dialog(&a),
    ));
    pane.append(&buttons);
    pane.upcast()
}
