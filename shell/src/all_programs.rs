//! The All Programs menu and its cascading folders: [StartMenu::Toolbar] in luna.msstyles.
//!
//! Each menu is its own layer-shell surface placed by margins. None takes keyboard focus, so
//! the Start menu stays active and closes them all when it closes.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gio_unix::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// XP's default MenuShowDelay: how long the pointer rests on an item before its submenu opens
/// or the open one closes.
const SHOW_DELAY: Duration = Duration::from_millis(400);

/// Room for the drop shadow, right and below; see style.css.
const SHADOW: i32 = 5;

pub enum Entry {
    Folder(String, Rc<[Entry]>),
    App(gio_unix::DesktopAppInfo),
}

#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    apps: Vec<gio_unix::DesktopAppInfo>,
}

impl Folder {
    fn into_entries(self) -> Rc<[Entry]> {
        let mut apps = self.apps;
        apps.sort_by_cached_key(|a| a.display_name().to_lowercase());
        let folders = self
            .folders
            .into_iter()
            .map(|(name, f)| Entry::Folder(name, f.into_entries()));
        folders.chain(apps.into_iter().map(Entry::App)).collect()
    }
}

/// Where XP would file a program, from its desktop entry's categories. System tools go under
/// Accessories as in XP; other programs with no main category go in All Programs itself.
fn folder_for(categories: &str) -> &'static [&'static str] {
    let has = |c: &str| categories.split(';').any(|x| x == c);
    const FOLDERS: &[(&[&str], &[&str])] = &[
        (&["Game"], &["Games"]),
        (&["Development"], &["Programming"]),
        (&["Office"], &["Office"]),
        (&["Graphics"], &["Graphics"]),
        (&["AudioVideo", "Audio", "Video"], &["Multimedia"]),
        (&["Network"], &["Internet"]),
        (&["Education"], &["Education"]),
        (&["Science"], &["Science"]),
        (&["Accessibility"], &["Accessories", "Accessibility"]),
        (&["System", "Settings"], &["Accessories", "System Tools"]),
        (&["Utility", "TextEditor"], &["Accessories"]),
    ];
    FOLDERS
        .iter()
        .find(|(cats, _)| cats.iter().any(|c| has(c)))
        .map_or(&[], |(_, path)| *path)
}

/// The installed programs, sorted as XP sorts them: folders first, then programs, by name.
pub fn entries() -> Rc<[Entry]> {
    let mut root = Folder::default();
    for app in gio::AppInfo::all() {
        let Ok(app) = app.downcast::<gio_unix::DesktopAppInfo>() else {
            continue;
        };
        if !app.should_show() {
            continue;
        }
        let categories = app.categories().unwrap_or_default();
        let mut folder = &mut root;
        for name in folder_for(&categories) {
            folder = folder.folders.entry((*name).to_owned()).or_default();
        }
        folder.apps.push(app);
    }
    root.into_entries()
}

/// Where a menu goes, in the monitor's coordinates: its left edge and its top, or its bottom.
pub enum Place {
    Above { left: i32, bottom: i32 },
    Beside { left: i32, top: i32 },
}

/// One open menu.
pub struct Menu {
    window: gtk::Window,
    cascade: Rc<Cascade>,
}

impl Menu {
    fn close(&self) {
        self.cascade.close();
        self.window.destroy();
    }
}

type Opener = Rc<dyn Fn() -> Option<Rc<Menu>>>;

/// The submenu open from one menu (or from the Start menu), with XP's hover timing.
#[derive(Default)]
pub struct Cascade {
    child: RefCell<Option<Rc<Menu>>>,
    open_item: RefCell<Option<gtk::Widget>>,
    pending: RefCell<Option<(gtk::Widget, glib::SourceId)>>,
}

impl Cascade {
    /// The pointer came to rest on `item`. After the delay, open its submenu (when `open`
    /// gives one), or close the one that is open.
    pub fn hover(self: &Rc<Self>, item: &gtk::Widget, open: Option<Opener>) {
        if let Some((pending, _)) = &*self.pending.borrow()
            && pending == item
        {
            return;
        }
        self.cancel();
        if self.open_item.borrow().as_ref() == Some(item) {
            return;
        }
        let me = self.clone();
        let target = item.clone();
        let id = glib::timeout_add_local_once(SHOW_DELAY, move || {
            me.pending.replace(None);
            me.activate(&target, open.as_ref());
        });
        self.pending.replace(Some((item.clone(), id)));
    }

    /// Open `item`'s submenu now, as a click does.
    pub fn activate(&self, item: &gtk::Widget, open: Option<&Opener>) {
        self.cancel();
        if self.open_item.borrow().as_ref() == Some(item) {
            return;
        }
        self.close_child();
        if let Some(menu) = open.and_then(|open| open()) {
            item.add_css_class("open");
            self.child.replace(Some(menu));
            self.open_item.replace(Some(item.clone()));
        }
    }

    pub fn close(&self) {
        self.cancel();
        self.close_child();
    }

    fn cancel(&self) {
        if let Some((_, id)) = self.pending.take() {
            id.remove();
        }
    }

