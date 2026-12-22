//! The All Programs menu and its cascading folders, and My Recent Documents:
//! [StartMenu::Toolbar] in luna.msstyles.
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

use crate::columns::Columns;
use crate::luna;
use crate::stretched::Stretched;
use crate::truncated::Truncated;

/// XP's default MenuShowDelay: how long the pointer rests on an item before its submenu opens
/// or the open one closes.
pub const SHOW_DELAY: Duration = Duration::from_millis(400);

/// Room for the drop shadow, right and below; see style.css.
const SHADOW: i32 = 5;

/// The width of the blue stripe down a menu's left edge; see style.css.
const STRIPE: i32 = 6;

pub enum Entry {
    Folder(String, Rc<[Entry]>),
    App(gio_unix::DesktopAppInfo),
    /// A recent document, in My Recent Documents.
    Document(crate::recent::Document),
    /// My Recent Documents' only item when there are none, which does nothing.
    Empty,
}

/// My Recent Documents' widest text. As measured in XP, its menu is the text's width and 48px
/// wide, up to 296px; the items run 10px under its right edge, and their text is ended with
/// "..." to fit them, then cut at the frame.
const DOCUMENT_TEXT: i32 = 248;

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

/// Where a menu goes, in the monitor's coordinates: above a point (All Programs), or beside
/// the column of its parent's item, its first item level with `top`.
pub enum Place {
    Above {
        left: i32,
        bottom: i32,
    },
    Beside {
        parent_left: i32,
        parent_right: i32,
        top: i32,
    },
}

impl Place {
    /// Where XP puts a menu of this size, as measured on its screen. Its bottom stays a pixel
    /// above the screen's. One too tall to go above its point goes at the bottom; one too wide
    /// for the right of its parent goes to its left. All Programs may run off the right edge.
    fn resolve(self, width: i32, height: i32, screen: &gdk::Rectangle) -> (i32, i32) {
        let lowest = screen.height() - 1 - height;
        let (left, top) = match self {
            Place::Above { left, bottom } => {
                let top = bottom - height;
                (left, if top < 0 { lowest } else { top })
            }
            Place::Beside {
                parent_left,
                parent_right,
                top,
            } => {
                let left = if parent_right + width > screen.width() {
                    parent_left - width
                } else {
                    parent_right
                };
                (left.max(0), top.min(lowest))
            }
        };
        (left, top.max(0))
    }
}

/// One open menu.
pub struct Menu {
    window: gtk::Window,
    cascade: Rc<Cascade>,
    items: Rc<Selection>,
    openers: Vec<Option<Opener>>,
}

impl Menu {
    fn close(&self) {
        self.cascade.close();
        self.window.destroy();
    }

    /// Open the selected folder now and select its first item, as Right and Enter do.
    fn enter_folder(&self) -> bool {
        let Some(i) = self.items.selected() else {
            return false;
        };
        let Some(opener) = &self.openers[i] else {
            return false;
        };
        self.cascade
            .activate(&self.items.widgets()[i], Some(opener));
        if let Some(child) = self.cascade.child() {
            child.items.select(Some(0));
        }
        true
    }

    /// Handle a key for this menu, the active one; `parent` is the cascade it opened from.
    fn key(&self, parent: &Cascade, key: gdk::Key) -> bool {
        use gdk::Key;
        match key {
            Key::Up | Key::KP_Up | Key::Down | Key::KP_Down => {
                self.cascade.close();
                self.items.step(matches!(key, Key::Down | Key::KP_Down));
            }
            Key::Right | Key::KP_Right => {
                self.enter_folder();
            }
            Key::Left | Key::KP_Left | Key::Escape => parent.close_child(),
            Key::Return | Key::KP_Enter | Key::space => {
                if !self.enter_folder()
                    && let Some(i) = self.items.selected()
                {
                    self.items.activate(i);
                }
            }
            _ => {
                let Some(c) = key.to_unicode().filter(|c| c.is_alphanumeric()) else {
                    return false;
                };
                if let Some(i) = self.items.mnemonic(c)
                    && !self.enter_folder()
                {
                    self.items.activate(i);
                }
            }
        }
        true
    }
}

pub type Opener = Rc<dyn Fn() -> Option<Rc<Menu>>>;

/// The hot item of a menu, which the pointer and the keyboard both move, as in XP. Items show
/// it with the `selected` CSS class.
#[derive(Default)]
pub struct Selection {
    items: RefCell<Vec<(gtk::Widget, Option<char>)>>,
    current: RefCell<Option<usize>>,
}

impl Selection {
    /// An item's mnemonic: the letter after `_` in its label, or its first.
    fn key(label: &str) -> Option<char> {
        let (text, mnemonic) = crate::popup_menu::parse_label(label);
        text[mnemonic.map_or(0, |(start, _)| start)..]
            .chars()
            .next()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
    }

