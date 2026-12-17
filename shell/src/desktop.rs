//! The desktop: a transparent surface over the wallpaper, below every window, holding the
//! desktop's icons as XP's does: My Documents, My Computer and the Recycle Bin, then what's in
//! the desktop folder (`~/Desktop`).
//!
//! It takes keyboard focus when clicked, as XP's desktop becomes the foreground window, so a
//! click on the wallpaper deactivates the Start menu and closes it. As in XP, a selected icon
//! shows as selected only while the desktop has the focus.
//!
//! Icons are dragged with Wayland's drag and drop: onto the desktop to move them, where they
//! stay (`desktop_grid.rs`, kept in `$XDG_STATE_HOME/winxp-wayland/desktop-icons`); onto a
//! folder's icon or the Recycle Bin to move a file there; or into another program.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::desktop_grid::{self, Cell, Grid};
use crate::desktop_icon::{CELL_WIDTH, ICON_SIZE, Label, Look, Placed};

/// What our own drags carry, so the desktop takes only those.
const ICON_MIME: &str = "application/x-winxp-desktop-icon";
/// XP draws the dragged icon at two thirds opacity.
const DRAG_ALPHA: f64 = 170.0 / 255.0;

struct Item {
    /// What its place is kept under: the file's name, or for XP's own icons a name no file
    /// can have.
    key: String,
    name: String,
    icon: gio::Icon,
    open: Open,
    /// Folders come before files.
    folder: bool,
    /// The file it shows, which dragging moves.
    file: Option<gio::File>,
    /// Where files dropped on it go.
    target: Option<Target>,
}

