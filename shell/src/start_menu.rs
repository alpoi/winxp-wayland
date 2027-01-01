//! The two-column Start menu: pinned and recent programs on the left, places on the right.
//! Layout follows luna.msstyles' [StartPanel*] sections; see style.css and luna.rs.
//!
//! The pointer and the keyboard move one hot item, as in XP. Up and Down step through every
//! item in order (programs, All Programs, places, Log Off, Turn Off), wrapping; Left and Right
//! cross to the other column's nearest item; a letter picks the next item it starts, or the
//! item it underlines.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gio_unix::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::all_programs::{self, Cascade, Entry as MenuEntry, Opener, Place, Selection};
use crate::effects;
use crate::own_icons;
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS};
use crate::popup_menu::{self, Entry as MenuItem, Item as Choice};
use crate::{
    desktop, dialogs, file_clipboard, home_uri, launch_uri, message_box, pins, recent, spawn,
    taskbar, tray, usage,
};

/// How many most-used programs XP lists by default.
const MOST_USED: usize = 6;
/// Rows for them and the pinned programs, more than fit a screen 2160px high.
const ROWS: usize = 50;
/// How high the menu is but for those rows, and each of them.
const AROUND_ROWS: i32 = 238;
const ROW: i32 = 40;
/// How high the user's pane and the log-off bar are together.
const AROUND_COLUMNS: i32 = 104;

#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Programs,
    Places,
    LogOff,
}

/// A Start menu entry before it joins the menu: its widget, its label (with `_` before a
/// mnemonic) and its pane.
type Entry = (gtk::Button, String, Pane);

#[derive(Clone, Copy)]
enum Submenu {
    AllPrograms,
    RecentDocuments,
}