    /// Add an item. Hidden items are passed over.
    pub fn add(self: &Rc<Self>, widget: &impl IsA<gtk::Widget>, label: &str) -> usize {
        let index = self.items.borrow().len();
        self.items
            .borrow_mut()
            .push((widget.clone().upcast(), Self::key(label)));

        // Entering an item makes it hot; leaving for no item clears it, unless its
        // submenu is open.
        let motion = gtk::EventControllerMotion::new();
        let me = Rc::downgrade(self);
        motion.connect_enter(move |_, _, _| {
            if let Some(me) = me.upgrade() {
                me.select(Some(index));
            }
        });
        let me = Rc::downgrade(self);
        motion.connect_leave(move |c| {
            if let Some(me) = me.upgrade()
                && *me.current.borrow() == Some(index)
                && !c.widget().is_some_and(|w| w.has_css_class("open"))
            {
                me.select(None);
            }
        });
        widget.add_controller(motion);
        index
    }

    /// Give item `i` a new label, for its mnemonic.
    pub fn relabel(&self, i: usize, label: &str) {
        if let Some(item) = self.items.borrow_mut().get_mut(i) {
            item.1 = Self::key(label);
        }
    }

    pub fn widgets(&self) -> Vec<gtk::Widget> {
        self.items.borrow().iter().map(|(w, _)| w.clone()).collect()
    }

    pub fn selected(&self) -> Option<usize> {
        *self.current.borrow()
    }

    pub fn select(&self, index: Option<usize>) {
        let items = self.items.borrow();
        if let Some(old) = self.current.replace(index)
            && let Some((w, _)) = items.get(old)
        {
            w.remove_css_class("selected");
        }
        if let Some((w, _)) = index.and_then(|i| items.get(i)) {
            w.add_css_class("selected");
        }
    }

    /// Move down (or up) one shown item, wrapping; from no item, to the first (or the last).
    pub fn step(&self, down: bool) {
        let shown: Vec<bool> = self
            .items
            .borrow()
            .iter()
            .map(|(w, _)| w.is_visible())
            .collect();
        let n = shown.len();
        if n == 0 {
            return;
        }
        let start = match (self.selected(), down) {
            (None, true) => n - 1,
            (None, false) => 0,
            (Some(i), _) => i,
        };
        let next = (1..=n)
            .map(|k| {
                if down {
                    (start + k) % n
                } else {
                    (start + n * k - k) % n
                }
            })
            .find(|&i| shown[i]);
        if next.is_some() {
            self.select(next);
        }
    }

    /// Select the next item after the current one whose mnemonic is `c`. Returns it when it
    /// is the only such item, to be activated, as XP does.
    pub fn mnemonic(&self, c: char) -> Option<usize> {
        let c = c.to_lowercase().next().unwrap_or(c);
        let matches: Vec<usize> = self
            .items
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, (w, key))| *key == Some(c) && w.is_visible())
            .map(|(i, _)| i)
            .collect();
        let start = self.selected().map_or(0, |i| i + 1);
        let next = matches
            .iter()
            .find(|&&i| i >= start)
            .or(matches.first())
            .copied()?;
        self.select(Some(next));
        (matches.len() == 1).then_some(next)
    }

    /// Click item `i`.
    pub fn activate(&self, i: usize) {
        let widget = self.items.borrow().get(i).map(|(w, _)| w.clone());
        if let Some(button) = widget.and_downcast::<gtk::Button>() {
            button.emit_clicked();
        }
    }
}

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

    pub fn child(&self) -> Option<Rc<Menu>> {
        self.child.borrow().clone()
    }

    /// Open `item`'s submenu now and select its first item, as the keyboard does.
    pub fn enter(&self, item: &gtk::Widget, open: &Opener) {
        self.activate(item, Some(open));
        if let Some(child) = self.child() {
            child.items.select(Some(0));
        }
    }

    pub fn close(&self) {
        self.cancel();
        self.close_child();
    }

    /// Pass a key to the deepest open menu that has a hot item: the one the keyboard is in.
    /// Returns false when that is none of them, for the Start menu to handle.
    pub fn key(&self, key: gdk::Key) -> bool {
        let Some(child) = self.child() else {
            return false;
        };
        if child.cascade.key(key) {
            return true;
        }
        child.items.selected().is_some() && child.key(self, key)
    }

    fn cancel(&self) {
        if let Some((_, id)) = self.pending.take() {
            id.remove();
        }
    }

    pub fn close_child(&self) {
        self.cancel();
        if let Some(menu) = self.child.take() {
            menu.close();
        }
        if let Some(item) = self.open_item.take() {
            item.remove_css_class("open");
        }
    }
}

