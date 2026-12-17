//! The desktop: a transparent surface over the wallpaper, below every window, holding the
//! desktop's icons as XP's does: My Documents, My Computer and the Recycle Bin, then what's in
//! the desktop folder (`~/Desktop`).
//!
//! It takes keyboard focus when clicked, as XP's desktop becomes the foreground window, so a
//! click on the wallpaper deactivates the Start menu and closes it. As in XP, a selected icon
//! shows as selected only while the desktop has the focus.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::fmt::Write;
use std::rc::Rc;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::desktop_icon::{CELL_HEIGHT, CELL_WIDTH, ICON_SIZE, Label, Placed};

struct Item {
    name: String,
    icon: gio::Icon,
    open: Open,
    /// Folders come before files.
    folder: bool,
}

enum Open {
    Uri(String),
    App(gio_unix::DesktopAppInfo),
}

#[derive(Default)]
struct State {
    items: Vec<Item>,
    placed: Vec<Placed>,
    pixbufs: Vec<Option<Pixbuf>>,
    selected: Option<usize>,
    /// The column height, in cells.
    rows: usize,
    _monitors: Vec<gio::FileMonitor>,
}

/// The desktop's drawing area and its icons.
type Desktop = (glib::WeakRef<gtk::DrawingArea>, Rc<RefCell<State>>);

thread_local! {
    /// For `winxp-shell --tree`.
    static DESKTOP: RefCell<Option<Desktop>> = const { RefCell::new(None) };
}

pub fn build(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::new(app);
    window.add_css_class("desktop");
    window.init_layer_shell();
    window.set_namespace(Some("winxp-desktop"));
    window.set_layer(Layer::Bottom);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    // labwc focuses an on-demand layer surface when it's pressed.
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    // A drawing area always draws, if only transparent pixels: with nothing to draw, GTK
    // would never attach a buffer, and labwc maps a layer surface only once it has one.
    let area = gtk::DrawingArea::builder()
        .css_classes(["icons"])
        .focusable(true)
        .build();
    let state = Rc::new(RefCell::new(State::default()));

    area.set_draw_func({
        let state = state.clone();
        let window = window.clone();
        move |area, cr, _, _| {
            let state = state.borrow();
            let layout = area.create_pango_layout(None);
            let selected = state.selected.filter(|_| window.is_active());
            // The selected icon last: its label can cover the icon below it.
            let order = (0..state.placed.len())
                .filter(|&i| Some(i) != selected)
                .chain(selected);
            for i in order {
                let drawn = state.placed[i].draw(
                    cr,
                    &layout,
                    state.pixbufs[i].as_ref(),
                    Some(i) == selected,
                );
                if let Err(e) = drawn {
                    eprintln!("winxp-shell: cannot draw a desktop icon: {e}");
                }
            }
        }
    });
    area.connect_resize({
        let state = state.clone();
        move |area, _, height| {
            state.borrow_mut().rows = (height / CELL_HEIGHT).max(1) as usize;
            place(area, &mut state.borrow_mut());
        }
    });
    window.connect_is_active_notify({
        let area = area.clone();
        move |_| area.queue_draw()
    });

    let click = gtk::GestureClick::new();
    click.connect_pressed({
        let state = state.clone();
        move |gesture, n, x, y| {
            let area = gesture.widget().expect("gesture without a widget");
            area.grab_focus();
            let hit = hit(&state.borrow(), x, y);
            state.borrow_mut().selected = hit;
            area.queue_draw();
            if n == 2
                && let Some(i) = hit
            {
                open(&state.borrow().items[i]);
            }
        }
    });
    area.add_controller(click);

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed({
        let state = state.clone();
        let area = area.clone();
        move |_, key, _, _| {
            let mut s = state.borrow_mut();
            let Some(i) = s.selected else {
                return glib::Propagation::Proceed;
            };
            let (rows, n) = (s.rows, s.items.len());
            let next = match key {
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    open(&s.items[i]);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Up => i.checked_sub(1).filter(|j| j / rows == i / rows),
                gdk::Key::Down => Some(i + 1).filter(|&j| j < n && j / rows == i / rows),
                gdk::Key::Left => i.checked_sub(rows),
                gdk::Key::Right => Some(i + rows).filter(|&j| j < n),
                _ => return glib::Propagation::Proceed,
            };
            if let Some(j) = next {
                s.selected = Some(j);
                area.queue_draw();
            }
            glib::Propagation::Stop
        }
    });
    area.add_controller(keys);

    watch(&area, &state);
    reload(&area, &mut state.borrow_mut());
    DESKTOP.with(|d| d.replace(Some((area.downgrade(), state))));
    window.set_child(Some(&area));
    window.present();
}