enum Target {
    Folder(gio::File),
    Trash,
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
    /// The cells that fit, once the desktop has its size.
    grid: Option<Grid>,
    /// Each icon's cell, by its key: the shown icons', and on startup the saved ones.
    cells: HashMap<String, Cell>,
    /// The icon being dragged, and where the drag started.
    drag: Option<(usize, (f64, f64))>,
    /// The icon a drag would drop into, lit as XP's drop target.
    hover: Option<usize>,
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
            let look = |i| {
                if Some(i) == selected {
                    Look::SELECTED
                } else if Some(i) == state.hover {
                    Look::DROP_TARGET
                } else {
                    Look::NORMAL
                }
            };
            // Lit icons last: their labels can cover the icons below them.
            let order = (0..state.placed.len())
                .filter(|&i| !look(i).lit)
                .chain((0..state.placed.len()).filter(|&i| look(i).lit));
            for i in order {
                let drawn = state.placed[i].draw(cr, &layout, state.pixbufs[i].as_ref(), look(i));
                if let Err(e) = drawn {
                    eprintln!("winxp-shell: cannot draw a desktop icon: {e}");
                }
            }
        }
    });
    area.connect_resize({
        let state = state.clone();
        move |area, width, height| {
            state.borrow_mut().grid = Some(Grid::new(width, height));
            arrange(area, &mut state.borrow_mut());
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
            // The nearest icon that way, in the same column or row.
            let (col, row) = s.cells[&s.items[i].key];
            let nearest = |along: fn(Cell) -> (i32, i32), sign: i32| {
                let (line, at) = along((col, row));
                s.items
                    .iter()
                    .enumerate()
                    .filter_map(|(j, item)| {
                        let (l, a) = along(s.cells[&item.key]);
                        (l == line && (a - at) * sign > 0).then_some(((a - at) * sign, j))
                    })
                    .min()
                    .map(|(_, j)| j)
            };
            let next = match key {
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    open(&s.items[i]);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Up => nearest(|(c, r)| (c, r), -1),
                gdk::Key::Down => nearest(|(c, r)| (c, r), 1),
                gdk::Key::Left => nearest(|(c, r)| (r, c), -1),
                gdk::Key::Right => nearest(|(c, r)| (r, c), 1),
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
    add_drag(&area, &state);

    state.borrow_mut().cells = load_cells();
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
    let layout = area.create_pango_layout(None);
    state.placed = state
        .items
        .iter()
        .map(|item| Placed {
            x: 0,
            y: 0,
            label: Label::new(&layout, &item.name, false),
            full: Label::new(&layout, &item.name, true),
        })
        .collect();
    arrange(area, state);
}

/// XP's own icons, then the desktop folder's, folders first, each by name (StrCmpLogicalW).
fn items() -> Vec<Item> {
    let documents = glib::user_special_dir(glib::UserDirectory::Documents).map_or_else(
        || gio::File::for_uri(&crate::home_uri()),
        gio::File::for_path,
    );
    let mut items = vec![
        Item {
            key: "/My Documents".into(),
            name: "My Documents".into(),
            icon: themed("folder-documents"),
            open: Open::Uri(documents.uri().into()),
            folder: true,
            file: None,
            target: Some(Target::Folder(documents)),
        },
        Item {
            key: "/My Computer".into(),
            name: "My Computer".into(),
            icon: themed("computer"),
            open: Open::Uri("file:///".into()),
            folder: true,
            file: None,
            target: None,
        },
        Item {
            key: "/Recycle Bin".into(),
            name: "Recycle Bin".into(),
            icon: themed(if trash_full() {
                "user-trash-full"
            } else {
                "user-trash"
            }),
            open: Open::Uri("trash:///".into()),
            folder: true,
            file: None,
            target: Some(Target::Trash),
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
    let key = info.name().to_string_lossy().into_owned();
    let target = folder.then(|| Target::Folder(file.clone()));
    if !folder
        && info.name().extension().is_some_and(|e| e == "desktop")
        && let Some(app) = file
            .path()
            .and_then(gio_unix::DesktopAppInfo::from_filename)
    {
        return Some(Item {
            key,
            name: app.name().into(),
            icon: app
                .icon()
                .unwrap_or_else(|| themed("application-x-executable")),
            open: Open::App(app),
            folder,
            file: Some(file.clone()),
            target,
        });
    }
    Some(Item {
        key,
        name: info.display_name().into(),
        icon: info.icon()?,
        open: Open::Uri(file.uri().into()),
        folder,
        file: Some(file.clone()),
        target,
    })
}

fn themed(name: &str) -> gio::Icon {
    gio::ThemedIcon::new(name).upcast()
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

/// Put each icon in its cell: where it was, or the first free one. Their cells are saved
/// when that changes them.
fn arrange(area: &gtk::DrawingArea, state: &mut State) {
    let Some(grid) = state.grid else {
        return;
    };
    let keys: Vec<&str> = state.items.iter().map(|i| i.key.as_str()).collect();
    let cells = desktop_grid::place(grid, &keys, &state.cells);
    set_cells(state, &cells);
    area.queue_draw();
}

/// Give the icons `cells`, and save them if they changed. XP forgets the places of icons
/// that are gone.
fn set_cells(state: &mut State, cells: &[Cell]) {
    let known: HashMap<String, Cell> = state
        .items
        .iter()
        .zip(cells)
        .map(|(item, &cell)| (item.key.clone(), cell))
        .collect();
    for (placed, &cell) in state.placed.iter_mut().zip(cells) {
        (placed.x, placed.y) = desktop_grid::origin(cell);
    }
    if known != state.cells {
        state.cells = known;
        save_cells(&state.cells);
    }
}

fn cells_path() -> std::path::PathBuf {
    crate::state_path("desktop-icons")
}

/// The saved cells: a line per icon, its column, row and key.
fn load_cells() -> HashMap<String, Cell> {
    std::fs::read_to_string(cells_path())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let col = parts.next()?.parse().ok()?;
            let row = parts.next()?.parse().ok()?;
            Some((parts.next()?.to_owned(), (col, row)))
        })
        .collect()
}

fn save_cells(cells: &HashMap<String, Cell>) {
    let mut lines: Vec<String> = cells
        .iter()
        .filter(|(key, _)| !key.contains('\n'))
        .map(|(key, (col, row))| format!("{col} {row} {key}\n"))
        .collect();
    lines.sort();
    crate::save_state(&cells_path(), &lines.concat());
}

/// The icon at a point: the selected one first, its label drawn over the others.
fn hit(state: &State, x: f64, y: f64) -> Option<usize> {
    let selected = state.selected.filter(|&i| state.placed[i].hit(x, y, true));
    selected.or_else(|| state.placed.iter().position(|p| p.hit(x, y, false)))
}

/// Let icons be dragged. GTK starts a drag once the pointer passes the session's
/// drag-threshold, XP's, and shows the icon as XP does; the desktop takes only its own icons.
fn add_drag(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>) {
    let source = gtk::DragSource::new();
    source.set_actions(gdk::DragAction::MOVE);
    source.connect_prepare({
        let state = state.clone();
        move |source, x, y| {
            let area = source.widget().and_downcast::<gtk::DrawingArea>()?;
            let mut s = state.borrow_mut();
            let i = hit(&s, x, y)?;
            let p = &s.placed[i];
            match drag_image(&area, &s, i) {
                Ok(image) => source.set_icon(Some(&image), x as i32 - p.x, y as i32 - p.y),
                Err(e) => eprintln!("winxp-shell: cannot draw a dragged icon: {e}"),
            }
            s.drag = Some((i, (x, y)));
            let own = gdk::ContentProvider::for_bytes(ICON_MIME, &glib::Bytes::from_static(&[]));
            Some(match &s.items[i].file {
                Some(file) => gdk::ContentProvider::new_union(&[
                    gdk::ContentProvider::for_value(
                        &gdk::FileList::from_array(std::slice::from_ref(file)).to_value(),
                    ),
                    own,
                ]),
                None => own,
            })
        }
    });
    source.connect_drag_end({
        let state = state.clone();
        move |source, _, _| {
            let mut s = state.borrow_mut();
            s.drag = None;
            s.hover = None;
            if let Some(area) = source.widget() {
                area.queue_draw();
            }
        }
    });
    area.add_controller(source);

    let target = gtk::DropTargetAsync::new(
        Some(gdk::ContentFormats::new(&[ICON_MIME])),
        gdk::DragAction::MOVE,
    );
    let motion = {
        let state = state.clone();
        move |target: &gtk::DropTargetAsync, _: &gdk::Drop, x: f64, y: f64| {
            let mut s = state.borrow_mut();
            let hover = drop_target(&s, x, y);
            if hover != s.hover {
                s.hover = hover;
                if let Some(area) = target.widget() {
                    area.queue_draw();
                }
            }
            gdk::DragAction::MOVE
        }
    };
    target.connect_drag_enter(motion.clone());
    target.connect_drag_motion(motion);
    target.connect_drag_leave({
        let state = state.clone();
        move |target, _| {
            state.borrow_mut().hover = None;
            if let Some(area) = target.widget() {
                area.queue_draw();
            }
        }
    });
    target.connect_drop({
        let state = state.clone();
        move |target, drop, x, y| {
            let area = target.widget().and_downcast::<gtk::DrawingArea>();
            let own = drop.drag().is_some() && state.borrow().drag.is_some();
            if let (true, Some(area)) = (own, area) {
                dropped(&area, &mut state.borrow_mut(), x, y);
                drop.finish(gdk::DragAction::MOVE);
                true
            } else {
                drop.finish(gdk::DragAction::empty());
                false
            }
        }
    });
    area.add_controller(target);
}

/// The dragged icon as XP draws it under the pointer: its label selected, its icon not, at two
/// thirds opacity.
fn drag_image(
    area: &gtk::DrawingArea,
    state: &State,
    i: usize,
) -> Result<gdk::MemoryTexture, cairo::Error> {
    let p = &state.placed[i];
    let label = p.label_rect(true);
    let (width, height) = (CELL_WIDTH, label.y + label.height - p.y);
    let drawn = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
    {
        let cr = cairo::Context::new(&drawn)?;
        cr.translate((-p.x).into(), (-p.y).into());
        let layout = area.create_pango_layout(None);
        p.draw(&cr, &layout, state.pixbufs[i].as_ref(), Look::DRAGGED)?;
    }
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
    {
        let cr = cairo::Context::new(&image)?;
        cr.set_source_surface(&drawn, 0.0, 0.0)?;
        cr.paint_with_alpha(DRAG_ALPHA)?;
    }
    let stride = image.stride() as usize;
    let data = image
        .take_data()
        .map_err(|_| cairo::Error::SurfaceFinished)?;
    // Cairo's ARGB32 is native-endian.
    Ok(gdk::MemoryTexture::new(
        width,
        height,
        if cfg!(target_endian = "little") {
            gdk::MemoryFormat::B8g8r8a8Premultiplied
        } else {
            gdk::MemoryFormat::A8r8g8b8Premultiplied
        },
        &glib::Bytes::from(&*data),
        stride,
    ))
}

/// The icon a dragged file would go into at `x`,`y`: a folder's, My Documents or the Recycle
/// Bin.
fn drop_target(state: &State, x: f64, y: f64) -> Option<usize> {
    let (dragged, _) = state.drag?;
    state.items[dragged].file.as_ref()?;
    hit(state, x, y).filter(|&i| i != dragged && state.items[i].target.is_some())
}

/// The dragged icon dropped on the desktop at `x`,`y`: into the icon there, or moved by as
/// much as the pointer moved, into the nearest cell.
fn dropped(area: &gtk::DrawingArea, state: &mut State, x: f64, y: f64) {
    let (Some((i, (from_x, from_y))), Some(grid)) = (state.drag, state.grid) else {
        return;
    };
    if let Some(t) = drop_target(state, x, y) {
        if let (Some(file), Some(target)) = (&state.items[i].file, &state.items[t].target) {
            move_into(file, target);
        }
        return;
    }
    let p = &state.placed[i];
    let to = grid.snap(
        p.x + (x - from_x).round() as i32,
        p.y + (y - from_y).round() as i32,
    );
    let mut cells: Vec<Cell> = state.items.iter().map(|it| state.cells[&it.key]).collect();
    desktop_grid::drop(grid, &mut cells, i, to);
    set_cells(state, &cells);
    area.queue_draw();
}

/// Move a file into a folder, or to the Recycle Bin. The desktop's watch sees it go.
fn move_into(file: &gio::File, target: &Target) {
    let uri = file.uri();
    let moved = match target {
        Target::Trash => file.trash_future(glib::Priority::DEFAULT),
        Target::Folder(dir) => {
            let Some(name) = file.basename() else {
                return;
            };
            file.move_future(
                &dir.child(name),
                gio::FileCopyFlags::NONE,
                glib::Priority::DEFAULT,
            )
            .0
        }
    };
    glib::spawn_future_local(async move {
        if let Err(e) = moved.await {
            eprintln!("winxp-shell: cannot move {uri}: {e}");
        }
    });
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