    fn close_child(&self) {
        if let Some(menu) = self.child.take() {
            menu.close();
        }
        if let Some(item) = self.open_item.take() {
            item.remove_css_class("open");
        }
    }
}

/// XP's submenu arrow: a 4×7 triangle in the text color.
fn arrow(folder: bool) -> gtk::Widget {
    let area = gtk::DrawingArea::builder()
        .content_width(4)
        .content_height(7)
        .valign(gtk::Align::Center)
        .css_classes(["arrow"])
        .build();
    if folder {
        area.set_draw_func(|area, cr, _, _| {
            let c = area.color();
            cr.set_source_rgba(
                c.red().into(),
                c.green().into(),
                c.blue().into(),
                c.alpha().into(),
            );
            for (x, (top, height)) in [(0, 7), (1, 5), (2, 3), (3, 1)].into_iter().enumerate() {
                cr.rectangle(x as f64, top as f64, 1.0, height as f64);
            }
            let _ = cr.fill();
        });
    }
    area.upcast()
}

fn item(icon: Option<gio::Icon>, label: &str, folder: bool) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let image = match icon {
        Some(icon) => gtk::Image::from_gicon(&icon),
        None => gtk::Image::new(),
    };
    image.set_pixel_size(16);
    image.add_css_class("icon");
    row.append(&image);
    row.append(
        &gtk::Label::builder()
            .label(label)
            .xalign(0.0)
            .hexpand(true)
            .build(),
    );
    row.append(&arrow(folder));
    gtk::Button::builder()
        .child(&row)
        .css_classes(["item"])
        .build()
}

/// Open a menu of `entries` at `place` on `monitor`. `done` runs after a program starts.
pub fn open(
    app: &gtk::Application,
    entries: Rc<[Entry]>,
    monitor: &gdk::Monitor,
    place: Place,
    done: Rc<dyn Fn()>,
) -> Rc<Menu> {
    let window = gtk::Window::builder()
        .application(app)
        .css_classes(["all-programs"])
        .build();
    window.init_layer_shell();
    window.set_namespace(Some("winxp-start-menu"));
    window.set_layer(Layer::Overlay);
    window.set_monitor(Some(monitor));
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Top, true);
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);

    let cascade = Rc::new(Cascade::default());
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["flyout"])
        .build();

    // Weak, so that the items' handlers don't keep their own window alive.
    let weak_window = window.downgrade();
    for entry in entries.iter() {
        let (button, opener): (gtk::Button, Option<Opener>) = match entry {
            Entry::Folder(name, children) => {
                let button = item(Some(gio::ThemedIcon::new("folder").upcast()), name, true);
                let (app, monitor, done) = (app.clone(), monitor.clone(), done.clone());
                let (children, weak_button, weak_window) =
                    (children.clone(), button.downgrade(), weak_window.clone());
                let opener: Opener = Rc::new(move || {
                    let (button, window) = (weak_button.upgrade()?, weak_window.upgrade()?);
                    // Beside this menu, its first item level with the folder.
                    let b = button.compute_bounds(&window)?;
                    let (left, top) = (window.margin(Edge::Left), window.margin(Edge::Top));
                    let place = Place::Beside {
                        left: left + window.width() - SHADOW,
                        top: top + b.y() as i32 - 1,
                    };
                    Some(open(&app, children.clone(), &monitor, place, done.clone()))
                });
                (button, Some(opener))
            }
            Entry::App(info) => {
                let button = item(info.icon(), &info.display_name(), false);
                let (info, done) = (info.clone(), done.clone());
                button.connect_clicked(move |_| {
                    if let Err(e) = info.launch(&[], None::<&gio::AppLaunchContext>) {
                        eprintln!("winxp-shell: cannot launch {}: {e}", info.name());
                    }
                    done();
                });
                (button, None)
            }
        };
        if let Some(opener) = &opener {
            let (cascade, opener) = (cascade.clone(), opener.clone());
            button.connect_clicked(move |b| cascade.activate(b.upcast_ref(), Some(&opener)));
        }
        let motion = gtk::EventControllerMotion::new();
        let cascade = cascade.clone();
        let weak_button = button.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(b) = weak_button.upgrade() {
                cascade.hover(b.upcast_ref(), opener.clone());
            }
        });
        button.add_controller(motion);
        list.append(&button);
    }

    // TODO: XP splits a menu taller than the screen into columns; this one runs off the bottom.
    let geometry = monitor.geometry();
    window.set_child(Some(&list));

    // Place it by its natural size, kept on screen as XP does (it may cover the taskbar).
    let (_, width, _, _) = window.measure(gtk::Orientation::Horizontal, -1);
    let (_, height, _, _) = window.measure(gtk::Orientation::Vertical, width);
    let (width, height) = (width - SHADOW, height.min(geometry.height()) - SHADOW);
    let (left, top) = match place {
        Place::Above { left, bottom } => (left, bottom - height),
        Place::Beside { left, top } => (left, top),
    };
    let left = left.clamp(0, (geometry.width() - width).max(0));
    let top = top.clamp(0, (geometry.height() - height).max(0));
    window.set_margin(Edge::Left, left);
    window.set_margin(Edge::Top, top);
    window.present();

    Rc::new(Menu { window, cascade })
}