/// Reload the icons when the desktop folder or the Recycle Bin changes.
fn watch(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>) {
    let mut monitors = Vec::new();
    for dir in [desktop_dir(), trash_dir()] {
        match dir.monitor_directory(
            gio::FileMonitorFlags::WATCH_MOVES,
            None::<&gio::Cancellable>,
        ) {
            Ok(monitor) => {
                let area = area.downgrade();
                let state = Rc::downgrade(state);
                monitor.connect_changed(move |_, _, _, _| {
                    if let (Some(area), Some(state)) = (area.upgrade(), state.upgrade()) {
                        reload(&area, &mut state.borrow_mut());
                    }
                });
                monitors.push(monitor);
            }
            Err(e) => eprintln!("winxp-shell: cannot watch {}: {e}", dir.uri()),
        }
    }
    state.borrow_mut()._monitors = monitors;
}

fn desktop_dir() -> gio::File {
    let path = glib::user_special_dir(glib::UserDirectory::Desktop)
        .unwrap_or_else(|| glib::home_dir().join("Desktop"));
    gio::File::for_path(path)
}

/// gvfs's Recycle Bin: every drive's trash, not only the home folder's.
fn trash_dir() -> gio::File {
    gio::File::for_uri("trash:///")
}

/// Whether the Recycle Bin holds anything, as gvfs counts it.
fn trash_full() -> bool {
    match trash_dir().query_info(
        "trash::item-count",
        gio::FileQueryInfoFlags::NONE,
        None::<&gio::Cancellable>,
    ) {
        Ok(info) => info.attribute_uint32("trash::item-count") > 0,
        Err(e) => {
            eprintln!("winxp-shell: cannot count trash:///: {e}");
            false
        }
    }
}

/// Read the icons again, keeping the selection on the same one.
fn reload(area: &gtk::DrawingArea, state: &mut State) {
    let selected = state.selected.map(|i| state.items[i].name.clone());
    state.items = items();
    state.selected = selected.and_then(|n| state.items.iter().position(|i| i.name == n));
    let theme = gtk::IconTheme::for_display(&area.display());
    state.pixbufs = state
        .items
        .iter()
        .map(|i| pixbuf(&theme, &i.icon))
        .collect();
    place(area, state);
}

/// XP's own icons, then the desktop folder's, folders first, each by name (StrCmpLogicalW).
fn items() -> Vec<Item> {
    let mut items = vec![
        Item {
            name: "My Documents".into(),
            icon: themed("folder-documents"),
            open: Open::Uri(dir_uri(glib::UserDirectory::Documents)),
            folder: true,
        },
        Item {
            name: "My Computer".into(),
            icon: themed("computer"),
            open: Open::Uri("file:///".into()),
            folder: true,
        },
        Item {
            name: "Recycle Bin".into(),
            icon: themed(if trash_full() {
                "user-trash-full"
            } else {
                "user-trash"
            }),
            open: Open::Uri("trash:///".into()),
            folder: true,
        },
    ];
    let dir = desktop_dir();
    // XP's desktop is a folder that is always there.
    if let Err(e) = dir.make_directory_with_parents(None::<&gio::Cancellable>)
        && !e.matches(gio::IOErrorEnum::Exists)
    {
        eprintln!("winxp-shell: cannot make {}: {e}", dir.uri());
    }
    let mut own: Vec<Item> = match dir.enumerate_children(
        "standard::*",
        gio::FileQueryInfoFlags::NONE,
        None::<&gio::Cancellable>,
    ) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .filter(|info| !info.is_hidden() && !info.is_backup())
            .filter_map(|info| file_item(&dir.child(info.name()), &info))
            .collect(),
        Err(e) => {
            eprintln!("winxp-shell: cannot read {}: {e}", dir.uri());
            Vec::new()
        }
    };
    own.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| logical_cmp(&a.name, &b.name))
    });
    items.extend(own);
    items
}

fn file_item(file: &gio::File, info: &gio::FileInfo) -> Option<Item> {
    let folder = info.file_type() == gio::FileType::Directory;
    if !folder
        && info.name().extension().is_some_and(|e| e == "desktop")
        && let Some(app) = file
            .path()
            .and_then(gio_unix::DesktopAppInfo::from_filename)
    {
        return Some(Item {
            name: app.name().into(),
            icon: app
                .icon()
                .unwrap_or_else(|| themed("application-x-executable")),
            open: Open::App(app),
            folder,
        });
    }
    Some(Item {
        name: info.display_name().into(),
        icon: info.icon()?,
        open: Open::Uri(file.uri().into()),
        folder,
    })
}