/// XP's submenu arrow: a 4×7 triangle in the text color.
pub fn arrow(folder: bool) -> gtk::Widget {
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

/// An item of My Recent Documents, as [item] without the room for an arrow.
fn document_item(icon: Option<gio::Icon>, text: &str) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let image = match icon {
        Some(icon) => gtk::Image::from_gicon(&icon),
        None => gtk::Image::new(),
    };
    image.set_pixel_size(16);
    image.add_css_class("icon");
    row.append(&image);
    let label = Truncated::new();
    label.set_text(text);
    label.set_hexpand(true);
    label.set_valign(gtk::Align::Center);
    label.set_max_width(DOCUMENT_TEXT);
    // Fitted to the item's text box, 20px past the label (its 13px margin, the 10px under
    // the frame, less 3), and cut at the frame, 12px past it.
    label.set_overhang(20);
    label.set_clip(12);
    row.append(&label);
    gtk::Button::builder()
        .child(&row)
        .focusable(false)
        .css_classes(["item", "document"])
        .build()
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
        .focusable(false)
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
    let items = Rc::new(Selection::default());
    let mut openers = Vec::new();
    let geometry = monitor.geometry();
    // As measured on XP's 600px screen, 25 items fit in a column and 26 don't.
    let list = Columns::new(geometry.height() - 3);

    // Weak, so that the items' handlers don't keep their own window alive.
    let weak_window = window.downgrade();
    for entry in entries.iter() {
        let (button, opener, label): (gtk::Button, Option<Opener>, String) = match entry {
            Entry::Folder(name, children) => {
                // XP's icon for a folder of programs, where there is one.
                let icon = gio::ThemedIcon::from_names(&["winxp-program-group", "folder"]);
                let button = item(Some(icon.upcast()), name, true);
                let (app, monitor, done) = (app.clone(), monitor.clone(), done.clone());
                let (children, weak_button, weak_window) =
                    (children.clone(), button.downgrade(), weak_window.clone());
                let opener: Opener = Rc::new(move || {
                    let (button, window) = (weak_button.upgrade()?, weak_window.upgrade()?);
                    // Beside the folder's column, its first item level with the folder.
                    let b = button.compute_bounds(&window)?;
                    let (left, top) = (window.margin(Edge::Left), window.margin(Edge::Top));
                    let place = Place::Beside {
                        parent_left: left + b.x() as i32 - STRIPE,
                        parent_right: left + (b.x() + b.width()) as i32,
                        top: top + b.y() as i32,
                    };
                    Some(open(&app, children.clone(), &monitor, place, done.clone()))
                });
                (button, Some(opener), name.clone())
            }
            Entry::App(info) => {
                let name = info.display_name().to_string();
                let button = item(info.icon(), &name, false);
                let (info, done) = (info.clone(), done.clone());
                button.connect_clicked(move |_| {
                    crate::usage::launch(&info);
                    done();
                });
                (button, None, name)
            }
            Entry::Document(document) => {
                let button = document_item(Some(document.icon.clone()), &document.name);
                let (uri, done) = (document.uri.clone(), done.clone());
                button.connect_clicked(move |_| {
                    crate::launch_uri(&uri);
                    done();
                });
                (button, None, document.name.clone())
            }
            Entry::Empty => (document_item(None, "(Empty)"), None, String::new()),
        };
        // Names here have no mnemonics: a letter picks the items it starts.
        items.add(&button, &label.replace('_', ""));
        openers.push(opener.clone());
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

    let flyout = gtk::Box::builder().css_classes(["flyout"]).build();
    // With the Luna bitmap, the frame is it stretched within its SizingMargins (6, 5, 3, 4) by
    // pixel centres, as XP stretches it: the fade at the ends of its top and bottom lines grows
    // with the menu's width. The items cover it, the first and last its lines.
    match luna::start_group() {
        Some(texture) => {
            let frame = Stretched::new(texture);
            frame.set_slices(6, 5);
            frame.set_row_slices(3, 4);
            list.set_margin_start(STRIPE);
            let overlay = gtk::Overlay::builder().child(&frame).build();
            overlay.add_overlay(&list);
            overlay.set_measure_overlay(&list, true);
            flyout.add_css_class("luna");
            flyout.append(&overlay);
        }
        None => flyout.append(&list),
    }
    window.set_child(Some(&flyout));

    // Place it by its natural size, kept on screen as XP does (it may cover the taskbar).
    let (_, width, _, _) = window.measure(gtk::Orientation::Horizontal, -1);
    let (_, height, _, _) = window.measure(gtk::Orientation::Vertical, width);
    let (left, top) = place.resolve(width - SHADOW, height - SHADOW, &geometry);
    window.set_margin(Edge::Left, left);
    window.set_margin(Edge::Top, top);
    window.present();

    Rc::new(Menu {
        window,
        cascade,
        items,
        openers,
    })
}