pub struct StartMenu {
    window: gtk::ApplicationWindow,
    items: Rc<Selection>,
    slots: Vec<Slot>,
    /// Both columns, as high as each other.
    columns: gtk::Box,
    /// What's between the pinned programs and the most used.
    separator: gtk::Widget,
    /// Internet's and E-mail's command lines.
    pinned: Vec<PathBuf>,
    /// The places named as their desktop icons, by the icons' keys.
    named: [(gtk::Button, &'static str); 2],
}

/// A row for a pinned program or one of the most used, refilled each time the menu opens and
/// hidden when empty.
struct Slot {
    button: gtk::Button,
    image: gtk::Image,
    label: gtk::Label,
    app: Rc<RefCell<Option<gio_unix::DesktopAppInfo>>>,
}

impl Slot {
    fn new() -> Self {
        let image = gtk::Image::builder()
            .pixel_size(32)
            .css_classes(["icon"])
            .build();
        // Wrapped to two lines at the column's width, as XP does; the tiny natural width keeps
        // long names from widening the menu.
        let label = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .lines(2)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(1)
            .build();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.append(&image);
        row.append(&label);
        let app = Rc::new(RefCell::new(None::<gio_unix::DesktopAppInfo>));
        let button = button(&row, {
            let app = app.clone();
            move |_| {
                if let Some(app) = app.borrow().as_ref() {
                    usage::launch(None, app);
                }
            }
        });
        button.set_visible(false);
        Self {
            button,
            image,
            label,
            app,
        }
    }

    fn fill(&self, app: Option<gio_unix::DesktopAppInfo>, pinned: bool) {
        self.button.set_visible(app.is_some());
        if pinned {
            self.label.add_css_class("bold");
        } else {
            self.label.remove_css_class("bold");
        }
        if let Some(app) = &app {
            self.label.set_label(&app.display_name());
            match app.icon() {
                Some(icon) => self.image.set_from_gicon(&icon),
                None => self.image.clear(),
            }
        }
        self.app.replace(app);
    }
}

/// The Start menu's own keyboard handling, below any open All Programs menu.
struct Keys {
    window: glib::WeakRef<gtk::ApplicationWindow>,
    items: Rc<Selection>,
    panes: Vec<Pane>,
    cascade: Rc<Cascade>,
    /// The items with a submenu, and what opens it.
    submenus: Vec<(gtk::Button, Opener)>,
}

impl Keys {
    fn submenu(&self, i: usize) -> Option<&(gtk::Button, Opener)> {
        let widget = &self.items.widgets()[i];
        self.submenus.iter().find(|(b, _)| b == widget)
    }

    fn activate(&self, i: usize) {
        if let Some((button, opener)) = self.submenu(i) {
            self.cascade.enter(button.upcast_ref(), opener);
        } else {
            self.items.activate(i);
        }
    }

    /// Select the item of the other column nearest the current one; in the log-off bar, the
    /// other button.
    fn cross(&self, right: bool) {
        let widgets = self.items.widgets();
        let Some(i) = self.items.selected() else {
            let pane = if right { Pane::Places } else { Pane::Programs };
            self.items
                .select(self.panes.iter().position(|p| *p == pane));
            return;
        };
        let target = match self.panes[i] {
            Pane::Programs => Pane::Places,
            Pane::Places => Pane::Programs,
            Pane::LogOff => Pane::LogOff,
        };
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let middle = |w: &gtk::Widget| {
            w.compute_bounds(&window)
                .map_or(0.0, |b| b.y() + b.height() / 2.0)
        };
        let y = middle(&widgets[i]);
        let nearest = (0..widgets.len())
            .filter(|&j| self.panes[j] == target && j != i && widgets[j].is_visible())
            .min_by(|&a, &b| {
                (middle(&widgets[a]) - y)
                    .abs()
                    .total_cmp(&(middle(&widgets[b]) - y).abs())
            });
        if nearest.is_some() {
            self.items.select(nearest);
        }
    }

    fn key(&self, key: gdk::Key) -> bool {
        use gdk::Key;
        if self.cascade.key(key) {
            return true;
        }
        let selected = self.items.selected();
        match key {
            Key::Escape => {
                if self.cascade.child().is_some() {
                    self.cascade.close();
                } else if let Some(w) = self.window.upgrade() {
                    w.set_visible(false);
                }
            }
            Key::Up | Key::KP_Up | Key::Down | Key::KP_Down => {
                self.cascade.close();
                self.items.step(matches!(key, Key::Down | Key::KP_Down));
            }
            Key::Right | Key::KP_Right
                if let Some((button, opener)) = selected.and_then(|i| self.submenu(i)) =>
            {
                self.cascade.enter(button.upcast_ref(), opener);
            }
            Key::Left | Key::KP_Left | Key::Right | Key::KP_Right => {
                self.cascade.close();
                self.cross(matches!(key, Key::Right | Key::KP_Right));
            }
            Key::Return | Key::KP_Enter | Key::space => {
                if let Some(i) = selected {
                    self.activate(i);
                }
            }
            _ => {
                let Some(c) = key.to_unicode().filter(|c| c.is_alphanumeric()) else {
                    return false;
                };
                self.cascade.close();
                if let Some(i) = self.items.mnemonic(c) {
                    self.activate(i);
                }
            }
        }
        true
    }
}

impl StartMenu {
    pub fn new(app: &gtk::Application) -> Self {
        let window = gtk::ApplicationWindow::new(app);
        window.add_css_class("start-window");
        window.init_layer_shell();
        window.set_namespace(Some("winxp-start-menu"));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        window.set_hide_on_close(true);

        let mut entries = Vec::new();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("start-menu");
        root.set_hexpand(true);
        root.append(&user_pane());
        let columns = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let Programs {
            column,
            more,
            slots,
            separator,
            pinned,
        } = programs_column(&mut entries);
        columns.append(&column);
        let (places, recent, named) = places_column(app, &mut entries);
        columns.append(&places);
        root.append(&columns);
        root.append(&log_off_pane(app, &mut entries));
        // The items' own menus open from what's around it, or they'd look as its items do.
        let around = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        around.append(&root);
        window.set_child(Some(&around));

        let items = Rc::new(Selection::default());
        let mut panes = Vec::new();
        for (button, label, pane) in &entries {
            items.add(button, label);
            panes.push(*pane);
        }
        let (cascade, submenus) = submenus(
            app,
            &window,
            &root,
            [
                (more, Submenu::AllPrograms),
                (recent, Submenu::RecentDocuments),
            ],
        );

        let keys = Keys {
            window: window.downgrade(),
            items: items.clone(),
            panes,
            cascade,
            submenus,
        };
        let controller = gtk::EventControllerKey::new();
        controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        controller.connect_key_pressed(move |_, key, _, _| {
            if keys.key(key) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(controller);

        // Tells the item's own menus' Esc from a click.
        message_box::follow_input(&window);
        // Close when focus moves elsewhere, as XP's menu does, but to an item's own menu.
        let asking = Rc::new(Cell::new(false));
        for (button, key) in &named {
            connect_place_menu(&window, &items, button, key, &asking);
        }
        window.connect_is_active_notify(move |w| {
            if !w.is_active() && !asking.get() {
                w.set_visible(false);
            }
        });

        Self {
            window,
            items,
            slots,
            columns,
            separator,
            pinned,
            named,
        }
    }

    /// Refill the programs from what's pinned and what the user has started, and name My Documents
    /// and My Computer as the desktop does. As in XP, the menu grows with its programs up to the
    /// top of the screen, which it then fills, and the last of them are left out.
    fn refresh(&self) {
        let mut apps = pins::programs();
        let known = |app: &gio_unix::DesktopAppInfo| app.commandline();
        let pinned: Vec<PathBuf> = (self.pinned.iter().cloned())
            .chain(apps.iter().filter_map(known))
            .collect();
        let pins = apps.len();
        apps.extend(usage::most_used(MOST_USED, &pinned));
        let (_, height) = message_box::work_area();
        let room = ((height - AROUND_ROWS) / ROW).clamp(0, ROWS as i32) as usize;
        let full = apps.len() > room;
        apps.truncate(room);
        self.columns
            .set_size_request(-1, if full { height - AROUND_COLUMNS } else { -1 });
        let above = match pins.min(ROWS) {
            0 => self.slots[0].button.prev_sibling(),
            n => Some(self.slots[n - 1].button.clone().upcast()),
        };
        if let Some(list) = self.separator.parent().and_downcast::<gtk::Box>()
            && above.as_ref() != Some(&self.separator)
        {
            list.reorder_child_after(&self.separator, above.as_ref());
        }
        self.separator.set_visible(apps.len() > pins);
        let mut apps = apps.into_iter().enumerate();
        let widgets = self.items.widgets();
        for slot in &self.slots {
            let (i, app) = apps.next().unzip();
            let pinned = i.is_some_and(|i| i < pins);
            if let Some(app) = &app
                && let Some(i) = widgets.iter().position(|w| w == &slot.button)
            {
                self.items.relabel(i, &app.display_name());
            }
            slot.fill(app, pinned);
        }
        for (button, key) in &self.named {
            let name = own_names::name(key);
            if let Some(i) = widgets.iter().position(|w| w == button) {
                self.items.relabel(i, &name.replace('_', "__"));
            }
            if let Some(label) = item_label(button) {
                label.set_text(&name);
            }
            let icon = match *key {
                MY_DOCUMENTS => "folder-documents",
                _ => "computer",
            };
            if let Some(image) = item_image(button) {
                image.set_from_gicon(&own_icons::icon(icon));
            }
        }
    }

    /// Open or close the menu. Opened from the keyboard, it underlines its mnemonics, as XP
    /// does; either way it opens with no item selected.
    pub fn toggle(&self, keyboard: bool) {
        if self.window.is_visible() {
            self.window.set_visible(false);
            return;
        }
        self.items.select(None);
        self.refresh();
        (self.window).set_mnemonics_visible(keyboard || !effects::set().hide_keys);
        self.window.set_visible(true);
    }

    pub fn close(&self) {
        self.window.set_visible(false);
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

/// The user's picture: `~/.face`, or else one of XP's account pictures if extracted, the same
/// one each time for a given user, as XP picks one when it creates an account.
fn user_picture() -> Option<PathBuf> {
    let face = glib::home_dir().join(".face");
    if face.is_file() {
        return Some(face);
    }
    let dir = std::iter::once(glib::user_data_dir())
        .chain(glib::system_data_dirs())
        .map(|d| d.join("winxp/user-pictures"))
        .find(|d| d.is_dir())?;
    let mut pictures: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    pictures.sort();
    // FNV-1a, which unlike std's hasher stays the same between builds.
    let hash = glib::user_name()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
    let len = u64::try_from(pictures.len()).ok().filter(|&n| n > 0)?;
    pictures.into_iter().nth(usize::try_from(hash % len).ok()?)
}

/// [StartPanel.UserPane]: the user's picture in its tile, then their name.
fn user_pane() -> gtk::Widget {
    let pane = gtk::Box::builder().css_classes(["user"]).build();
    let tile = gtk::Box::builder().css_classes(["user-tile"]).build();
    if let Some(face) = user_picture() {
        // An Image, not a Picture: a Picture's height follows the width it is offered.
        let picture = gtk::Image::from_file(face);
        picture.set_pixel_size(48);
        tile.append(&picture);
    }
    pane.append(&tile);
    pane.append(&gtk::Label::new(Some(&user_name())));
    pane.upcast()
}

/// A Start menu item: a button that hides the menu, then runs `action`, which learns whether it
/// was chosen from the keyboard, as the menu then shows its mnemonics: a dialog it opens shows
/// its own.
fn button(child: &impl IsA<gtk::Widget>, action: impl Fn(bool) + 'static) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(child)
        .focusable(false)
        .css_classes(["item"])
        .build();
    button.connect_clicked(move |b| {
        let mut keyboard = false;
        if let Some(window) = b.root().and_downcast::<gtk::Window>() {
            keyboard = window.is_mnemonics_visible();
            window.set_visible(false);
        }
        action(keyboard);
    });
    button
}

/// An entry. `label` may underline a mnemonic with `_`; `detail` is the gray second line that
/// pinned programs have; `bold` is for the first places, as XP has them.
fn item(
    icon: &gio::Icon,
    icon_size: i32,
    label: &str,
    detail: Option<&str>,
    bold: bool,
    action: impl Fn(bool) + 'static,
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
    let name = gtk::Label::builder()
        .label(label)
        .use_underline(true)
        .xalign(0.0)
        .build();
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
    button(&row, action)
}

/// The label of a button `item` made.
fn item_label(button: &gtk::Button) -> Option<gtk::Label> {
    button.child()?.last_child()?.first_child().and_downcast()
}

fn item_image(button: &gtk::Button) -> Option<gtk::Image> {
    button.child()?.first_child().and_downcast()
}

/// A pinned program: the user's default handler for `scheme`, as XP pins the default browser
/// and e-mail program. Returns it with its command line.
fn pinned(scheme: &str, label: &str, icon: &str) -> (gtk::Button, Option<PathBuf>) {
    let info = gio::AppInfo::default_for_uri_scheme(scheme);
    let command = info.as_ref().and_then(|i| i.commandline());
    let detail = info.as_ref().map(|i| i.display_name().to_string());
    let icon = info
        .as_ref()
        .and_then(|i| i.icon())
        .unwrap_or_else(|| themed(icon));
    let button = item(&icon, 32, label, detail.as_deref(), true, move |_| {
        if let Some(info) = &info {
            usage::launch(None, info);
        }
    });
    (button, command)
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

/// What a Start menu item's submenu holds, and where it goes: All Programs above its item,
/// My Recent Documents beside its own.
fn submenu_opener(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    button: &gtk::Button,
    kind: Submenu,
) -> Opener {
    let done: Rc<dyn Fn()> = {
        let window = window.downgrade();
        Rc::new(move || {
            if let Some(w) = window.upgrade() {
                w.set_visible(false);
            }
        })
    };
    let (app, window, button) = (app.clone(), window.downgrade(), button.downgrade());
    Rc::new(move || {
        let (window, button) = (window.upgrade()?, button.upgrade()?);
        let surface = window.surface()?;
        let monitor = gdk::Display::default()?.monitor_at_surface(&surface)?;
        let b = button.compute_bounds(&window)?;
        // The window sits on the taskbar, at the left edge.
        let window_top = monitor.geometry().height() - taskbar::HEIGHT - window.height();
        let (place, entries) = match kind {
            // As measured in XP, the menu starts 145px into All Programs, its bottom level
            // with the bottom of the highlight ([StartPanel.MorePrograms] ContentMargins: 6
            // below).
            Submenu::AllPrograms => (
                Place::Above {
                    left: b.x() as i32 + 145,
                    bottom: window_top + (b.y() + b.height()) as i32 - 6,
                },
                all_programs::entries(),
            ),
            // At the item's right edge, level with its top.
            Submenu::RecentDocuments => {
                let documents: Rc<[MenuEntry]> = recent::documents()
                    .into_iter()
                    .map(MenuEntry::Document)
                    .collect();
                let entries = if documents.is_empty() {
                    Rc::from([MenuEntry::Empty])
                } else {
                    documents
                };
                let place = Place::Beside {
                    parent_left: b.x() as i32,
                    parent_right: (b.x() + b.width()) as i32,
                    top: window_top + b.y() as i32,
                };
                (place, entries)
            }
        };
        Some(all_programs::open(
            &app,
            entries,
            &monitor,
            place,
            done.clone(),
        ))
    })
}

/// Open each item's submenu on hover after XP's delay or on click, and close it with the Start
/// menu or when the pointer rests on another item. Returns the cascade and the items' openers,
/// for the keyboard.
fn submenus(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    root: &gtk::Box,
    items: [(gtk::Button, Submenu); 2],
) -> (Rc<Cascade>, Vec<(gtk::Button, Opener)>) {
    let cascade = Rc::new(Cascade::default());
    let submenus: Vec<(gtk::Button, Opener)> = items
        .into_iter()
        .map(|(button, kind)| {
            let opener = submenu_opener(app, window, &button, kind);
            button.connect_clicked({
                let (cascade, opener) = (cascade.clone(), opener.clone());
                move |b| cascade.activate(b.upcast_ref(), Some(&opener))
            });
            (button, opener)
        })
        .collect();
    // Resting on an item with a submenu opens it; resting anywhere else in the Start menu
    // closes it.
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion({
        let cascade = cascade.clone();
        let root = root.downgrade();
        let submenus: Vec<(glib::WeakRef<gtk::Button>, Opener)> = submenus
            .iter()
            .map(|(b, o)| (b.downgrade(), o.clone()))
            .collect();
        move |_, x, y| {
            let Some(root) = root.upgrade() else {
                return;
            };
            let point = gtk::graphene::Point::new(x as f32, y as f32);
            let under = submenus.iter().find_map(|(button, opener)| {
                let button = button.upgrade()?;
                let bounds = button.compute_bounds(&root)?;
                bounds
                    .contains_point(&point)
                    .then(|| (button, opener.clone()))
            });
            match under {
                Some((button, opener)) => cascade.hover(button.upcast_ref(), Some(opener)),
                None => cascade.hover(root.upcast_ref(), None),
            }
        }
    });
    root.add_controller(motion);
    window.connect_visible_notify({
        let cascade = cascade.clone();
        move |w| {
            if !w.is_visible() {
                cascade.close();
            }
        }
    });
    (cascade, submenus)
}

struct Programs {
    column: gtk::Box,
    /// All Programs.
    more: gtk::Button,
    slots: Vec<Slot>,
    separator: gtk::Widget,
    pinned: Vec<PathBuf>,
}

/// [StartPanel.ProgList] and [StartPanel.MorePrograms].
fn programs_column(entries: &mut Vec<Entry>) -> Programs {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["programs"])
        .build();
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .css_classes(["list"])
        .build();
    let mut commands = Vec::new();
    for (scheme, label, icon) in [
        ("https", "Internet", "web-browser"),
        ("mailto", "E-mail", "internet-mail"),
    ] {
        let (button, command) = pinned(scheme, label, icon);
        list.append(&button);
        entries.push((button, label.into(), Pane::Programs));
        commands.extend(command);
    }
    let below_pinned = separator();
    list.append(&below_pinned);
    let slots: Vec<Slot> = (0..ROWS).map(|_| Slot::new()).collect();
    for slot in &slots {
        list.append(&slot.button);
        entries.push((slot.button.clone(), String::new(), Pane::Programs));
    }
    list.append(&gtk::Box::builder().vexpand(true).build());
    list.append(&separator());
    column.append(&list);

    let label = "All _Programs";
    let more = gtk::Button::builder()
        .focusable(false)
        .css_classes(["more"])
        .build();
    let row = gtk::Box::builder().halign(gtk::Align::Center).build();
    row.append(
        &gtk::Label::builder()
            .label(label)
            .use_underline(true)
            .build(),
    );
    row.append(&gtk::Box::builder().css_classes(["arrow"]).build());
    more.set_child(Some(&row));
    column.append(&more);
    entries.push((more.clone(), label.into(), Pane::Programs));
    Programs {
        column,
        more,
        slots,
        separator: below_pinned,
        pinned: commands,
    }
}

fn special_dir_uri(dir: glib::UserDirectory) -> String {
    glib::user_special_dir(dir)
        .map(|p| gio::File::for_path(p).uri().to_string())
        .unwrap_or_else(home_uri)
}

/// [StartPanel.PlacesList]. Returns the column and My Recent Documents.
fn places_column(
    app: &gtk::Application,
    entries: &mut Vec<Entry>,
) -> (gtk::Widget, gtk::Button, [(gtk::Button, &'static str); 2]) {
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
    let mut add = |button: gtk::Button, label: &str| {
        list.append(&button);
        entries.push((button, label.into(), Pane::Places));
    };
    let label = "My Documents";
    let uri = special_dir_uri(glib::UserDirectory::Documents);
    let documents = item(
        &own_icons::icon("folder-documents"),
        24,
        label,
        None,
        true,
        move |_| launch_uri(&uri),
    );
    add(documents.clone(), label);
    let recent = recent_item();
    add(recent.clone(), "My Recent Documents");
    let places = [
        (
            "My Pictures",
            "folder-pictures",
            glib::UserDirectory::Pictures,
        ),
        ("My Music", "folder-music", glib::UserDirectory::Music),
    ];
    for (label, icon, dir) in places {
        let uri = special_dir_uri(dir);
        let button = item(&themed(icon), 24, label, None, true, move |_| {
            launch_uri(&uri)
        });
        add(button, label);
    }
    let label = "My Computer";
    let computer = item(&own_icons::icon("computer"), 24, label, None, true, |_| {
        launch_uri("file:///")
    });
    add(computer.clone(), label);
    list.append(&separator());
    let label = "_Control Panel";
    add(
        item(
            &themed("preferences-system"),
            24,
            label,
            None,
            false,
            |_| log!("Control Panel TODO"),
        ),
        label,
    );
    list.append(&separator());
    let a = app.clone();
    let label = "_Run...";
    add(
        item(
            &themed("system-run"),
            24,
            label,
            None,
            false,
            move |keyboard| dialogs::run_dialog(&a, keyboard),
        ),
        label,
    );
    let named = [(documents, MY_DOCUMENTS), (computer, MY_COMPUTER)];
    (column.upcast(), recent, named)
}

/// A right-click on My Documents or My Computer opens its menu, XP's items (`xp.sh probe items`).
/// The item stays hot meanwhile, and the Start menu open afterwards, unless something was opened.
/// `asking` is whether such a menu is open, which has the keyboard.
/// Rename, which edits the name in place, is still to come.
fn connect_place_menu(
    window: &gtk::ApplicationWindow,
    items: &Rc<Selection>,
    button: &gtk::Button,
    key: &'static str,
    asking: &Rc<Cell<bool>>,
) {
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .build();
    let (window, items, asking) = (window.downgrade(), items.clone(), asking.clone());
    click.connect_released(move |gesture, _, x, y| {
        let (Some(window), Some(button)) = (window.upgrade(), gesture.widget()) else {
            return;
        };
        let Some(around) = window.child() else {
            return;
        };
        let at = graphene::Point::new(x as f32, y as f32);
        let Some(at) = button.compute_point(&around, &at) else {
            return;
        };
        // The window sits on the taskbar.
        let (left, top) = tray::screen_origin(&around);
        let origin = (left, top - taskbar::HEIGHT);
        // Kept hot, as an item whose submenu is open.
        button.add_css_class("open");
        asking.set(true);
        let chosen = Rc::new(Cell::new(false));
        let menu = popup_menu::popup_at(
            &around,
            origin,
            at.x().into(),
            at.y().into(),
            place_menu(&window, key, &chosen),
            window.is_mnemonics_visible(),
        );
        let (button, items) = (button.downgrade(), Rc::downgrade(&items));
        let (window, asking) = (window.downgrade(), asking.clone());
        menu.connect_closed(move |_| {
            asking.set(false);
            // The keyboard and the pointer come back, unless they went elsewhere: a click beside
            // both menus closes both.
            let (window, chosen) = (window.clone(), chosen.clone());
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                let Some(w) = window.upgrade() else {
                    return;
                };
                let inside = w.state_flags().contains(gtk::StateFlags::PRELIGHT);
                let beside = !chosen.get() && !message_box::by_keyboard() && !inside;
                if beside || !w.is_active() {
                    w.set_visible(false);
                }
            });
            let (Some(button), Some(items)) = (button.upgrade(), items.upgrade()) else {
                return;
            };
            button.remove_css_class("open");
            // Where the pointer is now, it tells itself as it moves.
            if !button.state_flags().contains(gtk::StateFlags::PRELIGHT) {
                items.select(None);
            }
        });
    });
    button.add_controller(click);
}

/// The menu's items. Choosing one that leaves the Start menu open says so in `chosen`.
fn place_menu(
    window: &gtk::ApplicationWindow,
    key: &'static str,
    chosen: &Rc<Cell<bool>>,
) -> Vec<MenuItem> {
    let off = |label| MenuItem::Item(Choice::new(label, false, || {}));
    let documents = key == MY_DOCUMENTS;
    let open = || {
        let window = window.downgrade();
        move || {
            if let Some(w) = window.upgrade() {
                w.set_visible(false);
            }
            if documents {
                launch_uri(&desktop::documents_dir().uri());
            } else {
                launch_uri("file:///");
            }
        }
    };
    let mut entries = vec![
        MenuItem::Item(Choice {
            default: true,
            ..Choice::new("_Open", true, open())
        }),
        MenuItem::Item(Choice::new("E_xplore", true, open())),
        off("S_earch..."),
    ];
    if documents {
        let (clipboard, chosen) = (window.clipboard(), chosen.clone());
        entries.extend([
            MenuItem::Separator,
            MenuItem::Item(Choice::new("_Copy", true, move || {
                chosen.set(true);
                file_clipboard::set(&clipboard, &[desktop::documents_dir()], false);
            })),
        ]);
    } else {
        entries.extend([
            off("Mana_ge"),
            MenuItem::Separator,
            off("Map _Network Drive..."),
            off("D_isconnect Network Drive..."),
        ]);
    }
    let (shown, chosen) = (own_names::shown(key), chosen.clone());
    entries.extend([
        MenuItem::Separator,
        MenuItem::Item(Choice {
            checked: shown,
            ..Choice::new("_Show on Desktop", true, move || {
                chosen.set(true);
                desktop::show_own(&[(key, !shown)]);
            })
        }),
        off("Rena_me"),
        MenuItem::Separator,
        off("P_roperties"),
    ]);
    entries
}

/// My Recent Documents: a place with XP's submenu arrow, which opens its submenu rather than
/// closing the menu.
fn recent_item() -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let image = gtk::Image::from_gicon(&themed("document-open-recent"));
    image.set_pixel_size(24);
    image.add_css_class("icon");
    row.append(&image);
    row.append(
        &gtk::Label::builder()
            .label("My Recent Documents")
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["bold"])
            .build(),
    );
    row.append(&all_programs::arrow(true));
    gtk::Button::builder()
        .child(&row)
        .focusable(false)
        .css_classes(["item"])
        .build()
}

/// A [StartPanel.Logoff] button: its icon comes from the theme (see luna.rs), by `kind`.
fn log_off_button(kind: &str, label: &str, action: impl Fn(bool) + 'static) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.append(&gtk::Box::builder().css_classes(["icon", kind]).build());
    row.append(
        &gtk::Label::builder()
            .label(label)
            .use_underline(true)
            .build(),
    );
    button(&row, action)
}

fn log_off_pane(app: &gtk::Application, entries: &mut Vec<Entry>) -> gtk::Widget {
    let pane = gtk::Box::builder().css_classes(["logoff"]).build();
    let buttons = gtk::Box::builder()
        .halign(gtk::Align::End)
        .hexpand(true)
        .build();
    let label = "_Log Off";
    let log_off = log_off_button("log-off", label, |_| spawn("labwc --exit"));
    buttons.append(&log_off);
    entries.push((log_off, label.into(), Pane::LogOff));
    let a = app.clone();
    let label = "T_urn Off Computer";
    let turn_off = log_off_button("turn-off", label, move |_| dialogs::turn_off_dialog(&a));
    buttons.append(&turn_off);
    entries.push((turn_off, label.into(), Pane::LogOff));
    pane.append(&buttons);
    pane.upcast()
}