fn themed(name: &str) -> gio::Icon {
    gio::ThemedIcon::new(name).upcast()
}

fn dir_uri(dir: glib::UserDirectory) -> String {
    glib::user_special_dir(dir)
        .map(|p| gio::File::for_path(p).uri().to_string())
        .unwrap_or_else(crate::home_uri)
}

/// The icon at 32x32 from the icon theme, in its own colours.
fn pixbuf(theme: &gtk::IconTheme, icon: &gio::Icon) -> Option<Pixbuf> {
    let paintable = theme.lookup_by_gicon(
        icon,
        ICON_SIZE,
        1,
        gtk::TextDirection::None,
        gtk::IconLookupFlags::empty(),
    );
    let file = paintable.file()?;
    let loaded = match file.path() {
        Some(path) => Pixbuf::from_file_at_size(path, ICON_SIZE, ICON_SIZE),
        None => {
            let uri = file.uri();
            let path = uri.strip_prefix("resource://").unwrap_or(&uri);
            Pixbuf::from_resource_at_scale(path, ICON_SIZE, ICON_SIZE, true)
        }
    };
    loaded
        .inspect_err(|e| eprintln!("winxp-shell: cannot load {}: {e}", file.uri()))
        .ok()
}

/// Names compared as XP's Explorer sorts them: case aside, runs of digits by their value.
fn logical_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(d) = it.next_if(char::is_ascii_digit) {
                        digits.push(d);
                    }
                    let digits = digits.trim_start_matches('0').to_owned();
                    (digits.len(), digits)
                };
                let order = number(&mut a).cmp(&number(&mut b));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// Put the icons in columns, top to bottom, then left to right, as many to a column as fit.
fn place(area: &gtk::DrawingArea, state: &mut State) {
    let layout = area.create_pango_layout(None);
    let rows = state.rows.max(1);
    state.placed = state
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| Placed {
            x: (i / rows) as i32 * CELL_WIDTH,
            y: (i % rows) as i32 * CELL_HEIGHT,
            label: Label::new(&layout, &item.name, false),
            full: Label::new(&layout, &item.name, true),
        })
        .collect();
    area.queue_draw();
}

/// The icon at a point: the selected one first, its label drawn over the others.
fn hit(state: &State, x: f64, y: f64) -> Option<usize> {
    let selected = state.selected.filter(|&i| state.placed[i].hit(x, y, true));
    selected.or_else(|| state.placed.iter().position(|p| p.hit(x, y, false)))
}

fn open(item: &Item) {
    match &item.open {
        Open::Uri(uri) => crate::launch_uri(uri),
        Open::App(app) => crate::usage::launch(app),
    }
}

/// For `winxp-shell --tree`: the icons in `widget`, if it is the desktop's, as XP's list view
/// gives them (LVM_GETITEMRECT): the item's bounds, its icon's (the cell's width, down to the
/// label) and its label's.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    DESKTOP.with(|d| {
        let d = d.borrow();
        let Some((area, state)) = d.as_ref() else {
            return Vec::new();
        };
        if area.upgrade().as_ref().map(|a| a.upcast_ref()) != Some(widget) {
            return Vec::new();
        }
        let state = state.borrow();
        let active = widget
            .root()
            .and_downcast::<gtk::Window>()
            .is_some_and(|w| w.is_active());
        let (ox, oy) = (origin.0 as i32, origin.1 as i32);
        state
            .placed
            .iter()
            .zip(&state.items)
            .enumerate()
            .map(|(i, (p, item))| {
                let selected = state.selected == Some(i);
                let label = p.label_rect(selected && active);
                let mut line = format!(
                    "item {},{} {}x{} icon {},{} {}x{} label {},{} {}x{}",
                    ox + p.x,
                    oy + p.y,
                    CELL_WIDTH,
                    label.y + label.height - p.y,
                    ox + p.x,
                    oy + p.y,
                    CELL_WIDTH,
                    label.y - p.y - 2,
                    ox + label.x,
                    oy + label.y,
                    label.width,
                    label.height
                );
                if selected {
                    line.push_str(" selected");
                }
                let _ = write!(line, " {:?}", item.name);
                line
            })
            .collect()
    })
}
