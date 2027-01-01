//! The desktop: a surface below every window that draws the wallpaper and, over it, the
//! desktop's icons as XP's does: the Recycle Bin, with My Documents and My Computer if they're
//! turned on (`own_names.rs`), then what's in the desktop folder (`~/Desktop`). It draws the
//! wallpaper itself, as XP's desktop list view does, because the rubber band and the focus
//! rectangle invert the pixels under them.
//!
//! It takes keyboard focus when clicked, as XP's desktop becomes the foreground window, so a
//! click on the wallpaper deactivates the Start menu and closes it. As in XP, selected icons
//! show as selected only while the desktop has the focus.
//!
//! Icons are selected as in XP's list view, measured with `dev/vm/xp.sh probe items`: by
//! clicking, with Ctrl to toggle one and Shift for a range, or with a rubber band. Selected
//! icons are dragged together with Wayland's drag and drop: onto the desktop to move them, where
//! they stay (`desktop_grid.rs`, kept in `$XDG_STATE_HOME/winxp-wayland/desktop-places`); onto a
//! folder's icon or the Recycle Bin to move their files there; or into another program.
//!
//! F2, or a second click on the label of the one selected icon, renames it in a box over its
//! label, as XP's list view does (`Placed::edit_rect`).

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::balloon::Balloon;
use crate::desktop_grid::{self, Cell, Grid, Insert, Place};
use crate::desktop_icon::{
    self, CELL_HEIGHT, CELL_WIDTH, ICON_SIZE, ICON_X, ICON_Y, Label, Look, Placed, Rect,
};
use crate::desktop_items;
use crate::extraction_wizard;
use crate::file_clipboard;
use crate::file_ops::{self, Job};
use crate::file_properties;
use crate::file_types::{self, Verb};
use crate::hot_key;
use crate::mail;
use crate::message_box::{self, Answer, Deleted, Question};
use crate::open_with;
use crate::own_icons;
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS, MY_NETWORK_PLACES};
use crate::pins;
use crate::popup_menu::{self, Entry, Item as MenuItem};
use crate::print;
use crate::recycle_bin;
use crate::rename_box::RenameBox;
use crate::run_as;
use crate::shortcut::{self, Entry as DesktopEntry, Naming, Source};
use crate::shortcut_start::Start;
use crate::shortcut_wizard;
use crate::undo;
use crate::usage;
use crate::zip_folder;

/// What our own drags carry, so the desktop takes only those.
const ICON_MIME: &str = "application/x-winxp-desktop-icon";
/// XP draws the dragged icons at two thirds opacity,
const DRAG_ALPHA: f64 = 170.0 / 255.0;
/// or, if they're wider or higher than this (160px doesn't fade, 215px does), fading out from the
/// pointer:
const DRAG_SOLID: i32 = 200;
/// this much of each side of the image,
const DRAG_SIZE: i32 = 300;
/// from this much of that opacity, as fitted to its screen.
const DRAG_FADE: f64 = 0.7;
/// The desktop's colour where there is no wallpaper: XP's default.
const BACKGROUND: [u8; 3] = [0x3a, 0x6e, 0xa5];

/// What a file's name can't hold, and what XP says of it, in a balloon as they're typed.
pub const CANNOT_CONTAIN: &str =
    "A file name cannot contain any of the following characters:\n\t \\ / :  * ? \" < > | ";
pub const REFUSED: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
pub const REFUSED_WHY: &str =
    "A file name cannot contain any of the following characters:\n\t\\ / : * ? \" < > |";
/// How long the balloon stays.
pub const REFUSED_TIME: Duration = Duration::from_secs(10);

/// The Recycle Bin's key, as `own_names`'.
const RECYCLE_BIN: &str = "/Recycle Bin";

/// What My Network Places opens.
pub const NETWORK: &str = "network:///";

/// What's read of the desktop folder's files.
pub const LISTED: &str = "standard::*,time::modified,time::modified-usec";

/// Where files dropped or pasted on an icon go.
#[derive(Clone)]
enum Target {
    Folder(gio::File),
    Trash,
    /// A program's shortcut opens them.
    Program(gio_unix::DesktopAppInfo),
    /// Nowhere, though XP lights the icon under them: My Computer, and a file's shortcut.
    Nowhere,
}

/// What a shortcut is, which shows its arrow.
#[derive(Clone, Copy, PartialEq)]
enum Shortcut {
    /// A symbolic link.
    Link,
    /// A desktop entry: a program's launcher, or a link to what has no path.
    Entry,
}

struct Item {
    /// What its place is kept under: the file's name, or for XP's own icons a name no file
    /// can have.
    key: String,
    name: String,
    icon: gio::Icon,
    open: Open,
    /// Folders come before files, and shortcuts to them.
    folder: bool,
    shortcut: Option<Shortcut>,
    /// Which of XP's own icons it is or leads to, by its key.
    place: Option<&'static str>,
    /// The file it shows, which dragging moves.
    file: Option<gio::File>,
    /// Where files dropped on it go.
    target: Option<Target>,
    /// What the desktop folder says of its file, which Arrange Icons By sorts by.
    info: Option<gio::FileInfo>,
}

impl Item {
    /// Whether it can be renamed, as every icon of XP's but the Recycle Bin.
    fn renames(&self) -> bool {
        self.file.is_some() || own_names::renames(&self.key)
    }

    /// Whether its menu has Explore: XP's own icons, folders and shortcuts to them. (A ZIP file's
    /// has it too, for itself alone.)
    fn explores(&self) -> bool {
        self.place.is_some()
            || self.folder
            || matches!(self.target, Some(Target::Folder(_) | Target::Trash))
    }

    /// How Send To's Mail Recipient attaches it: a folder or a link as a shortcut to it.
    fn sent(&self) -> Option<mail::Sent> {
        let file = self.file.clone()?;
        let kind = match (&self.shortcut, &self.open) {
            (Some(Shortcut::Entry), Open::App(app)) => {
                let program = app.executable()?;
                let program = glib::find_program_in_path(&program).unwrap_or(program);
                mail::Attached::Shortcut(program.to_string_lossy().into_owned())
            }
            (Some(Shortcut::Entry), Open::Uri(uri)) => mail::Attached::Shortcut(uri.clone()),
            (Some(Shortcut::Link), Open::Uri(uri)) => {
                mail::Attached::Place(gio::File::for_uri(uri).path()?)
            }
            _ if self.folder => mail::Attached::Place(file.path()?),
            _ => mail::Attached::File,
        };
        Some(mail::Sent {
            name: self.name.clone(),
            file,
            kind,
        })
    }

    fn opening(&self) -> Opening {
        Opening {
            open: self.open.clone(),
            shortcut: self.file.clone().filter(|_| self.shortcut.is_some()),
        }
    }
}

#[derive(Clone)]
enum Open {
    Uri(String),
    App(gio_unix::DesktopAppInfo),
    /// The file in a program of the user's choice.
    With(gio::AppInfo, gio::File),
    Print(gio::File),
}

/// What opening an icon takes.
#[derive(Clone)]
struct Opening {
    open: Open,
    /// The shortcut's file, if it's one.
    shortcut: Option<gio::File>,
}

#[derive(Default)]
struct State {
    items: Vec<Item>,
    placed: Vec<Placed>,
    pixbufs: Vec<Option<Pixbuf>>,
    /// What shows over a shortcut's icon.
    arrow: Option<Pixbuf>,
    selected: BTreeSet<usize>,
    /// The icon with the focus, the last one clicked: when selected, it shows its whole label.
    focused: Option<usize>,
    /// Where Shift's ranges start: the last icon clicked without Shift.
    anchor: Option<usize>,
    /// Whether the focus rectangle shows: from the first key pressed on the desktop on, as XP's
    /// list view shows it once the keyboard is used (even Ctrl alone), until Explorer restarts.
    cues: bool,
    /// What letting go of a selected icon does to the selection, unless it was dragged.
    pending: Option<Pending>,
    band: Option<Band>,
    /// The wallpaper as the desktop shows it, at its size.
    wallpaper: Option<cairo::ImageSurface>,
    /// The cells that fit, once the desktop has its size.
    grid: Option<Grid>,
    /// Each icon's place, by its key: the shown icons', and on startup the saved ones.
    places: HashMap<String, Place>,
    /// What's dragged over the desktop, or from it.
    drag: Option<Dragged>,
    /// Whether dropping it where it is would copy it, unless a key says otherwise.
    copies: bool,
    /// The icon a drag would drop into, lit as XP's drop target.
    hover: Option<usize>,
    /// The URIs of the files cut to the clipboard, whose icons show faded.
    cut: BTreeSet<String>,
    view: View,
    /// Where a drag with Auto Arrange on shows XP's insert mark: the top-left of its cell.
    mark: Option<(i32, i32)>,
    rename: Option<Rename>,
    /// The icon whose label was pressed while it alone was selected: let go, it's renamed
    /// unless a double-click follows.
    click_rename: Option<usize>,
    rename_timer: Option<glib::SourceId>,
    _monitors: Vec<gio::FileMonitor>,
    /// Kept, as a new one knows the drives only after a while.
    _drives: Option<gio::VolumeMonitor>,
}

/// What a press on a selected icon does once let go.
enum Pending {
    /// It alone is selected.
    Only(usize),
    /// Pressed with Ctrl, it's selected no more.
    Unselect(usize),
}

/// An icon being renamed, by its key, and the rename box's rectangle, now and as it opened.
struct Rename {
    key: String,
    rect: Rect,
    opened: Rect,
    /// Whether the name was refused, and a message box says why: the box stays until then.
    refused: bool,
}

/// A rubber band, from where it was pressed to the pointer, and the icons it touches.
struct Band {
    from: (f64, f64),
    to: (f64, f64),
    touched: BTreeSet<usize>,
}

impl Band {
    fn rect(&self) -> Rect {
        let at = |(x, y): (f64, f64)| (x.floor() as i32, y.floor() as i32);
        Rect::spanning(at(self.from), at(self.to))
    }
}

impl State {
    /// Icon `i`'s picture, and the arrow over it if it's a shortcut.
    fn picture(&self, i: usize) -> (Option<&Pixbuf>, Option<&Pixbuf>) {
        let shortcut = self.items[i].shortcut.is_some();
        let arrow = self.arrow.as_ref().filter(|_| shortcut);
        (self.pixbufs[i].as_ref(), arrow)
    }

    /// How icon `i` is drawn: `active` when the desktop has the focus.
    fn look(&self, i: usize, active: bool) -> Look {
        let look = if active && self.selected.contains(&i) {
            Look {
                full: self.focused == Some(i),
                ..Look::SELECTED
            }
        } else if Some(i) == self.hover {
            Look::DROP_TARGET
        } else {
            Look::NORMAL
        };
        Look {
            cut: self.items[i]
                .file
                .as_ref()
                .is_some_and(|f| self.cut.contains(f.uri().as_str())),
            ..look
        }
    }

    /// The icons Shift+click selects from the anchor to `to`.
    fn range(&self, to: usize) -> Vec<usize> {
        let bounds: Vec<Rect> = self.placed.iter().map(|p| p.bounds(false)).collect();
        desktop_grid::range(&bounds, self.anchor.unwrap_or(to), to)
    }

    fn at(&self) -> Vec<Place> {
        self.placed.iter().map(|p| (p.x, p.y)).collect()
    }

    /// Whether icons put somewhere snap to the grid: while they're hidden XP keeps them where
    /// they were put, until they show.
    fn snaps(&self) -> bool {
        self.view.align && !self.view.hidden
    }

    /// Select from the anchor to `to`; with Ctrl, as well as what's selected.
    fn select_range(&mut self, to: usize, ctrl: bool) {
        let range = self.range(to);
        if !ctrl {
            self.selected.clear();
        }
        self.selected.extend(range);
        self.anchor.get_or_insert(to);
    }

    fn toggle(&mut self, i: usize) {
        if !self.selected.remove(&i) {
            self.selected.insert(i);
        }
    }

    /// Stretch the rubber band to `to`. As XP's list view does, only icons it starts or stops
    /// touching change: with Ctrl held they toggle; otherwise they're selected while touched.
    fn stretch_band(&mut self, to: (f64, f64), ctrl: bool) {
        let Some(band) = self.band.as_mut() else {
            return;
        };
        band.to = to;
        let rect = band.rect();
        let touched: BTreeSet<usize> = (0..self.placed.len())
            .filter(|&i| self.placed[i].marquee_rect().intersects(&rect))
            .collect();
        let changed: Vec<usize> = touched
            .symmetric_difference(&band.touched)
            .copied()
            .collect();
        for i in changed {
            if ctrl {
                self.toggle(i);
            } else if touched.contains(&i) {
                self.selected.insert(i);
            } else {
                self.selected.remove(&i);
            }
        }
        if let Some(band) = self.band.as_mut() {
            band.touched = touched;
        }
    }
}

type Desktop = (glib::WeakRef<gtk::DrawingArea>, Rc<RefCell<State>>);

thread_local! {
    /// For `winxp-shell --tree`.
    static DESKTOP: RefCell<Option<Desktop>> = const { RefCell::new(None) };
}

/// The desktop's drawing area, which covers the screen from its top-left corner: the parent of
/// menus opened anywhere on the screen, such as a window's (tasks::Tasks::window_menu).
pub fn surface() -> Option<gtk::DrawingArea> {
    DESKTOP.with_borrow(|d| d.as_ref().and_then(|(area, _)| area.upgrade()))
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
    message_box::follow_input(&window);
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
            let s = state.borrow();
            // While an icon is renamed, its box has the focus, as XP's Edit takes it from the
            // list view: the icons show as they do when the desktop isn't active.
            if let Err(e) = draw(area, cr, &s, window.is_active() && s.rename.is_none()) {
                log!("cannot draw the desktop: {e}");
            }
        }
    });
    let image = wallpaper_file().and_then(|path| {
        Pixbuf::from_file(&path)
            .inspect_err(|e| log!("cannot load {}: {e}", path.display()))
            .ok()
    });
    area.connect_resize({
        let state = state.clone();
        let window = window.clone();
        move |area, width, height| {
            let mut s = state.borrow_mut();
            s.grid = Some(Grid::new(width, height));
            s.wallpaper = wallpaper(&window, image.as_ref(), width, height)
                .inspect_err(|e| log!("cannot draw the wallpaper: {e}"))
                .ok();
            arrange(area, &mut s);
        }
    });
    window.connect_is_active_notify({
        let area = area.clone();
        move |_| area.queue_draw()
    });

    let edit = rename_box(&area, &state);
    let overlay = gtk::Overlay::builder().child(&area).build();
    overlay.add_overlay(&edit);
    overlay.connect_get_child_position({
        let state = state.clone();
        move |_, _| {
            let r = state.borrow().rename.as_ref()?.rect;
            Some(gdk::Rectangle::new(r.x, r.y, r.width, r.height))
        }
    });

    let click = gtk::GestureClick::new();
    click.connect_pressed({
        let state = state.clone();
        let window = window.clone();
        move |gesture, n, x, y| {
            let area = gesture.widget().expect("gesture without a widget");
            // Ends a rename, as the box loses the focus.
            area.grab_focus();
            let mods = gesture.current_event_state();
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            let mut s = state.borrow_mut();
            let hit = hit(&s, x, y);
            if let Some(timer) = s.rename_timer.take() {
                timer.remove();
            }
            // XP renames an icon when its label is clicked while it alone is selected.
            s.click_rename = hit.filter(|&i| {
                n == 1
                    && !ctrl
                    && !shift
                    && window.is_active()
                    && s.focused == Some(i)
                    && s.selected.len() == 1
                    && s.selected.contains(&i)
                    && s.placed[i].label_rect(true).contains(x, y)
            });
            s.pending = None;
            match hit {
                Some(i) if shift => s.select_range(i, ctrl),
                Some(i) if ctrl => {
                    if s.selected.contains(&i) {
                        s.pending = Some(Pending::Unselect(i));
                    } else {
                        s.selected.insert(i);
                    }
                    s.anchor = Some(i);
                }
                Some(i) => {
                    if s.selected.contains(&i) {
                        s.pending = Some(Pending::Only(i));
                    } else {
                        s.selected = BTreeSet::from([i]);
                    }
                    s.anchor = Some(i);
                }
                None if !ctrl && !shift => s.selected.clear(),
                None => {}
            }
            if hit.is_some() {
                s.focused = hit;
            }
            area.queue_draw();
            if n == 2
                && let Some(i) = hit
            {
                open(&area, vec![s.items[i].opening()]);
            }
        }
    });
    click.connect_released({
        let state = state.clone();
        let area = area.clone();
        let edit = edit.clone();
        move |_, _, _, _| {
            let mut s = state.borrow_mut();
            if let Some(pending) = s.pending.take() {
                match pending {
                    Pending::Only(i) => s.selected = BTreeSet::from([i]),
                    Pending::Unselect(i) => {
                        s.selected.remove(&i);
                    }
                }
                area.queue_draw();
            }
            // Renamed once a double-click can no longer follow.
            if let Some(i) = s.click_rename.take() {
                let key = s.items[i].key.clone();
                let delay = gtk::Settings::default().map_or(400, |s| s.gtk_double_click_time());
                let timer =
                    glib::timeout_add_local_once(Duration::from_millis(delay.max(0) as u64), {
                        let (state, area, edit) = (state.clone(), area.clone(), edit.clone());
                        move || {
                            let i = {
                                let mut s = state.borrow_mut();
                                s.rename_timer = None;
                                s.items.iter().position(|it| it.key == key)
                            };
                            if let Some(i) = i {
                                begin_rename(&area, &edit, &state, i);
                            }
                        }
                    });
                s.rename_timer = Some(timer);
            }
        }
    });
    area.add_controller(click);
    add_band(&area, &state);
    add_menus(&area, &edit, &state);

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed({
        let state = state.clone();
        let area = area.clone();
        let edit = edit.clone();
        move |_, key, _, mods| {
            let mut s = state.borrow_mut();
            if !s.cues {
                s.cues = true;
                area.queue_draw();
            }
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            if key == gdk::Key::Menu || (key == gdk::Key::F10 && shift) {
                drop(s);
                open_menu_by_key(&area, &edit, &state);
                return glib::Propagation::Stop;
            }
            match key {
                gdk::Key::F2 => {
                    let focused = s.focused.filter(|i| s.selected.contains(i));
                    drop(s);
                    if let Some(i) = focused {
                        begin_rename(&area, &edit, &state, i);
                    }
                    return glib::Propagation::Stop;
                }
                gdk::Key::Return | gdk::Key::KP_Enter
                    if mods.contains(gdk::ModifierType::ALT_MASK) =>
                {
                    let files = properties_of(&s, None);
                    drop(s);
                    show_properties(&area, files.as_deref());
                    return glib::Propagation::Stop;
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    let selected = s.selected.iter();
                    open(&area, selected.map(|&i| s.items[i].opening()).collect());
                    return glib::Propagation::Stop;
                }
                gdk::Key::Delete | gdk::Key::KP_Delete => {
                    drop(s);
                    delete(&area, &state, shift);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Insert | gdk::Key::KP_Insert if ctrl => {
                    cut_or_copy(&area, &mut s, false);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Insert | gdk::Key::KP_Insert if shift => {
                    drop(s);
                    paste(&area, &state, Target::Folder(desktop_dir()), None);
                    return glib::Propagation::Stop;
                }
                gdk::Key::x | gdk::Key::X if ctrl => {
                    cut_or_copy(&area, &mut s, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::c | gdk::Key::C if ctrl => {
                    cut_or_copy(&area, &mut s, false);
                    return glib::Propagation::Stop;
                }
                gdk::Key::v | gdk::Key::V if ctrl => {
                    drop(s);
                    paste(&area, &state, Target::Folder(desktop_dir()), None);
                    return glib::Propagation::Stop;
                }
                gdk::Key::z | gdk::Key::Z if ctrl => {
                    drop(s);
                    undo_last(&area);
                    return glib::Propagation::Stop;
                }
                gdk::Key::a | gdk::Key::A if ctrl && !s.view.hidden => {
                    s.selected = (0..s.items.len()).collect();
                    area.queue_draw();
                    return glib::Propagation::Stop;
                }
                gdk::Key::space if ctrl => {
                    if let Some(i) = s.focused {
                        s.toggle(i);
                        s.anchor = Some(i);
                        area.queue_draw();
                    }
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            let Some(i) = s.focused else {
                return glib::Propagation::Proceed;
            };
            let way = match key {
                gdk::Key::Up => (0, -1),
                gdk::Key::Down => (0, 1),
                gdk::Key::Left => (-1, 0),
                gdk::Key::Right => (1, 0),
                _ => return glib::Propagation::Proceed,
            };
            let next = desktop_grid::nearest(&s.at(), i, way);
            // Ctrl moves the focus alone, Shift selects the range to it.
            if let Some(j) = next {
                s.focused = Some(j);
                if shift {
                    s.select_range(j, ctrl);
                } else if !ctrl {
                    s.selected = BTreeSet::from([j]);
                    s.anchor = Some(j);
                }
                area.queue_draw();
            }
            glib::Propagation::Stop
        }
    });
    area.add_controller(keys);
    add_drag(&area, &state);
    watch_clipboard(&area, &state);

    {
        let mut s = state.borrow_mut();
        s.places = load_places();
        s.view = load_view();
    }
    watch(&area, &state);
    reload(&area, &mut state.borrow_mut());
    DESKTOP.with(|d| d.replace(Some((area.downgrade(), state))));
    window.set_child(Some(&overlay));
    window.present();
}

/// The wallpaper, the icons over it, and the focus rectangle and rubber band over those.
fn draw(
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
    state: &State,
    active: bool,
) -> Result<(), cairo::Error> {
    match &state.wallpaper {
        Some(wallpaper) => cr.set_source_surface(wallpaper, 0.0, 0.0)?,
        None => {
            let [r, g, b] = BACKGROUND.map(|c| f64::from(c) / 255.0);
            cr.set_source_rgb(r, g, b);
        }
    }
    cr.paint()?;
    if state.view.hidden {
        return Ok(());
    }
    let layout = area.create_pango_layout(None);
    // Lit icons last, and the focused one last of all: their labels can cover the icons below.
    let rank = |i: usize| (state.look(i, active).lit, state.focused == Some(i));
    let mut order: Vec<usize> = (0..state.placed.len()).collect();
    order.sort_by_key(|&i| rank(i));
    for i in order {
        let p = &state.placed[i];
        p.draw(cr, &layout, state.picture(i), state.look(i, active))?;
    }
    if let (true, true, Some(i)) = (active, state.cues, state.focused) {
        let full = state.look(i, active).full;
        desktop_icon::focus_rect(cr, state.placed[i].label_rect(full))?;
    }
    if let Some((x, y)) = state.mark {
        desktop_icon::insert_mark(cr, x, y)?;
    }
    if let Some(band) = &state.band {
        desktop_icon::focus_rect(cr, band.rect())?;
    }
    Ok(())
}

/// The wallpaper: Bliss if it was extracted (.bmp from an installed XP, .jpg from the CD), from
/// the first data folder that has it.
fn wallpaper_file() -> Option<PathBuf> {
    glib::system_data_dirs().iter().find_map(|dir| {
        ["Bliss.bmp", "Bliss.jpg"]
            .iter()
            .map(|name| dir.join("winxp/wallpaper").join(name))
            .find(|path| path.is_file())
    })
}

/// The wallpaper as the desktop shows it, `width` by `height` from the screen's top-left corner
/// (the taskbar is below it): scaled to cover the whole screen, centred, or XP's blue.
fn wallpaper(
    window: &gtk::ApplicationWindow,
    image: Option<&Pixbuf>,
    width: i32,
    height: i32,
) -> Result<cairo::ImageSurface, cairo::Error> {
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, width, height)?;
    let cr = cairo::Context::new(&surface)?;
    let [r, g, b] = BACKGROUND.map(|c| f64::from(c) / 255.0);
    cr.set_source_rgb(r, g, b);
    cr.paint()?;
    let Some(image) = image else {
        return Ok(surface);
    };
    let screen = window
        .surface()
        .and_then(|s| s.display().monitor_at_surface(&s))
        .map_or((width, height), |m| {
            (m.geometry().width(), m.geometry().height())
        });
    let (iw, ih) = (f64::from(image.width()), f64::from(image.height()));
    let scale = (f64::from(screen.0) / iw).max(f64::from(screen.1) / ih);
    cr.translate(
        ((f64::from(screen.0) - iw * scale) / 2.0).round(),
        ((f64::from(screen.1) - ih * scale) / 2.0).round(),
    );
    cr.scale(scale, scale);
    cr.set_source_pixbuf(image, 0.0, 0.0);
    cr.paint()?;
    drop(cr);
    Ok(surface)
}

/// The box icons are renamed in, XP's Edit: hidden until an icon is renamed. Enter renames it,
/// as does the box losing the focus; Escape leaves it as it was.
fn rename_box(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>) -> RenameBox {
    // Its border, then the Edit's margins: 4px either side of the lines, which it centres
    // (it wraps them 8px narrower than the box's inside), and 1px above and below them.
    let edit = RenameBox::new();
    edit.add_css_class("rename");
    edit.set_wrap_mode(gtk::WrapMode::WordChar);
    edit.set_justification(gtk::Justification::Center);
    edit.set_accepts_tab(false);
    edit.set_left_margin(4);
    edit.set_right_margin(4);
    edit.set_top_margin(1);
    edit.set_bottom_margin(1);
    edit.set_visible(false);
    let balloon = Balloon::new(area, true, {
        let area = area.downgrade();
        move || {
            if let Some(area) = area.upgrade() {
                area.grab_focus();
            }
        }
    });
    // XP leaves refused characters out of what's typed or pasted, and says so.
    let refuse = {
        let (state, balloon) = (state.clone(), balloon.clone());
        move || {
            if let Some(r) = state.borrow().rename.as_ref().map(|r| r.rect) {
                let at = (r.x + r.width / 2, r.y + r.height);
                balloon.show(REFUSED_WHY, at, REFUSED_TIME);
            }
        }
    };
    edit.connect_visible_notify({
        let balloon = balloon.clone();
        move |_| balloon.hide()
    });
    edit.buffer().connect_insert_text({
        let (state, refuse) = (state.clone(), refuse.clone());
        move |buffer, at, text| {
            // An icon's own name goes in as it is.
            if state.borrow().rename.is_none() || !text.contains(REFUSED) {
                return;
            }
            buffer.stop_signal_emission_by_name("insert-text");
            buffer.insert(at, &text.replace(REFUSED, ""));
            refuse();
        }
    });
    // Words broken across lines without hyphens, as XP's.
    let whole = gtk::TextTag::builder().insert_hyphens(false).build();
    edit.buffer().tag_table().add(&whole);
    edit.buffer().connect_changed({
        let state = state.clone();
        let (area, edit) = (area.downgrade(), edit.downgrade());
        let balloon = balloon.clone();
        move |buffer| {
            balloon.hide();
            let (Some(area), Some(edit)) = (area.upgrade(), edit.upgrade()) else {
                return;
            };
            let (start, end) = buffer.bounds();
            buffer.apply_tag(&whole, &start, &end);
            let text = buffer.text(&start, &end, false);
            let mut s = state.borrow_mut();
            let Some(rename) = &s.rename else {
                return;
            };
            let Some(i) = s.items.iter().position(|it| it.key == rename.key) else {
                return;
            };
            let layout = area.create_pango_layout(None);
            let rect = s.placed[i].typed_edit_rect(&layout, &text, rename.opened);
            if rect != rename.rect {
                if let Some(rename) = s.rename.as_mut() {
                    rename.rect = rect;
                }
                edit.queue_resize();
            }
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let state = state.clone();
        let area = area.downgrade();
        move |keys, key, _, mods| {
            let command = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK;
            let commit = match key {
                gdk::Key::Return | gdk::Key::KP_Enter => true,
                gdk::Key::Escape => false,
                // Here, as GTK would delete the selection first.
                _ if key.to_unicode().is_some_and(|c| REFUSED.contains(&c))
                    && !mods.intersects(command) =>
                {
                    refuse();
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            };
            if let (Some(area), Some(edit)) = (area.upgrade(), keys.widget().and_downcast()) {
                end_rename(&area, &edit, &state, commit);
                area.grab_focus();
            }
            glib::Propagation::Stop
        }
    });
    edit.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave({
        let state = state.clone();
        let area = area.downgrade();
        move |focus| {
            balloon.hide();
            if let (Some(area), Some(edit)) = (area.upgrade(), focus.widget().and_downcast()) {
                end_rename(&area, &edit, &state, true);
            }
        }
    });
    edit.add_controller(focus);
    edit
}

/// Open the rename box on icon `i`, its whole name selected, as XP's.
fn begin_rename(area: &gtk::DrawingArea, edit: &RenameBox, state: &Rc<RefCell<State>>, i: usize) {
    let (name, rename) = {
        let mut s = state.borrow_mut();
        let item = &s.items[i];
        if !item.renames() {
            return;
        }
        let rect = s.placed[i].edit_rect(&area.create_pango_layout(None), &item.name);
        let rename = Rename {
            key: item.key.clone(),
            rect,
            opened: rect,
            refused: false,
        };
        let name = item.name.clone();
        s.rename = None;
        (name, rename)
    };
    let buffer = edit.buffer();
    buffer.set_text(&name);
    state.borrow_mut().rename = Some(rename);
    // The caret at the end.
    buffer.select_range(&buffer.end_iter(), &buffer.start_iter());
    edit.set_visible(true);
    edit.grab_focus();
    area.queue_draw();
}

/// Close the rename box, renaming the icon's file to what it holds if `commit`.
fn end_rename(area: &gtk::DrawingArea, edit: &RenameBox, state: &Rc<RefCell<State>>, commit: bool) {
    let key = match &state.borrow().rename {
        Some(rename) if !rename.refused => rename.key.clone(),
        _ => return,
    };
    let buffer = edit.buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    let renamed = if !commit {
        Ok(())
    } else if own_names::renames(&key) {
        let mut s = state.borrow_mut();
        if !s.items.iter().any(|it| it.key == key && it.name == text) {
            own_names::rename(&key, &text.replace(['\r', '\n'], ""));
            reload(area, &mut s);
        }
        Ok(())
    } else {
        rename_file(&mut state.borrow_mut(), &key, &text)
    };
    let Err((title, why)) = renamed else {
        state.borrow_mut().rename = None;
        // Moves the focus away, which ends nothing more: the rename is already gone.
        edit.set_visible(false);
        area.queue_draw();
        return;
    };
    // XP leaves the box as it is while it says why not, then starts again, the old name selected.
    if let Some(rename) = state.borrow_mut().rename.as_mut() {
        rename.refused = true;
    }
    let owner = area.root().and_downcast::<gtk::Window>();
    let (area, edit, state) = (area.clone(), edit.clone(), state.clone());
    message_box::file_error(owner.as_ref(), title, &why, move || {
        let i = {
            let mut s = state.borrow_mut();
            s.rename = None;
            s.items.iter().position(|it| it.key == key)
        };
        match i {
            Some(i) => begin_rename(&area, &edit, &state, i),
            None => edit.set_visible(false),
        }
    });
}

/// Rename an icon's file to `text`, as `renamed` does. It keeps its cell. The desktop's watch
/// sees the new name.
fn rename_file(state: &mut State, key: &str, text: &str) -> Result<(), (&'static str, String)> {
    let Some(i) = state.items.iter().position(|it| it.key == key) else {
        return Ok(());
    };
    let item = &state.items[i];
    let Some(file) = &item.file else {
        return Ok(());
    };
    let entry = item.shortcut == Some(Shortcut::Entry);
    if let Some((file, _)) = renamed(file, &item.name, entry, text)? {
        has_new_name(state, key, &file);
    }
    Ok(())
}

/// The file of the icon `key` was renamed, and is `file` now: it keeps its cell.
fn has_new_name(state: &mut State, key: &str, file: &gio::File) {
    let new_key = file_ops::base_name(file);
    if let Some(place) = state.places.remove(key) {
        state.places.insert(new_key.clone(), place);
        save_places(&state.places);
    }
    if let Some(item) = state.items.iter_mut().find(|it| it.key == key) {
        item.key = new_key;
        item.file = Some(file.clone());
    }
}

/// Rename `file`, which shows as `shown` and may be a desktop entry, to `text`, less spaces at
/// either end and dots at its end; to nothing, or to the name it has, it stays as it is. Gives
/// the file and its name if it has a new one, or if it can't have it, XP's message box: its
/// title, and why.
pub fn renamed(
    file: &gio::File,
    shown: &str,
    entry: bool,
    text: &str,
) -> Result<Option<(gio::File, String)>, (&'static str, String)> {
    const TITLE: &str = "Error Renaming File or Folder";
    // Unchanged, it may be one XP couldn't have.
    if shown == text {
        return Ok(None);
    }
    let name = text.replace(['\r', '\n'], "");
    let name = name.trim_start_matches(' ');
    // XP takes it for a name that's only an extension; here it would hide the file.
    if name.starts_with('.') {
        return Err(("Rename", "You must type a file name.".to_owned()));
    }
    let name = name.trim_end_matches([' ', '.']);
    if name.is_empty() || name == shown {
        return Ok(None);
    }
    if name.contains('/') {
        // Typed, it's refused: this was in a launcher's own name.
        return Err((TITLE, CANNOT_CONTAIN.to_owned()));
    }
    let renamed = if entry {
        let to = file
            .parent()
            .map_or_else(desktop_dir, |dir| dir.child(format!("{name}.desktop")));
        rename_entry(file, &to, name).map(|()| to)
    } else {
        file.set_display_name(name, gio::Cancellable::NONE)
    };
    let now = renamed.map_err(|e| (TITLE, cannot_rename(file, shown, &e)))?;
    undo::renamed(undo::Renamed {
        was: file.clone(),
        now: now.clone(),
        old: shown.to_owned(),
        new: name.to_owned(),
        entry,
    });
    Ok(Some((now, name.to_owned())))
}

/// `renamed`, for a file's Properties: on the desktop, its icon keeps its cell.
pub fn rename(
    file: &gio::File,
    shown: &str,
    entry: bool,
    text: &str,
) -> Result<Option<(gio::File, String)>, (&'static str, String)> {
    let new = renamed(file, shown, entry, text)?;
    if let Some((now, _)) = &new {
        replaced(file, now);
    }
    Ok(new)
}

/// A file is another now: on the desktop, its icon keeps its cell.
pub fn replaced(file: &gio::File, now: &gio::File) {
    if let (true, Some((_, state))) = (on_desktop(file), DESKTOP.with_borrow(Clone::clone)) {
        has_new_name(&mut state.borrow_mut(), &file_ops::base_name(file), now);
    }
}

/// XP's words for why a file, shown as `shown`, can't be renamed.
fn cannot_rename(file: &gio::File, shown: &str, e: &glib::Error) -> String {
    log!("cannot rename {}: {e}", file.uri());
    let why = match e.kind::<gio::IOErrorEnum>() {
        Some(gio::IOErrorEnum::Exists) => {
            "A file with the name you specified already exists. Specify a different file name."
        }
        Some(gio::IOErrorEnum::PermissionDenied | gio::IOErrorEnum::ReadOnly) => {
            "Access is denied.\n\nMake sure the disk is not full or write-protected\nand \
             that the file is not currently in use."
        }
        _ => e.message(),
    };
    format!("Cannot rename {shown}: {why}")
}

/// Whether a file is in the desktop's folder.
fn on_desktop(file: &gio::File) -> bool {
    file.parent()
        .is_some_and(|dir| file_ops::real(&dir).equal(&file_ops::real(&desktop_dir())))
}

/// Undo a rename, or give XP's message box: its title, and why. On the desktop, the icon keeps
/// its cell.
pub fn rename_back(renamed: &undo::Renamed) -> Result<(), (&'static str, String)> {
    let undo::Renamed { was, now, .. } = renamed;
    let back = if renamed.entry {
        rename_entry(now, was, &renamed.old)
    } else {
        let flags =
            gio::FileCopyFlags::NOFOLLOW_SYMLINKS | gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE;
        now.move_(was, flags, gio::Cancellable::NONE, None)
    };
    back.map_err(|e| {
        let title = "Error Renaming File or Folder";
        (title, cannot_rename(now, &renamed.new, &e))
    })?;
    if let (true, Some((_, state))) = (on_desktop(was), DESKTOP.with_borrow(Clone::clone)) {
        has_new_name(&mut state.borrow_mut(), &file_ops::base_name(now), was);
    }
    Ok(())
}

/// Rename a desktop entry as XP renames a shortcut: its file to `to`, `NAME.desktop`, and the
/// name in it, which its icon shows.
fn rename_entry(file: &gio::File, to: &gio::File, name: &str) -> Result<(), glib::Error> {
    let moves = !to.equal(file);
    let there = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;
    if moves
        && to
            .query_info("standard::type", there, gio::Cancellable::NONE)
            .is_ok()
    {
        return Err(glib::Error::new(gio::IOErrorEnum::Exists, "File exists"));
    }
    shortcut::save_entry_as(file, to, name)?;
    if moves {
        file.delete(gio::Cancellable::NONE)?;
    }
    Ok(())
}

/// A right-click opens the menu of the icons it selects, or of the desktop, as XP's does: a
/// press on an icon that isn't selected selects it alone, one away from the icons clears the
/// selection, and the menu opens when the button is let go.
fn add_menus(area: &gtk::DrawingArea, edit: &RenameBox, state: &Rc<RefCell<State>>) {
    let click = gtk::GestureClick::builder().button(3).build();
    click.connect_pressed({
        let state = state.clone();
        move |gesture, _, x, y| {
            let area = gesture.widget().expect("gesture without a widget");
            area.grab_focus();
            let mut s = state.borrow_mut();
            if let Some(timer) = s.rename_timer.take() {
                timer.remove();
            }
            (s.click_rename, s.pending) = (None, None);
            match hit(&s, x, y) {
                Some(i) => {
                    if !s.selected.contains(&i) {
                        s.selected = BTreeSet::from([i]);
                        s.anchor = Some(i);
                    }
                    s.focused = Some(i);
                }
                None => s.selected.clear(),
            }
            area.queue_draw();
        }
    });
    click.connect_released({
        let (area, edit, state) = (area.clone(), edit.clone(), state.clone());
        move |_, _, x, y| {
            let i = {
                let s = state.borrow();
                s.focused.filter(|i| s.selected.contains(i))
            };
            open_menu(&area, &edit, &state, i, (x, y), false);
        }
    });
    area.add_controller(click);
}

/// Shift+F10 and the Menu key: the focused icon's menu if it's selected, else the first
/// selected one's, at the middle of its icon; with none selected, the desktop's at its corner.
fn open_menu_by_key(area: &gtk::DrawingArea, edit: &RenameBox, state: &Rc<RefCell<State>>) {
    let (i, (x, y)) = {
        let s = state.borrow();
        let i = s
            .focused
            .filter(|i| s.selected.contains(i))
            .or_else(|| s.selected.first().copied());
        (i, i.map_or((0, 0), |i| s.placed[i].menu_point()))
    };
    open_menu(area, edit, state, i, (x.into(), y.into()), true);
}

/// Icon `i`'s menu, for the selection, or the desktop's, its top-left corner at `at`.
fn open_menu(
    area: &gtk::DrawingArea,
    edit: &RenameBox,
    state: &Rc<RefCell<State>>,
    i: Option<usize>,
    at: (f64, f64),
    keyboard: bool,
) {
    let entries = match i {
        Some(i) => icon_menu(area, edit, state, &state.borrow(), i),
        None => desktop_menu(area, edit, state, at),
    };
    popup_menu::popup_at(area, (0, 0), at.0, at.1, entries, keyboard);
}

/// The desktop's own menu, XP's items (`xp.sh probe items`), opened at `at`. XP's Properties are
/// the display's, still to come, whose Customize Desktop opens Desktop Items; ours opens that.
fn desktop_menu(
    area: &gtk::DrawingArea,
    edit: &RenameBox,
    state: &Rc<RefCell<State>>,
    at: (f64, f64),
) -> Vec<Entry> {
    let item =
        |label, enabled, action: Box<dyn Fn()>| Entry::Item(MenuItem::new(label, enabled, action));
    let off = |label| item(label, false, Box::new(|| {}));
    let View {
        auto_arrange: auto,
        align,
        hidden,
        sorted,
        ..
    } = state.borrow().view;
    let by = |label, column| {
        let (area, state) = (area.clone(), state.clone());
        Entry::Item(MenuItem {
            bullet: auto && !hidden && sorted == column,
            ..MenuItem::new(label, !hidden, move || {
                arrange_by(&area, &mut state.borrow_mut(), column);
            })
        })
    };
    let toggle = |label, checked, enabled, toggle: fn(&gtk::DrawingArea, &mut State)| {
        let (area, state) = (area.clone(), state.clone());
        Entry::Item(MenuItem {
            checked,
            ..MenuItem::new(label, enabled, move || {
                toggle(&area, &mut state.borrow_mut())
            })
        })
    };
    let refresh: Box<dyn Fn()> = Box::new({
        let (area, state) = (area.clone(), state.clone());
        move || reload(&area, &mut state.borrow_mut())
    });
    let mut entries = vec![
        Entry::Item(MenuItem::submenu(
            "Arrange _Icons By",
            true,
            vec![
                by("_Name", Column::Name),
                by("_Size", Column::Size),
                by("_Type", Column::Type),
                by("_Modified", Column::Modified),
                Entry::Separator,
                off("Show in _Groups"),
                // XP grays and unchecks these while the icons are hidden.
                toggle(
                    "_Auto Arrange",
                    auto && !hidden,
                    !hidden,
                    toggle_auto_arrange,
                ),
                toggle("A_lign to Grid", align && !hidden, !hidden, toggle_align),
                Entry::Separator,
                toggle("Show _Desktop Icons", !hidden, true, toggle_icons),
                off("Lock Web _Items on Desktop"),
                off("_Run Desktop Cleanup Wizard"),
            ],
        )),
        item("R_efresh", true, refresh),
        Entry::Separator,
        item("_Paste", file_clipboard::has_files(&area.clipboard()), {
            let (area, state) = (area.clone(), state.clone());
            Box::new(move || paste(&area, &state, Target::Folder(desktop_dir()), Some(at)))
        }),
        // Not for cut files, as in XP.
        item(
            "Paste _Shortcut",
            file_clipboard::has_files(&area.clipboard()) && state.borrow().cut.is_empty(),
            {
                let (area, state) = (area.clone(), state.clone());
                Box::new(move || paste_shortcut(&area, &state, at))
            },
        ),
    ];
    if let Some(label) = undo::label() {
        let area = area.clone();
        entries.push(Entry::Item(MenuItem {
            accel: Some("Ctrl+Z"),
            ..MenuItem::new(label, true, move || undo_last(&area))
        }));
    }
    entries.extend([
        Entry::Separator,
        Entry::Item(MenuItem::submenu(
            "Ne_w",
            true,
            new_menu(area, edit, state, at),
        )),
        Entry::Separator,
        item("P_roperties", true, {
            let area = area.clone();
            Box::new(move || {
                let window = area.root().and_downcast::<gtk::Window>();
                if let Some(app) = window.and_then(|w| w.application()) {
                    desktop_items::open(&app);
                }
            })
        }),
    ]);
    entries
}

/// The New submenu: a folder, a shortcut by XP's Create Shortcut wizard, then a file from each of the templates folder's files, by name, as XP lists its `ShellNew` types.
fn new_menu(
    area: &gtk::DrawingArea,
    edit: &RenameBox,
    state: &Rc<RefCell<State>>,
    at: (f64, f64),
) -> Vec<Entry> {
    let new = |label: String, icon: gio::Icon, make: Box<dyn Fn() -> Option<gio::File>>| {
        let (area, edit, state) = (area.clone(), edit.clone(), state.clone());
        Entry::Item(MenuItem {
            icon: Some(icon),
            ..MenuItem::new(label, true, move || {
                if let Some(file) = make() {
                    created(&area, &edit, &state, &file, at);
                }
            })
        })
    };
    let mut entries = vec![
        new(
            "_Folder".into(),
            themed("folder"),
            Box::new(|| {
                let file = new_file(&desktop_dir(), "New Folder", "");
                file.make_directory(None::<&gio::Cancellable>)
                    .map_err(|e| log!("cannot make {}: {e}", file.uri()))
                    .ok()
                    .map(|()| file)
            }),
        ),
        Entry::Item(MenuItem {
            icon: Some(themed("emblem-symbolic-link")),
            ..MenuItem::new("_Shortcut", true, {
                let (area, state) = (area.clone(), state.clone());
                move || new_shortcut(&area, &state, at)
            })
        }),
    ];
    let templates = templates();
    if !templates.is_empty() {
        entries.push(Entry::Separator);
    }
    for (template, info) in templates {
        let name = info.display_name();
        let (stem, ext) = name
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map_or((name.as_str(), String::new()), |(stem, ext)| {
                (stem, format!(".{ext}"))
            });
        let label = stem.replace('_', "__");
        let stem = format!("New {stem}");
        // By its name: GIO calls an empty file, as XP's templates are, a zero-size one.
        let (content_type, _) = gio::content_type_guess(Some(name.as_str()), None);
        let icon = file_icon(gio::content_type_get_icon(&content_type));
        entries.push(new(
            label,
            icon,
            Box::new(move || {
                let file = new_file(&desktop_dir(), &stem, &ext);
                template
                    .copy(
                        &file,
                        gio::FileCopyFlags::NONE,
                        None::<&gio::Cancellable>,
                        None,
                    )
                    .map_err(|e| log!("cannot make {}: {e}", file.uri()))
                    .ok()
                    .map(|()| file)
            }),
        ));
    }
    entries
}

/// The templates folder's files, by name: what the New submenu makes besides folders.
fn templates() -> Vec<(gio::File, gio::FileInfo)> {
    let Some(dir) = glib::user_special_dir(glib::UserDirectory::Templates) else {
        return Vec::new();
    };
    let dir = gio::File::for_path(dir);
    let Ok(entries) = dir.enumerate_children(
        "standard::*",
        gio::FileQueryInfoFlags::NONE,
        None::<&gio::Cancellable>,
    ) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|info| {
            !info.is_hidden() && !info.is_backup() && info.file_type() == gio::FileType::Regular
        })
        .map(|info| (dir.child(info.name()), info))
        .collect();
    files.sort_by(|(_, a), (_, b)| logical_cmp(&a.display_name(), &b.display_name()));
    files
}

/// A file in the folder `dir` named `stem` and `ext` that isn't there yet, numbered as XP
/// numbers them: "New Folder", "New Folder (2)", "New Folder (3)" ...
pub fn new_file(dir: &gio::File, stem: &str, ext: &str) -> gio::File {
    let name = |n: u32| match n {
        1 => format!("{stem}{ext}"),
        n => format!("{stem} ({n}){ext}"),
    };
    (1..)
        .map(|n| dir.child(name(n)))
        .find(|file| !file.query_exists(None::<&gio::Cancellable>))
        .unwrap_or_else(|| dir.child(name(1)))
}

/// A new icon's file was made from the menu opened at `at`: XP renames it.
fn created(
    area: &gtk::DrawingArea,
    edit: &RenameBox,
    state: &Rc<RefCell<State>>,
    file: &gio::File,
    at: (f64, f64),
) {
    let i = place_new(area, &mut state.borrow_mut(), file, at);
    // Not while the icons are hidden.
    if let Some(i) = i.filter(|_| !state.borrow().view.hidden) {
        begin_rename(area, edit, state, i);
    }
}

/// Show the icon of a file just made from the menu opened at `at`: XP puts its top-left corner
/// there, or it in the cell nearest that, pushing other icons on (or with Auto Arrange on, last),
/// and selects it alone.
fn place_new(
    area: &gtk::DrawingArea,
    state: &mut State,
    file: &gio::File,
    at: (f64, f64),
) -> Option<usize> {
    let key = file.basename()?.to_string_lossy().into_owned();
    reload(area, state);
    let &i = select_named(state, std::iter::once(&key)).first()?;
    put_by_hand(state);
    settle(state, &[(i, icon_at(at))], &[i]);
    area.queue_draw();
    Some(i)
}

/// Where XP puts an icon at a menu's point: its picture's top-left corner there.
fn icon_at(at: (f64, f64)) -> Place {
    (at.0 as i32 - ICON_X, at.1 as i32 - ICON_Y)
}

/// New's Shortcut: an empty "New Shortcut" on the desktop at once, and the wizard, whose shortcut
/// takes its place, or that of the shortcut it replaces.
fn new_shortcut(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>, at: (f64, f64)) {
    let Some(window) = area.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let file = new_file(&desktop_dir(), "New Shortcut", "");
    if let Err(e) = file.create(gio::FileCreateFlags::NONE, gio::Cancellable::NONE) {
        log!("cannot make {}: {e}", file.uri());
        return;
    }
    let Some(i) = place_new(area, &mut state.borrow_mut(), &file, at) else {
        return;
    };
    let placeholder = state.borrow().items[i].key.clone();
    let (area, state) = (area.clone(), state.clone());
    shortcut_wizard::open(&window, file, move |key| {
        let mut s = state.borrow_mut();
        let replaced = s.items.iter().any(|it| it.key == key);
        if let Some(place) = s.places.remove(&placeholder).filter(|_| !replaced) {
            s.places.insert(key.to_owned(), place);
            save_places(&s.places);
            // It stays selected, if it was.
            if let Some(item) = s.items.iter_mut().find(|it| it.key == placeholder) {
                item.key = key.to_owned();
            }
        }
        reload(&area, &mut s);
    });
}

/// The menu of the selected icons, from icon `i`, the one clicked: XP's items for its kind
/// (`xp.sh probe items`), with Sharing and Security left out when several are selected, as
/// XP does, and Paste on what takes files while the clipboard holds some. A shortcut's has the
/// items of what it leads to above a file's. What's grayed is still to come.
///
/// With icons of XP's own among several (`tools/selection-menus`), the menu is one of theirs: the
/// clicked one's, or the first's when a file was clicked. It has no Send To or Cut, Copy only when
/// all can be copied (not My Computer or the Recycle Bin), and Delete and Rename only without the
/// Recycle Bin.
fn icon_menu(
    area: &gtk::DrawingArea,
    edit: &RenameBox,
    state: &Rc<RefCell<State>>,
    s: &State,
    i: usize,
) -> Vec<Entry> {
    let item =
        |label, enabled, action: Box<dyn Fn()>| Entry::Item(MenuItem::new(label, enabled, action));
    let off = |label| item(label, false, Box::new(|| {}));
    // Whose verbs show.
    let own = |j: &usize| s.items[*j].file.is_none();
    let lead = Some(i)
        .filter(own)
        .or_else(|| s.selected.iter().copied().find(own))
        .unwrap_or(i);
    let opens = |icons: Vec<Opening>| {
        let area = area.clone();
        move || open(&area, icons.clone())
    };
    let explored = (s.selected.iter().map(|&j| &s.items[j]))
        .filter(|it| it.explores())
        .map(Item::opening)
        .collect();
    let explore = item("E_xplore", true, Box::new(opens(explored)));
    let selected = s.selected.iter().map(|&j| s.items[j].opening()).collect();
    let open = Entry::Item(MenuItem {
        default: true,
        ..MenuItem::new("_Open", true, opens(selected))
    });
    let delete = item(
        "_Delete",
        true,
        Box::new({
            let (area, state) = (area.clone(), state.clone());
            move || delete(&area, &state, false)
        }),
    );
    let key = s.items[i].key.clone();
    let rename = item(
        "Rena_me",
        s.items[i].renames(),
        Box::new({
            let (area, edit, state) = (area.clone(), edit.clone(), state.clone());
            move || {
                let i = state.borrow().items.iter().position(|it| it.key == key);
                if let Some(i) = i {
                    begin_rename(&area, &edit, &state, i);
                }
            }
        }),
    );
    let to_clipboard = |label, cut| {
        let (area, state) = (area.clone(), state.clone());
        item(
            label,
            true,
            Box::new(move || cut_or_copy(&area, &mut state.borrow_mut(), cut)),
        )
    };
    let paste_here = s.items[lead]
        .target
        .clone()
        .filter(|target| match target {
            Target::Folder(_) | Target::Program(_) => file_clipboard::has_files(&area.clipboard()),
            Target::Nowhere => false,
            // XP's Recycle Bin takes only cut files.
            Target::Trash => !s.cut.is_empty(),
        })
        .map(|target| {
            let (area, state) = (area.clone(), state.clone());
            item(
                "_Paste",
                true,
                Box::new(move || paste(&area, &state, target.clone(), None)),
            )
        });
    let create = item("Create _Shortcut", true, {
        let (area, state) = (area.clone(), state.clone());
        Box::new(move || create_shortcuts(&area, &mut state.borrow_mut(), true))
    });
    let empty_bin = || {
        let area = area.clone();
        item(
            "Empty Recycle _Bin",
            recycle_bin::is_full(),
            Box::new(move || {
                if let Some(window) = area.root().and_downcast::<gtk::Window>() {
                    glib::spawn_future_local(async move { recycle_bin::empty(&window).await });
                }
            }),
        )
    };
    let mut entries = vec![open];
    match s.items[lead].key.as_str() {
        own @ (MY_DOCUMENTS | MY_COMPUTER | MY_NETWORK_PLACES | RECYCLE_BIN) => {
            entries.push(explore);
            match own {
                MY_NETWORK_PLACES => entries.push(off("Search for _Computers...")),
                MY_DOCUMENTS => entries.push(off("S_earch...")),
                MY_COMPUTER => entries.extend([off("S_earch..."), off("Mana_ge")]),
                _ => entries.push(empty_bin()),
            }
            if matches!(own, MY_COMPUTER | MY_NETWORK_PLACES) && s.selected.len() == 1 {
                entries.extend([
                    Entry::Separator,
                    off("Map _Network Drive..."),
                    off("D_isconnect Network Drive..."),
                ]);
            }
            let chosen = || s.selected.iter().map(|&j| &s.items[j]);
            let copy = chosen()
                .all(|it| source(it).is_some())
                .then(|| to_clipboard("_Copy", false));
            if copy.is_some() || paste_here.is_some() {
                entries.push(Entry::Separator);
                entries.extend(copy.into_iter().chain(paste_here));
            }
            entries.extend([Entry::Separator, create]);
            if chosen().all(Item::renames) {
                entries.extend([delete, rename]);
            }
        }
        _ => {
            let it = &s.items[i];
            match (&it.target, it.place) {
                (Some(Target::Program(app)), _) => {
                    entries.extend(program_entries(area, app, it));
                }
                (_, Some(MY_COMPUTER)) => entries.extend([
                    explore,
                    off("S_earch..."),
                    off("Mana_ge"),
                    Entry::Separator,
                    off("Map _Network Drive..."),
                    off("D_isconnect Network Drive..."),
                ]),
                (_, Some(MY_NETWORK_PLACES)) => entries.extend([
                    explore,
                    off("Search for _Computers..."),
                    Entry::Separator,
                    off("Map _Network Drive..."),
                    off("D_isconnect Network Drive..."),
                ]),
                (Some(Target::Trash), _) => {
                    entries.extend([explore, empty_bin()]);
                }
                (Some(Target::Folder(_)), _) => {
                    entries.extend([explore, off("S_earch...")]);
                    if it.folder && s.selected.len() == 1 {
                        entries.extend([Entry::Separator, off("S_haring and Security...")]);
                    }
                }
                _ => entries = type_entries(area, s, i),
            }
            entries.push(Entry::Separator);
            entries.extend([
                Entry::Item(MenuItem::submenu("Se_nd To", true, send_to(area, state, s))),
                Entry::Separator,
                to_clipboard("Cu_t", true),
                to_clipboard("_Copy", false),
            ]);
            entries.extend(paste_here);
            entries.extend([Entry::Separator, create, delete, rename]);
        }
    }
    let files = properties_of(s, Some(i));
    let properties = item(
        "P_roperties",
        files.is_some(),
        Box::new({
            let area = area.clone();
            move || show_properties(&area, files.as_deref())
        }),
    );
    entries.extend([Entry::Separator, properties]);
    entries
}

/// The selected files, for their Properties, `first` or else the focused one first: XP titles
/// the dialog after it. None if these have none yet: XP's own icons.
fn properties_of(s: &State, first: Option<usize>) -> Option<Vec<gio::File>> {
    let first = first.or(s.focused).filter(|i| s.selected.contains(i));
    let rest = s.selected.iter().copied().filter(|&i| Some(i) != first);
    let items: Vec<&Item> = first.into_iter().chain(rest).map(|i| &s.items[i]).collect();
    let files: Option<Vec<_>> = items.iter().map(|item| item.file.clone()).collect();
    files.filter(|files| !files.is_empty())
}

fn show_properties(area: &gtk::DrawingArea, files: Option<&[gio::File]>) {
    let window = area.root().and_downcast::<gtk::Window>();
    if let (Some(files), Some(app)) = (files, window.and_then(|w| w.application())) {
        file_properties::open(&app, files);
    }
}

/// What a program's shortcut has besides Open. As in XP, only the one clicked takes them, however
/// many are selected.
fn program_entries(
    area: &gtk::DrawingArea,
    app: &gio_unix::DesktopAppInfo,
    item: &Item,
) -> Vec<Entry> {
    let run = {
        let (area, app) = (area.clone(), app.clone());
        move || {
            let window = area.root().and_downcast::<gtk::Window>();
            run_as::open(window.as_ref(), &app);
        }
    };
    let mut entries = vec![Entry::Item(MenuItem::new("Run _as...", true, run))];
    if let Some(path) = item.file.as_ref().and_then(|f| f.path()) {
        let label = if pins::is_pinned(&path) {
            "Unp_in from Start menu"
        } else {
            "P_in to Start menu"
        };
        let toggle = move || pins::toggle(&path);
        entries.push(Entry::Item(MenuItem::new(label, true, toggle)));
    }
    entries
}

/// Send To's submenu, for the selected icons' files: a ZIP file, the desktop, a mail message, My
/// Documents and what's in Send To's own folder, all by name, then the drives that can be taken
/// out.
fn send_to(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>, s: &State) -> Vec<Entry> {
    let chosen: Vec<&Item> = in_order(s).into_iter().map(|i| &s.items[i]).collect();
    let files: Vec<gio::File> = chosen.iter().filter_map(|i| i.file.clone()).collect();
    let window = {
        let area = area.clone();
        move || area.root().and_downcast::<gtk::Window>()
    };
    let zip = {
        let (window, files) = (window.clone(), files.clone());
        move || {
            if let Some(window) = window() {
                let files = files.clone();
                glib::spawn_future_local(async move { zip_folder::send(&window, &files).await });
            }
        }
    };
    let link = {
        let (area, state) = (area.clone(), state.clone());
        move || create_shortcuts(&area, &mut state.borrow_mut(), false)
    };
    let sent: Vec<mail::Sent> = chosen.iter().filter_map(|item| item.sent()).collect();
    let mails = !sent.is_empty();
    let mail = move || {
        if let Some(window) = window() {
            let sent = sent.clone();
            glib::spawn_future_local(async move { mail::send(&window, sent).await });
        }
    };
    let documents = {
        let (area, files) = (area.clone(), files.clone());
        move || run_job(&area, files.clone(), Job::Copy(documents_dir()))
    };
    let recipient = gio::ThemedIcon::from_names(&["winxp-mail-recipient", "mail-message-new"]);
    let own = |name: &str, icon: gio::Icon, action: Box<dyn Fn()>| {
        let item = MenuItem {
            action,
            ..target_item(name, Some(icon))
        };
        (name.to_owned(), item)
    };
    let mut named = send_to_folder(area, &send_to_dir(), &files);
    let mut mail = own("Mail Recipient", recipient.upcast(), Box::new(mail));
    mail.1.enabled = mails;
    named.extend([
        own(
            "Compressed (zipped) Folder",
            themed("application-zip"),
            Box::new(zip),
        ),
        own(
            "Desktop (create shortcut)",
            themed("user-desktop"),
            Box::new(link),
        ),
        mail,
        own(
            &own_names::name(MY_DOCUMENTS),
            own_icons::icon("folder-documents"),
            Box::new(documents),
        ),
    ]);
    named.sort_by(|(a, _), (b, _)| logical_cmp(a, b));
    let drives = removable_drives().into_iter().map(|volume| {
        let (area, files) = (area.clone(), files.clone());
        let (name, icon) = (volume.name(), file_icon(volume.icon()));
        MenuItem {
            action: Box::new(move || send_to_drive(&area, &volume, files.clone())),
            ..target_item(&name, Some(icon))
        }
    });
    named
        .into_iter()
        .map(|(_, item)| item)
        .chain(drives)
        .map(Entry::Item)
        .collect()
}

/// An item of Send To's, that does nothing yet.
fn target_item(name: &str, icon: Option<gio::Icon>) -> MenuItem {
    MenuItem {
        icon,
        icon_room: 25,
        tall: true,
        ..MenuItem::new(name.replace('_', "__"), true, || {})
    }
}

/// Send To's own folder, where the user puts shortcuts to send to. Always there, as XP's.
pub fn send_to_dir() -> gio::File {
    let dir = crate::config_path("SendTo");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log!("cannot make {}: {e}", dir.display());
    }
    gio::File::for_path(dir)
}

/// What files can be sent to in `dir`, by name: a shortcut to a folder, which gets copies, one to
/// a program, which opens them, and a folder of more, in a submenu. A shortcut to what's gone is
/// there too, and says so, as XP's; other files aren't.
fn send_to_folder(
    area: &gtk::DrawingArea,
    dir: &gio::File,
    files: &[gio::File],
) -> Vec<(String, MenuItem)> {
    let entries = dir.enumerate_children(
        LISTED,
        gio::FileQueryInfoFlags::NONE,
        None::<&gio::Cancellable>,
    );
    let entries = match entries {
        Ok(entries) => entries,
        Err(e) => {
            log!("cannot read {}: {e}", dir.uri());
            return Vec::new();
        }
    };
    let mut found: Vec<(String, MenuItem)> = entries
        .filter_map(Result::ok)
        .filter(|info| !info.is_hidden() && !info.is_backup())
        .filter_map(|info| file_item(&dir.child(info.name()), &info))
        .filter_map(|item| {
            let (area, files) = (area.clone(), files.to_vec());
            let plain = target_item(&item.name, Some(item.icon.clone()));
            let action: Box<dyn Fn()> = match item.target.clone() {
                Some(Target::Folder(dir)) if item.folder => {
                    let mut inside: Vec<Entry> = send_to_folder(&area, &dir, &files)
                        .into_iter()
                        .map(|(_, item)| Entry::Item(item))
                        .collect();
                    if inside.is_empty() {
                        inside.push(Entry::Item(MenuItem {
                            enabled: false,
                            // Its menu is 103px wide in XP.
                            icon_room: 37,
                            ..target_item("(Empty)", None)
                        }));
                    }
                    let folder = MenuItem {
                        submenu: Some(inside),
                        ..plain
                    };
                    return Some((item.name, folder));
                }
                Some(Target::Folder(dir)) => {
                    Box::new(move || run_job(&area, files.clone(), Job::Copy(dir.clone())))
                }
                Some(Target::Program(app)) => {
                    Box::new(move || crate::usage::open_with(&app, &files))
                }
                Some(Target::Trash) => {
                    Box::new(move || run_job(&area, files.clone(), Job::Recycle))
                }
                _ => {
                    item.file.as_ref().and_then(shortcut::gone)?;
                    let gone = item.opening();
                    Box::new(move || open(&area, vec![gone.clone()]))
                }
            };
            Some((item.name, MenuItem { action, ..plain }))
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| logical_cmp(a, b));
    found
}

/// The drives whose disks can be taken out, but for optical ones, which can't be copied to.
fn removable_drives() -> Vec<gio::Volume> {
    let optical = |volume: &gio::Volume| {
        volume
            .identifier(gio::VOLUME_IDENTIFIER_KIND_UNIX_DEVICE)
            .is_some_and(|device| device.starts_with("/dev/sr"))
    };
    let mut volumes = gio::VolumeMonitor::get().volumes();
    volumes.retain(|v| v.drive().is_some_and(|d| d.is_removable()) && !optical(v));
    volumes
}

/// Copy `files` to the drive `volume`, mounted first if it isn't.
fn send_to_drive(area: &gtk::DrawingArea, volume: &gio::Volume, files: Vec<gio::File>) {
    let (area, volume) = (area.clone(), volume.clone());
    glib::spawn_future_local(async move {
        let Some(window) = area.root().and_downcast::<gtk::Window>() else {
            return;
        };
        if volume.get_mount().is_none() {
            let ask = gtk::MountOperation::new(Some(&window));
            let mounted = volume.mount_future(gio::MountMountFlags::NONE, Some(&ask));
            if let Err(e) = mounted.await {
                log!("cannot mount {}: {e}", volume.name());
                let title = "Error Copying File or Folder";
                message_box::file_error_shown(&window, title, &file_ops::why(&e)).await;
                return;
            }
        }
        if let Some(mount) = volume.get_mount() {
            run_job(&area, files, Job::Copy(mount.default_location()));
        }
    });
}

/// The top of the menu of the selected icons, from file `i`, the one clicked: Open and its type's
/// other verbs, then Open With, with a submenu when more than one program opens the type. Each
/// takes all that's selected, as XP: Edit and Print by each file's own type.
fn type_entries(area: &gtk::DrawingArea, s: &State, i: usize) -> Vec<Entry> {
    let file = |item: &Item| match &item.open {
        // Not a web address, a program's to open.
        Open::Uri(uri) => Some(gio::File::for_uri(uri)).filter(|f| f.path().is_some()),
        _ => None,
    };
    let entry = |label: &str, icons: Vec<Opening>| {
        let (area, enabled) = (area.clone(), !icons.is_empty());
        MenuItem::new(label, enabled, move || open(&area, icons.clone()))
    };
    // What the selected files open as, those that `how` does anything with.
    let each = |how: &dyn Fn(gio::File) -> Option<Open>| -> Vec<Opening> {
        s.selected
            .iter()
            .filter_map(|&j| {
                let item = &s.items[j];
                Some(Opening {
                    open: how(file(item)?)?,
                    ..item.opening()
                })
            })
            .collect()
    };
    let kind =
        file(&s.items[i]).map_or("application/octet-stream".into(), |f| file_types::kind(&f));
    let verbs = file_types::verbs(&kind);
    let guarded = file(&s.items[i]).is_some_and(|f| file_types::guarded(&f).is_some());
    let all = s.selected.iter().map(|&j| s.items[j].opening()).collect();
    let mut entries = vec![Entry::Item(MenuItem {
        default: true,
        ..entry(if guarded { "Open Wit_h..." } else { verbs.open }, all)
    })];
    // XP offers nothing else for one of the system's.
    if guarded {
        return entries;
    }
    entries.extend(verbs.others.iter().map(|verb| {
        Entry::Item(match verb {
            Verb::Edit => entry(
                "_Edit",
                each(&|f| Some(Open::With(file_types::editor(&file_types::kind(&f))?, f))),
            ),
            Verb::Print => entry("_Print", each(&|f| Some(Open::Print(f)))),
        })
    }));
    let zip = file(&s.items[i])
        .and_then(|f| f.path())
        .filter(|_| file_types::is_zip(&kind));
    if let Some(zip) = &zip {
        let (area, path) = (area.clone(), zip.clone());
        entries.extend([
            Entry::Item(MenuItem::new("S_earch...", false, || {})),
            Entry::Item(entry("E_xplore", vec![s.items[i].opening()])),
            Entry::Separator,
            Entry::Item(MenuItem::new("Extract _All...", true, move || {
                if let Some(window) = area.root().and_downcast::<gtk::Window>() {
                    extraction_wizard::open(&window, path.clone());
                }
            })),
        ]);
    }
    let programs = file_types::programs(&kind);
    if verbs.apart && !programs.is_empty() {
        entries.push(Entry::Separator);
    }
    let chosen: Vec<_> = (s.selected.iter().filter(|&&j| j != i))
        .filter_map(|&j| file(&s.items[j]))
        .collect();
    let first = file(&s.items[i]);
    let choose = |label| {
        let files: Vec<_> = first.iter().chain(&chosen).cloned().collect();
        let area = area.clone();
        Entry::Item(MenuItem::new(label, !files.is_empty(), move || {
            let window = area.root().and_downcast::<gtk::Window>();
            open_with::choose(window.as_ref(), files.clone());
        }))
    };
    match programs.len() {
        // XP's Open asks, for a type nobody knows. A ZIP file's it knows itself.
        0 if zip.is_none() => {}
        0 => entries.push(choose("Open Wit_h...")),
        1 => entries.push(choose("Open Wit_h...")),
        _ => {
            let mut submenu: Vec<_> = programs
                .into_iter()
                .map(|app| {
                    let label = app.name().replace('_', "__");
                    let icon = app
                        .icon()
                        .unwrap_or_else(|| themed("application-x-executable"));
                    Entry::Item(MenuItem {
                        icon: Some(icon),
                        icon_room: 15,
                        ..entry(&label, each(&|f| Some(Open::With(app.clone(), f))))
                    })
                })
                .collect();
            submenu.extend([Entry::Separator, choose("_Choose Program...")]);
            entries.push(Entry::Item(MenuItem::submenu("Open Wit_h", true, submenu)));
        }
    }
    entries
}

/// A press away from the icons starts a rubber band, which selects the icons it touches.
fn add_band(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>) {
    let band = gtk::GestureDrag::new();
    band.connect_drag_begin({
        let state = state.clone();
        move |_, x, y| {
            let mut s = state.borrow_mut();
            if !s.view.hidden && hit(&s, x, y).is_none() {
                s.band = Some(Band {
                    from: (x, y),
                    to: (x, y),
                    touched: BTreeSet::new(),
                });
            }
        }
    });
    band.connect_drag_update({
        let state = state.clone();
        move |gesture, dx, dy| {
            let mut s = state.borrow_mut();
            let Some((x, y)) = s.band.as_ref().map(|b| b.from) else {
                return;
            };
            let ctrl = gesture
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            s.stretch_band((x + dx, y + dy), ctrl);
            if let Some(area) = gesture.widget() {
                area.queue_draw();
            }
        }
    });
    band.connect_drag_end({
        let state = state.clone();
        move |gesture, _, _| {
            if state.borrow_mut().band.take().is_some()
                && let Some(area) = gesture.widget()
            {
                area.queue_draw();
            }
        }
    });
    area.add_controller(band);
}

/// Reload the icons when the desktop folder or the Recycle Bin changes.
fn watch(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>) {
    let mut monitors = Vec::new();
    // Of the Recycle Bin only its icon shows, and emptying it changes it once an item: those
    // changes are read together, not to hold up the emptying.
    for (dir, together) in [(desktop_dir(), false), (recycle_bin::dir(), true)] {
        match dir.monitor_directory(
            gio::FileMonitorFlags::WATCH_MOVES,
            None::<&gio::Cancellable>,
        ) {
            Ok(monitor) => {
                let area = area.downgrade();
                let state = Rc::downgrade(state);
                let read = move || {
                    if let (Some(area), Some(state)) = (area.upgrade(), state.upgrade()) {
                        reload(&area, &mut state.borrow_mut());
                    }
                };
                let waiting = Rc::new(std::cell::Cell::new(false));
                monitor.connect_changed(move |_, _, _, _| {
                    if !together {
                        read();
                    } else if !waiting.replace(true) {
                        let (read, waiting) = (read.clone(), waiting.clone());
                        glib::timeout_add_local_once(Duration::from_millis(50), move || {
                            waiting.set(false);
                            read();
                        });
                    }
                });
                monitors.push(monitor);
            }
            Err(e) => log!("cannot watch {}: {e}", dir.uri()),
        }
    }
    state.borrow_mut()._monitors = monitors;
    // Starting it takes a while too: not while the session starts.
    let state = Rc::downgrade(state);
    glib::timeout_add_local_once(Duration::from_secs(2), move || {
        if let Some(state) = state.upgrade() {
            state.borrow_mut()._drives = Some(gio::VolumeMonitor::get());
        }
    });
}

/// The folder My Documents shows.
pub fn documents_dir() -> gio::File {
    glib::user_special_dir(glib::UserDirectory::Documents).map_or_else(
        || gio::File::for_uri(&crate::home_uri()),
        gio::File::for_path,
    )
}

pub fn desktop_dir() -> gio::File {
    let path = glib::user_special_dir(glib::UserDirectory::Desktop)
        .unwrap_or_else(|| glib::home_dir().join("Desktop"));
    gio::File::for_path(path)
}

/// Read the icons again, keeping the selection, the focus and a drag on the same ones.
fn reload(area: &gtk::DrawingArea, state: &mut State) {
    let key = |i: usize| state.items[i].key.clone();
    let selected: Vec<String> = state.selected.iter().map(|&i| key(i)).collect();
    let (focused, anchor) = (state.focused.map(key), state.anchor.map(key));
    state.items = items();
    bind_hot_keys(&state.items);
    let index = |k: &String| state.items.iter().position(|i| &i.key == k);
    state.selected = selected.iter().filter_map(index).collect();
    state.focused = focused.as_ref().and_then(index);
    state.anchor = anchor.as_ref().and_then(index);
    if state.selected.is_empty() {
        // The icons dragged are gone.
        state.drag.take_if(|drag| drag.from.is_some());
    }
    state.pending = None;
    state.hover = None;
    if let Some(band) = state.band.as_mut() {
        band.touched.clear();
    }
    let theme = gtk::IconTheme::for_display(&area.display());
    state.pixbufs = state
        .items
        .iter()
        .map(|i| pixbuf(&theme, &i.icon, ICON_SIZE))
        .collect();
    state.arrow = pixbuf(&theme, &themed("emblem-symbolic-link"), ICON_SIZE);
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

/// XP's own icons that show, then the desktop folder's, folders first, each by name (StrCmpLogicalW).
fn items() -> Vec<Item> {
    let documents = documents_dir();
    let mut items = vec![
        Item {
            key: MY_DOCUMENTS.into(),
            name: own_names::name(MY_DOCUMENTS),
            icon: own_icons::icon("folder-documents"),
            open: Open::Uri(documents.uri().into()),
            folder: true,
            shortcut: None,
            place: Some(MY_DOCUMENTS),
            file: None,
            target: Some(Target::Folder(documents)),
            info: None,
        },
        Item {
            key: MY_COMPUTER.into(),
            name: own_names::name(MY_COMPUTER),
            icon: own_icons::icon("computer"),
            open: Open::Uri("file:///".into()),
            folder: true,
            shortcut: None,
            place: Some(MY_COMPUTER),
            file: None,
            target: Some(Target::Nowhere),
            info: None,
        },
        Item {
            key: MY_NETWORK_PLACES.into(),
            name: own_names::name(MY_NETWORK_PLACES),
            icon: own_icons::icon("network-workgroup"),
            open: Open::Uri(NETWORK.into()),
            folder: true,
            shortcut: None,
            place: Some(MY_NETWORK_PLACES),
            file: None,
            target: Some(Target::Nowhere),
            info: None,
        },
        Item {
            key: RECYCLE_BIN.into(),
            name: "Recycle Bin".into(),
            icon: themed(recycle_bin::icon()),
            open: Open::Uri(recycle_bin::URI.into()),
            folder: true,
            shortcut: None,
            place: Some(RECYCLE_BIN),
            file: None,
            target: Some(Target::Trash),
            info: None,
        },
    ];
    items.retain(|item| item.key == RECYCLE_BIN || own_names::shown(&item.key));
    let dir = desktop_dir();
    // XP's desktop is a folder that is always there.
    if let Err(e) = dir.make_directory_with_parents(None::<&gio::Cancellable>)
        && !e.matches(gio::IOErrorEnum::Exists)
    {
        log!("cannot make {}: {e}", dir.uri());
    }
    let hidden = file_properties::Hidden::of(&dir.path().unwrap_or_default());
    let mut own: Vec<Item> = match dir.enumerate_children(
        LISTED,
        gio::FileQueryInfoFlags::NONE,
        None::<&gio::Cancellable>,
    ) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .filter(|info| !hidden.has(info.name().as_os_str()) && !info.is_backup())
            .filter_map(|info| file_item(&dir.child(info.name()), &info))
            .collect(),
        Err(e) => {
            log!("cannot read {}: {e}", dir.uri());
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
    let key = info.name().to_string_lossy().into_owned();
    if let Some(entry) = DesktopEntry::read(file, info) {
        let (name, icon) = (entry.name(), entry.icon());
        let (open, target, place, icon) = match entry {
            DesktopEntry::Program(app) => {
                (Open::App(app.clone()), Target::Program(app), None, icon)
            }
            DesktopEntry::Link { uri, .. } if uri == recycle_bin::URI => {
                let icon = themed(recycle_bin::icon());
                (Open::Uri(uri), Target::Trash, Some(RECYCLE_BIN), icon)
            }
            // A link that has a comment or an icon of its own.
            DesktopEntry::Link { uri, .. } if shortcut::linked_path(&uri).is_some() => {
                let to = shortcut::linked_path(&uri).and_then(|path| path.canonicalize().ok());
                let to = to.map(gio::File::for_path);
                let (target, place) = led_to(to.as_ref());
                let open = Open::Uri(to.map_or(uri, |to| to.uri().into()));
                (open, target, place, icon)
            }
            DesktopEntry::Link { uri, .. } => {
                let place = (uri == NETWORK).then_some(MY_NETWORK_PLACES);
                let icon = match place {
                    Some(_) => own_icons::icon("network-workgroup"),
                    None => icon,
                };
                (Open::Uri(uri), Target::Nowhere, place, icon)
            }
            // Opening it says so.
            DesktopEntry::Gone { .. } => {
                (Open::Uri(file.uri().into()), Target::Nowhere, None, icon)
            }
        };
        return Some(Item {
            key,
            name,
            icon,
            open,
            folder: false,
            shortcut: Some(Shortcut::Entry),
            place,
            file: Some(file.clone()),
            target: Some(target),
            info: Some(info.clone()),
        });
    }
    let folder = info.file_type() == gio::FileType::Directory;
    let name = info.display_name().into();
    if info.is_symlink() {
        // What it leads to, if that's there.
        let to = file
            .path()
            .and_then(|path| path.canonicalize().ok())
            .map(gio::File::for_path);
        let icon = shortcut::icon_of(&file.path()?.parent()?.join(info.symlink_target()?));
        let (target, place) = led_to(to.as_ref());
        // Arranged by its own date, not that of what it leads to.
        let own = file.query_info(
            LISTED,
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
        );
        return Some(Item {
            key,
            name,
            icon,
            open: Open::Uri(to.as_ref().unwrap_or(file).uri().into()),
            folder: false,
            shortcut: Some(Shortcut::Link),
            place,
            file: Some(file.clone()),
            target: Some(target),
            info: Some(own.unwrap_or_else(|_| info.clone())),
        });
    }
    Some(Item {
        key,
        name,
        icon: file_icon(info.icon()?),
        open: Open::Uri(file.uri().into()),
        folder,
        shortcut: None,
        place: None,
        file: Some(file.clone()),
        target: folder.then(|| Target::Folder(file.clone())),
        info: Some(info.clone()),
    })
}

/// Where files dropped on a shortcut to `to` go, and which of XP's own icons it leads to.
fn led_to(to: Option<&gio::File>) -> (Target, Option<&'static str>) {
    let place = to.and_then(shortcut::place);
    let target = match to {
        Some(dir) if place != Some(MY_COMPUTER) && dir.path().is_some_and(|p| p.is_dir()) => {
            Target::Folder(dir.clone())
        }
        _ => Target::Nowhere,
    };
    (target, place)
}

/// How a file shows: its name, its icon, and whether the shortcuts' arrow is over it.
pub fn shown(file: &gio::File, info: &gio::FileInfo) -> (String, gio::Icon, bool) {
    match file_item(file, info) {
        Some(item) => (item.name, item.icon, item.shortcut.is_some()),
        None => (
            info.display_name().into(),
            themed("application-x-generic"),
            false,
        ),
    }
}

/// How a file shows in Browse For Folder's tree (browse.rs): as its icon on the desktop.
pub struct Listed {
    pub name: String,
    pub icon: gio::Icon,
    pub folder: bool,
    pub shortcut: bool,
    pub file: gio::File,
    /// The folder it opens, itself or by a link.
    pub dir: Option<gio::File>,
}

impl Listed {
    /// What `info` (`LISTED`) says of `file`, unless it's hidden.
    pub fn new(file: &gio::File, info: &gio::FileInfo) -> Option<Listed> {
        if info.is_hidden() || info.is_backup() {
            return None;
        }
        let item = file_item(file, info)?;
        Some(Listed {
            name: item.name,
            icon: item.icon,
            folder: item.folder,
            shortcut: item.shortcut.is_some(),
            file: file.clone(),
            dir: match item.target {
                Some(Target::Folder(dir)) => Some(dir),
                _ => None,
            },
        })
    }

    /// The desktop's order: folders first, each by name.
    pub fn cmp(&self, other: &Listed) -> Ordering {
        (other.folder.cmp(&self.folder)).then_with(|| logical_cmp(&self.name, &other.name))
    }
}

pub fn themed(name: &str) -> gio::Icon {
    gio::ThemedIcon::new(name).upcast()
}

/// A file type's icon, in colour (without GIO's symbolic names), and where the icon theme has
/// none of its names, XP's for a type it has no program for: `application-x-generic`.
pub fn file_icon(icon: gio::Icon) -> gio::Icon {
    let Some(themed) = icon.downcast_ref::<gio::ThemedIcon>() else {
        return icon;
    };
    let names = themed.names();
    let names: Vec<&str> = names
        .iter()
        .map(|n| n.as_str())
        .filter(|n| !n.ends_with("-symbolic"))
        .chain(["application-x-generic"])
        .collect();
    gio::ThemedIcon::from_names(&names).upcast()
}

/// The icon at `size` from the icon theme, in its own colours.
pub fn pixbuf(theme: &gtk::IconTheme, icon: &gio::Icon, size: i32) -> Option<Pixbuf> {
    let paintable = theme.lookup_by_gicon(
        icon,
        size,
        1,
        gtk::TextDirection::None,
        gtk::IconLookupFlags::empty(),
    );
    let file = paintable.file()?;
    let loaded = match file.path() {
        Some(path) => Pixbuf::from_file_at_size(path, size, size),
        None => {
            let uri = file.uri();
            let path = uri.strip_prefix("resource://").unwrap_or(&uri);
            Pixbuf::from_resource_at_scale(path, size, size, true)
        }
    };
    loaded
        .inspect_err(|e| log!("cannot load {}: {e}", file.uri()))
        .ok()
}

/// Names compared as XP's Explorer sorts them: case aside, runs of digits by their value.
pub fn logical_cmp(a: &str, b: &str) -> Ordering {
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

/// What Arrange Icons By sorts by.
#[derive(Clone, Copy, Default, PartialEq)]
enum Column {
    #[default]
    Name,
    Size,
    Type,
    Modified,
}

/// Fill the columns with the icons, sorted by `column` as XP sorts them: its own icons first,
/// then folders, then files, each ascending (the smallest, the oldest), ties by name. Choosing
/// the same column again doesn't reverse it. The menu marks it while Auto Arrange is on.
fn arrange_by(area: &gtk::DrawingArea, state: &mut State, column: Column) {
    let Some(grid) = state.grid else {
        return;
    };
    state.view.sorted = column;
    state.view.moved = false;
    save_view(state);
    // `items` are already in XP's order by name, so a stable sort keeps ties by name.
    let size = |item: &Item| match &item.info {
        Some(info) if !item.folder => info.size(),
        _ => 0,
    };
    let kind = |item: &Item| {
        if item.shortcut.is_some() {
            return "Shortcut".to_owned();
        }
        item.info
            .as_ref()
            .and_then(|info| info.content_type())
            .map(|t| gio::content_type_get_description(&t).to_string())
            .unwrap_or_default()
    };
    let modified = |item: &Item| {
        item.info
            .as_ref()
            .and_then(gio::FileInfo::modification_date_time)
            .map_or(0, |t| t.to_unix_usec())
    };
    let mut order: Vec<usize> = (0..state.items.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&state.items[a], &state.items[b]);
        let rank = |item: &Item| (item.info.is_some(), !item.folder);
        rank(a).cmp(&rank(b)).then_with(|| match column {
            Column::Name => Ordering::Equal,
            Column::Size => size(a).cmp(&size(b)),
            Column::Type => logical_cmp(&kind(a), &kind(b)),
            Column::Modified => modified(a).cmp(&modified(b)),
        })
    });
    let keys: Vec<&str> = order.iter().map(|&i| state.items[i].key.as_str()).collect();
    let sorted = desktop_grid::auto_place(grid, &keys, &HashMap::new());
    let mut places = vec![(0, 0); order.len()];
    for (&i, cell) in order.iter().zip(sorted) {
        places[i] = desktop_grid::origin(cell);
    }
    set_places(state, &places);
    area.queue_draw();
}

/// Put each icon in its place: where it was, or the first free cell; with Auto Arrange on, in
/// their order. Their places are saved when that changes them.
fn arrange(area: &gtk::DrawingArea, state: &mut State) {
    let Some(grid) = state.grid else {
        return;
    };
    let places = if state.view.auto_arrange {
        let keys: Vec<&str> = state.items.iter().map(|i| i.key.as_str()).collect();
        desktop_grid::origins(&desktop_grid::auto_place(grid, &keys, &state.places))
    } else {
        let height = |p: &Placed| p.bounds(false).height;
        let icons: Vec<(&str, i32)> = (state.items.iter().zip(&state.placed))
            .map(|(item, p)| (item.key.as_str(), height(p)))
            .collect();
        desktop_grid::place(grid, state.snaps(), &icons, &state.places)
    };
    set_places(state, &places);
    area.queue_draw();
}

/// Give the icons `places`, and save them if they changed. XP forgets the places of icons
/// that are gone.
fn set_places(state: &mut State, places: &[Place]) {
    let known: HashMap<String, Place> = state
        .items
        .iter()
        .zip(places)
        .map(|(item, &place)| (item.key.clone(), place))
        .collect();
    for (placed, &place) in state.placed.iter_mut().zip(places) {
        (placed.x, placed.y) = place;
    }
    if known != state.places {
        state.places = known;
        save_places(&state.places);
    }
}

/// Turned on, Auto Arrange fills the cells with the icons in the order their cells had, down
/// the columns; turned off, they stay. Saved, as XP keeps it.
fn toggle_auto_arrange(area: &gtk::DrawingArea, state: &mut State) {
    state.view.auto_arrange = !state.view.auto_arrange;
    save_view(state);
    arrange(area, state);
}

/// Turned on, Align to Grid snaps every icon to the grid; turned off, they stay.
fn toggle_align(area: &gtk::DrawingArea, state: &mut State) {
    state.view.align = !state.view.align;
    save_view(state);
    settle(state, &[], &[]);
    area.queue_draw();
}

/// Show Desktop Icons. Hidden, none are selected, and what was put on the desktop meanwhile snaps
/// to the grid once they show.
fn toggle_icons(area: &gtk::DrawingArea, state: &mut State) {
    state.view.hidden = !state.view.hidden;
    save_view(state);
    state.selected.clear();
    (state.focused, state.anchor) = (None, None);
    settle(state, &[], &[]);
    area.queue_draw();
}

const COLUMNS: [(Column, &str); 4] = [
    (Column::Name, "name"),
    (Column::Size, "size"),
    (Column::Type, "type"),
    (Column::Modified, "modified"),
];

fn view_path() -> std::path::PathBuf {
    crate::state_path("desktop-view")
}

/// What Arrange Icons By sets.
#[derive(Clone, Copy)]
struct View {
    /// The icons fill the cells in their order.
    auto_arrange: bool,
    /// Icons snap to the grid.
    align: bool,
    /// Show Desktop Icons is off.
    hidden: bool,
    /// The column last sorted by, which the menu marks while Auto Arrange is on.
    sorted: Column,
    /// An icon was put somewhere by hand since.
    moved: bool,
}

impl Default for View {
    fn default() -> Self {
        View {
            auto_arrange: false,
            align: true,
            hidden: false,
            sorted: Column::Name,
            moved: false,
        }
    }
}

/// The saved view: `auto-arrange on`, `align on`, `icons on`, `moved on` (or `off`) and `sort name`
/// lines.
fn load_view() -> View {
    let text = std::fs::read_to_string(view_path()).unwrap_or_default();
    let mut view = View::default();
    for line in text.lines() {
        match line.split_once(' ') {
            Some(("auto-arrange", on)) => view.auto_arrange = on == "on",
            Some(("align", on)) => view.align = on == "on",
            Some(("icons", on)) => view.hidden = on != "on",
            Some(("moved", on)) => view.moved = on == "on",
            Some(("sort", name)) => {
                if let Some(&(column, _)) = COLUMNS.iter().find(|(_, n)| *n == name) {
                    view.sorted = column;
                }
            }
            _ => {}
        }
    }
    view
}

fn save_view(state: &State) {
    let view = &state.view;
    let word = |on| if on { "on" } else { "off" };
    let sort = COLUMNS
        .iter()
        .find(|(c, _)| *c == view.sorted)
        .map_or("name", |(_, n)| n);
    let text = format!(
        "auto-arrange {}\nalign {}\nicons {}\nmoved {}\nsort {sort}\n",
        word(view.auto_arrange),
        word(view.align),
        word(!view.hidden),
        word(view.moved),
    );
    crate::save_state(&view_path(), &text);
}

fn places_path() -> std::path::PathBuf {
    crate::state_path("desktop-places")
}

/// The saved places: a line per icon, its left and top edges and its key.
fn load_places() -> HashMap<String, Place> {
    std::fs::read_to_string(places_path())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let x = parts.next()?.parse().ok()?;
            let y = parts.next()?.parse().ok()?;
            Some((parts.next()?.to_owned(), (x, y)))
        })
        .collect()
}

fn save_places(places: &HashMap<String, Place>) {
    let mut lines: Vec<String> = places
        .iter()
        .filter(|(key, _)| !key.contains('\n'))
        .map(|(key, (x, y))| format!("{x} {y} {key}\n"))
        .collect();
    lines.sort();
    crate::save_state(&places_path(), &lines.concat());
}

/// The icon at a point: the focused one first, if selected, its whole label drawn over the
/// others.
fn hit(state: &State, x: f64, y: f64) -> Option<usize> {
    if state.view.hidden {
        return None;
    }
    let focused = state
        .focused
        .filter(|&i| state.selected.contains(&i) && state.placed[i].hit(x, y, true));
    focused.or_else(|| state.placed.iter().position(|p| p.hit(x, y, false)))
}

/// The icons being dragged, or another program's files.
struct Dragged {
    /// Where our own drag, of the selected icons, started.
    from: Option<(f64, f64)>,
    /// Another program's files, once they're known.
    files: Vec<gio::File>,
}

/// What a drop would do, as the actions it could and the one it does unless Ctrl, Shift or Alt says
/// otherwise. ASK is a link: Wayland has no action for one (compositor/labwc/patches/dnd.patch).
type Offered = (gdk::DragAction, gdk::DragAction);

const NOTHING: Offered = (gdk::DragAction::empty(), gdk::DragAction::empty());
const LINK: gdk::DragAction = gdk::DragAction::ASK;
const ANYTHING: gdk::DragAction = gdk::DragAction::MOVE
    .union(gdk::DragAction::COPY)
    .union(LINK);

/// Let icons be dragged, with the others selected. GTK starts a drag once the pointer passes
/// the session's drag-threshold, XP's, and shows the icons as XP does. The desktop takes its own
/// icons, and other programs' files.
fn add_drag(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>) {
    let source = gtk::DragSource::new();
    source.connect_prepare({
        let state = state.clone();
        move |source, x, y| {
            let area = source.widget().and_downcast::<gtk::DrawingArea>()?;
            let mut s = state.borrow_mut();
            hit(&s, x, y).filter(|i| s.selected.contains(i))?;
            s.pending = None;
            s.click_rename = None;
            match drag_image(&area, &s, (x as i32, y as i32)) {
                Ok((image, (ox, oy))) => {
                    source.set_icon(Some(&image), x as i32 - ox, y as i32 - oy);
                }
                Err(e) => log!("cannot draw the dragged icons: {e}"),
            }
            s.drag = Some(Dragged {
                from: Some((x, y)),
                files: Vec::new(),
            });
            // XP's own icons can't be copied.
            source.set_actions(if own_dragged(&s) {
                gdk::DragAction::MOVE | LINK
            } else {
                ANYTHING
            });
            let own = gdk::ContentProvider::for_bytes(ICON_MIME, &glib::Bytes::from_static(&[]));
            let files = selected_files(&s);
            Some(if files.is_empty() {
                own
            } else {
                gdk::ContentProvider::new_union(&[
                    gdk::ContentProvider::for_value(&gdk::FileList::from_array(&files).to_value()),
                    own,
                ])
            })
        }
    });
    source.connect_drag_end({
        let state = state.clone();
        move |source, _, _| {
            let mut s = state.borrow_mut();
            s.drag = None;
            (s.hover, s.mark) = (None, None);
            if let Some(area) = source.widget() {
                area.queue_draw();
            }
        }
    });
    area.add_controller(source);

    let formats = gdk::ContentFormats::new(&[ICON_MIME])
        .union(&gdk::ContentFormats::for_type(gdk::FileList::static_type()));
    let target = gtk::DropTargetAsync::new(Some(formats), ANYTHING);
    let motion = {
        let state = state.clone();
        move |target: &gtk::DropTargetAsync, _: &gdk::Drop, x: f64, y: f64| {
            let mut s = state.borrow_mut();
            let hover = drop_target(&s, x, y);
            let mark = insert_mark(&s, x, y);
            if hover != s.hover {
                s.copies = copies(&s, hover);
            }
            if (hover, mark) != (s.hover, s.mark) {
                (s.hover, s.mark) = (hover, mark);
                if let Some(area) = target.widget() {
                    area.queue_draw();
                }
            }
            let (could, does) = offered(&s, hover, keys_held(target));
            target.set_actions(could);
            does
        }
    };
    target.connect_drag_enter({
        let state = state.clone();
        let motion = motion.clone();
        move |target, drop, x, y| {
            if drop.drag().is_none() {
                let files = read_dragged(drop.clone());
                state.borrow_mut().drag = None;
                let state = state.clone();
                glib::spawn_future_local(async move {
                    let files = files.await;
                    let mut s = state.borrow_mut();
                    if !files.is_empty() && s.drag.is_none() {
                        s.drag = Some(Dragged { from: None, files });
                        s.copies = copies(&s, None);
                    }
                });
            }
            motion(target, drop, x, y)
        }
    });
    target.connect_drag_motion(motion);
    target.connect_drag_leave({
        let state = state.clone();
        move |target, drop| {
            // GTK lets the next drag in only if it can do one of these.
            target.set_actions(ANYTHING);
            let mut s = state.borrow_mut();
            (s.hover, s.mark) = (None, None);
            if drop.drag().is_none() {
                s.drag = None;
            }
            if let Some(area) = target.widget() {
                area.queue_draw();
            }
        }
    });
    target.connect_drop({
        let state = state.clone();
        move |target, drop, x, y| {
            target.set_actions(ANYTHING);
            let area = target.widget().and_downcast::<gtk::DrawingArea>();
            let (Some(area), true) = (area, state.borrow().drag.is_some()) else {
                drop.finish(gdk::DragAction::empty());
                return false;
            };
            let action = {
                let s = state.borrow();
                let keys = keys_held(target);
                chosen(offered(&s, drop_target(&s, x, y), keys), keys)
            };
            // Another program might not let its files be moved.
            let action = match action {
                gdk::DragAction::MOVE if !drop.actions().contains(gdk::DragAction::MOVE) => {
                    gdk::DragAction::COPY
                }
                action => action,
            };
            dropped(&area, &state, (x, y), action);
            // The files are moved here: a source told so might delete them itself.
            drop.finish(if drop.actions().contains(gdk::DragAction::COPY) {
                gdk::DragAction::COPY
            } else {
                gdk::DragAction::MOVE
            });
            let mut s = state.borrow_mut();
            (s.hover, s.mark) = (None, None);
            if drop.drag().is_none() {
                s.drag = None;
            }
            true
        }
    });
    area.add_controller(target);
}

/// The files another program drags, none if any isn't one, such as a web page.
async fn read_dragged(drop: gdk::Drop) -> Vec<gio::File> {
    let read = drop.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT);
    let files = match read.await.map(|value| value.get::<gdk::FileList>()) {
        Ok(Ok(list)) => list.files(),
        Ok(Err(_)) => return Vec::new(),
        Err(e) => {
            log!("cannot read what is dragged: {e}");
            return Vec::new();
        }
    };
    if files.iter().all(|file| file.path().is_some()) {
        files
    } else {
        Vec::new()
    }
}

/// The keys that say what a drop does.
fn keys_held(target: &impl IsA<gtk::EventController>) -> gdk::ModifierType {
    let held = target
        .widget()
        .and_then(|widget| widget.display().default_seat())
        .and_then(|seat| seat.keyboard())
        .map_or(gdk::ModifierType::empty(), |keyboard| {
            keyboard.modifier_state()
        });
    held & (gdk::ModifierType::CONTROL_MASK
        | gdk::ModifierType::SHIFT_MASK
        | gdk::ModifierType::ALT_MASK)
}

/// Whether the keys held make a drop a link.
fn links(keys: gdk::ModifierType) -> bool {
    keys.contains(gdk::ModifierType::ALT_MASK)
        || keys.contains(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
}

/// What a drop does with keys held, as labwc chooses its cursor. GTK's drop doesn't say when it's
/// to ask.
fn chosen((could, does): Offered, keys: gdk::ModifierType) -> gdk::DragAction {
    let wanted = if links(keys) {
        LINK
    } else if keys.contains(gdk::ModifierType::CONTROL_MASK) {
        gdk::DragAction::COPY
    } else if keys.contains(gdk::ModifierType::SHIFT_MASK) {
        gdk::DragAction::MOVE
    } else {
        does
    };
    if could.contains(wanted) { wanted } else { does }
}

/// Whether an icon of XP's own is among those dragged.
fn own_dragged(state: &State) -> bool {
    state.drag.as_ref().is_some_and(|d| d.from.is_some())
        && state
            .selected
            .iter()
            .any(|&i| state.items[i].file.is_none())
}

/// The selected icons' files, in XP's order.
fn selected_files(state: &State) -> Vec<gio::File> {
    in_order(state)
        .into_iter()
        .filter_map(|i| state.items[i].file.clone())
        .collect()
}

fn dragged_files(state: &State) -> Vec<gio::File> {
    match &state.drag {
        Some(Dragged { from: None, files }) => files.clone(),
        Some(_) => selected_files(state),
        None => Vec::new(),
    }
}

/// Whether files dropped on the icon `hover`, or the desktop, are copied: as XP does, between
/// drives.
fn copies(state: &State, hover: Option<usize>) -> bool {
    let dir = match hover.map(|i| &state.items[i].target) {
        None => desktop_dir(),
        Some(Some(Target::Folder(dir))) => dir.clone(),
        Some(_) => return false,
    };
    dragged_files(state)
        .first()
        .is_some_and(|file| file_ops::other_drive(file, &dir))
}

/// What a drop on the icon `hover`, or the desktop, would do, as XP's cursors show it. XP's own
/// icons move on the desktop unless a key is held; otherwise they're linked.
fn offered(state: &State, hover: Option<usize>, keys: gdk::ModifierType) -> Offered {
    use gdk::DragAction as Action;
    let does = if state.copies {
        Action::COPY
    } else {
        Action::MOVE
    };
    let own = own_dragged(state);
    match hover.map(|i| &state.items[i].target) {
        _ if state.drag.is_none() => NOTHING,
        None if own && keys.is_empty() => (Action::MOVE | LINK, Action::MOVE),
        None | Some(Some(Target::Folder(_))) if own => (LINK, LINK),
        None | Some(Some(Target::Folder(_))) => (ANYTHING, does),
        Some(Some(Target::Trash)) => (Action::MOVE, Action::MOVE),
        Some(Some(Target::Program(_))) if own => NOTHING,
        // Another program might not let its files be moved.
        Some(Some(Target::Program(_))) if state.drag.as_ref().is_some_and(|d| d.from.is_none()) => {
            (Action::MOVE | Action::COPY, Action::MOVE)
        }
        Some(Some(Target::Program(_))) => (Action::MOVE, Action::MOVE),
        Some(_) => NOTHING,
    }
}

/// The selected icons as XP draws them under the pointer, each where it is on the desktop:
/// their labels selected, their icons not, the focus rectangle if it shows, at two thirds
/// opacity; a big image is cut to a square around the pointer, at `at`, and fades from there
/// towards its edges. With the image, where its top-left corner is on the desktop.
fn drag_image(
    area: &gtk::DrawingArea,
    state: &State,
    at: (i32, i32),
) -> Result<(gdk::MemoryTexture, (i32, i32)), cairo::Error> {
    let look = |i| Look {
        full: state.focused == Some(i),
        ..Look::DRAGGED
    };
    let bounds = |i: usize| {
        let p = &state.placed[i];
        let label = p.label_rect(look(i).full);
        (p.x, p.y, p.x + CELL_WIDTH, label.y + label.height)
    };
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &i in &state.selected {
        let (l, t, r, b) = bounds(i);
        (x0, y0, x1, y1) = (x0.min(l), y0.min(t), x1.max(r), y1.max(b));
    }
    let fades = x1 - x0 > DRAG_SOLID || y1 - y0 > DRAG_SOLID;
    if fades {
        let cut = |from: i32, to: i32, at: i32| {
            let start = (at - DRAG_SIZE / 2).min(to - DRAG_SIZE).max(from);
            (start, to.min(start + DRAG_SIZE))
        };
        ((x0, x1), (y0, y1)) = (cut(x0, x1, at.0), cut(y0, y1, at.1));
    }
    let (width, height) = ((x1 - x0).max(1), (y1 - y0).max(1));
    let drawn = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
    {
        let cr = cairo::Context::new(&drawn)?;
        cr.translate((-x0).into(), (-y0).into());
        let layout = area.create_pango_layout(None);
        let mut order: Vec<usize> = state.selected.iter().copied().collect();
        order.sort_by_key(|&i| state.focused == Some(i));
        for i in order {
            state.placed[i].draw(&cr, &layout, state.picture(i), look(i))?;
        }
        if let (true, Some(i)) = (state.cues, state.focused)
            && state.selected.contains(&i)
        {
            desktop_icon::focus_rect(&cr, state.placed[i].label_rect(true))?;
        }
    }
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
    {
        let cr = cairo::Context::new(&image)?;
        cr.set_source_surface(&drawn, 0.0, 0.0)?;
        cr.paint_with_alpha(DRAG_ALPHA)?;
    }
    let stride = image.stride() as usize;
    if fades {
        // Linearly across and down, to nothing as far as the edge furthest from the pointer.
        let ramp = |v: i32, at: i32, size: i32| {
            let reach = at.max(size - at).max(1);
            1.0 - f64::from((v - at).abs()) / f64::from(reach)
        };
        let mut data = image.data().map_err(|_| cairo::Error::SurfaceFinished)?;
        for (y, row) in (0..height).zip(data.chunks_exact_mut(stride)) {
            let down = DRAG_FADE * ramp(y, at.1 - y0, height);
            for (x, pixel) in (0..width).zip(row.as_chunks_mut::<4>().0) {
                let left = down * ramp(x, at.0 - x0, width);
                for channel in pixel {
                    *channel = (f64::from(*channel) * left).round() as u8;
                }
            }
        }
    }
    let data = image
        .take_data()
        .map_err(|_| cairo::Error::SurfaceFinished)?;
    // Cairo's ARGB32 is native-endian.
    let texture = gdk::MemoryTexture::new(
        width,
        height,
        if cfg!(target_endian = "little") {
            gdk::MemoryFormat::B8g8r8a8Premultiplied
        } else {
            gdk::MemoryFormat::A8r8g8b8Premultiplied
        },
        &glib::Bytes::from(&*data),
        stride,
    );
    Ok((texture, (x0, y0)))
}

/// The icon at `x`,`y` that dragged ones would go into, or that XP lights though it takes
/// nothing: XP's own, a folder's or a shortcut's, not one of those dragged.
fn drop_target(state: &State, x: f64, y: f64) -> Option<usize> {
    let ours = state.drag.as_ref()?.from.is_some();
    hit(state, x, y)
        .filter(|&i| !(ours && state.selected.contains(&i)) && state.items[i].target.is_some())
}

/// What's dragged, dropped on the desktop at `at`: into the icon there, or on the desktop itself,
/// where icons go as far as the pointer went.
fn dropped(
    area: &gtk::DrawingArea,
    state: &Rc<RefCell<State>>,
    at: (f64, f64),
    action: gdk::DragAction,
) {
    // From another program's window, whose title bar XP then draws inactive.
    if let Some(window) = area.root().and_downcast::<gtk::Window>()
        && !window.is_active()
    {
        message_box::give_keyboard(&window);
    }
    let target = drop_target(&state.borrow(), at.0, at.1);
    if let Some(t) = target {
        dropped_into(area, state, t, action);
        return;
    }
    let mut s = state.borrow_mut();
    let Some(drag) = &s.drag else {
        return;
    };
    let places: Vec<(i32, i32)> = match drag.from {
        Some(from) => {
            // Between the pixels the pointer was on.
            let by = |to: f64, from: f64| to.floor() as i32 - from.floor() as i32;
            let (dx, dy) = (by(at.0, from.0), by(at.1, from.1));
            let place = |i: usize| (s.placed[i].x + dx, s.placed[i].y + dy);
            in_order(&s).into_iter().map(place).collect()
        }
        // Where the other program's icon was held isn't known: as if by its middle.
        None => {
            let first = (
                at.0 as i32 - ICON_X - ICON_SIZE / 2,
                at.1 as i32 - ICON_Y - ICON_SIZE / 2,
            );
            spaced(&vec![None; drag.files.len()], first)
        }
    };
    let ours = drag.from.is_some();
    let (link, from) = match action {
        gdk::DragAction::MOVE if ours => {
            move_icons(area, &mut s, &places, at);
            return;
        }
        LINK if ours => (true, sources(&s)),
        LINK => (true, drag.files.iter().cloned().map(Source::File).collect()),
        _ => (false, Vec::new()),
    };
    if link {
        let made = make_shortcuts(area, &from, &desktop_dir(), Naming::ShortcutTo);
        let made: Vec<_> = made
            .into_iter()
            .map(|(i, name)| (places[i], name))
            .collect();
        place_at(area, &mut s, &made, true);
        return;
    }
    let files = dragged_files(&s);
    let job = if action == gdk::DragAction::MOVE {
        Job::Move(desktop_dir())
    } else {
        Job::Copy(desktop_dir())
    };
    let Some(window) = area.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let (area, state) = (area.clone(), state.clone());
    glib::spawn_future_local(async move {
        let done = file_ops::run(&window, files, job, Instant::now()).await;
        let done: Vec<_> = done
            .into_iter()
            .map(|(i, name)| (places[i], name))
            .collect();
        place_at(&area, &mut state.borrow_mut(), &done, true);
    });
}

/// What's dragged, dropped into icon `t`.
fn dropped_into(
    area: &gtk::DrawingArea,
    desktop: &Rc<RefCell<State>>,
    t: usize,
    action: gdk::DragAction,
) {
    let state = &desktop.borrow();
    let files = dragged_files(state);
    let own = own_dragged(state);
    let job = match &state.items[t].target {
        // XP names links to its own icons, and those with them, as they are.
        Some(Target::Folder(dir)) if own => {
            make_shortcuts(area, &sources(state), dir, Naming::Plain);
            return;
        }
        Some(Target::Folder(dir)) if action == LINK => {
            let sources: Vec<Source> = files.into_iter().map(Source::File).collect();
            make_shortcuts(area, &sources, dir, Naming::ShortcutTo);
            return;
        }
        Some(Target::Program(app)) if !own => {
            crate::usage::open_with(app, &files);
            return;
        }
        Some(Target::Folder(dir)) if action == gdk::DragAction::COPY => Job::Copy(dir.clone()),
        Some(Target::Folder(dir)) => Job::Move(dir.clone()),
        // It asks about them, and then about the files too.
        Some(Target::Trash) if own => {
            delete(area, desktop, false);
            return;
        }
        Some(Target::Trash) if !files.is_empty() => Job::Recycle,
        _ => return,
    };
    run_job(area, files, job);
}

/// Move the selected icons to `places`, those of `in_order`; or with Auto Arrange on, to the insert
/// mark at `at`.
fn move_icons(area: &gtk::DrawingArea, state: &mut State, places: &[(i32, i32)], at: (f64, f64)) {
    put_by_hand(state);
    if state.view.auto_arrange {
        let Some(grid) = state.grid else {
            return;
        };
        let moved: Vec<usize> = state.selected.iter().copied().collect();
        let cells: Vec<Cell> = state.placed.iter().map(cell_of).collect();
        if let Some(cells) = insertion(state, at.0, at.1)
            .and_then(|at| desktop_grid::insert(grid, &cells, &moved, at))
        {
            set_places(state, &desktop_grid::origins(&cells));
        }
    } else {
        let moved: Vec<_> = in_order(state)
            .into_iter()
            .zip(places.iter().copied())
            .collect();
        settle(state, &moved, &[]);
    }
    area.queue_draw();
}

/// Icons are put where the user says: showing XP's own then doesn't sort them (`show_own`).
fn put_by_hand(state: &mut State) {
    if !state.view.moved {
        state.view.moved = true;
        save_view(state);
    }
}

/// Put icons with their top-left corners at places. With Align to Grid on, they snap to the grid,
/// `new` ones last in the list, where they push others on as XP's do.
fn settle(state: &mut State, icons: &[(usize, Place)], new: &[usize]) {
    let (Some(grid), false) = (state.grid, state.view.auto_arrange) else {
        return;
    };
    let mut at = state.at();
    for &(i, place) in icons {
        at[i] = place;
    }
    if state.snaps() {
        at = desktop_grid::origins(&desktop_grid::settle(grid, &at, new));
    }
    set_places(state, &at);
}

fn cell_of(p: &Placed) -> Cell {
    (p.x / CELL_WIDTH, p.y / CELL_HEIGHT)
}

/// With Auto Arrange on, where the dragged icons would go dropped at `x`,`y`, as XP's insert
/// mark shows: before the icon whose cell is there, or after it once the pointer is more than
/// halfway down the cell (41px of 81); last where no icon is. None over the icon or label of
/// one that XP lights (`drop_target`).
fn insertion(state: &State, x: f64, y: f64) -> Option<Insert> {
    if hit(state, x, y).is_some_and(|i| state.items[i].target.is_some()) {
        return None;
    }
    let (x, y) = (x.floor() as i32, y.floor() as i32);
    let cell = (x.div_euclid(CELL_WIDTH), y.div_euclid(CELL_HEIGHT));
    let Some(j) = state.placed.iter().position(|p| cell_of(p) == cell) else {
        return Some(Insert::End);
    };
    Some(if (y - cell.1 * CELL_HEIGHT) * 2 > CELL_HEIGHT {
        Insert::After(j)
    } else {
        Insert::Before(j)
    })
}

/// Where XP's insert mark shows while icons are dragged at `x`,`y`: at the top of the cell of
/// the icon they'd go before, or of the cell below the one they'd go after; nowhere where
/// they'd go last, or where dropping them changes nothing.
fn insert_mark(state: &State, x: f64, y: f64) -> Option<(i32, i32)> {
    if !state.view.auto_arrange {
        return None;
    }
    let grid = state.grid?;
    state.drag.as_ref()?.from?;
    let at = insertion(state, x, y)?;
    let cells: Vec<Cell> = state.placed.iter().map(cell_of).collect();
    let moved: Vec<usize> = state.selected.iter().copied().collect();
    desktop_grid::insert(grid, &cells, &moved, at)?;
    match at {
        Insert::Before(j) => Some((state.placed[j].x, state.placed[j].y)),
        Insert::After(j) => Some((state.placed[j].x, state.placed[j].y + CELL_HEIGHT)),
        Insert::End => None,
    }
}

/// The selected icons in XP's order for doing things to their files: from the focused one on,
/// then those before it.
fn in_order(state: &State) -> Vec<usize> {
    let from = state
        .focused
        .filter(|i| state.selected.contains(i))
        .unwrap_or(0);
    let selected = &state.selected;
    selected
        .range(from..)
        .chain(selected.range(..from))
        .copied()
        .collect()
}

/// The file an icon's Copy puts on the clipboard: its own, or My Documents' folder.
fn source(item: &Item) -> Option<gio::File> {
    item.file
        .clone()
        .or_else(|| match (item.key.as_str(), &item.target) {
            (MY_DOCUMENTS, Some(Target::Folder(dir))) => Some(dir.clone()),
            _ => None,
        })
}

/// Cut or copy the selected icons' files to the clipboard: XP's Cut and Copy, and Ctrl+X and
/// Ctrl+C. Cut files' icons fade until they're pasted or the clipboard changes.
fn cut_or_copy(area: &gtk::DrawingArea, state: &mut State, cut: bool) {
    let files: Vec<gio::File> = in_order(state)
        .into_iter()
        .filter_map(|i| {
            let item = &state.items[i];
            if cut { item.file.clone() } else { source(item) }
        })
        .collect();
    if files.is_empty() {
        return;
    }
    file_clipboard::set(&area.clipboard(), &files, cut);
    state.cut = match cut {
        true => files.iter().map(|f| f.uri().into()).collect(),
        false => BTreeSet::new(),
    };
    area.queue_draw();
}

/// Paste the clipboard's files into `target`: XP's Paste, and Ctrl+V. From the desktop's menu,
/// opened at `at`, they go where `place_pasted` puts them; from Ctrl+V new icons take the first
/// free cells, the selection staying, as XP's do. Pasting cut files empties the clipboard.
fn paste(
    area: &gtk::DrawingArea,
    state: &Rc<RefCell<State>>,
    target: Target,
    at: Option<(f64, f64)>,
) {
    let (area, state) = (area.clone(), state.clone());
    glib::spawn_future_local(async move {
        let clipboard = area.clipboard();
        let Some(clip) = file_clipboard::read(&clipboard).await else {
            return;
        };
        let here = matches!(&target, Target::Folder(dir) if dir.equal(&desktop_dir()));
        let job = match target {
            Target::Program(app) => {
                crate::usage::open_with(&app, &clip.files);
                return;
            }
            Target::Nowhere => return,
            Target::Trash => Job::Recycle,
            Target::Folder(dir) if clip.cut => Job::Move(dir),
            Target::Folder(dir) => Job::Copy(dir),
        };
        let Some(window) = area.root().and_downcast::<gtk::Window>() else {
            return;
        };
        // Cut from here and pasted at a point here, icons only move there; from Ctrl+V, XP says
        // they can't.
        let (stay, files): (Vec<_>, Vec<_>) = clip.files.into_iter().partition(|file| {
            let home = |dir: gio::File| dir.equal(&desktop_dir());
            here && at.is_some() && clip.cut && file.parent().is_some_and(home)
        });
        let moved = !stay.is_empty();
        let mut pasted: Vec<(Option<Place>, String)> = stay
            .iter()
            .filter_map(|file| {
                let name = file.basename()?.to_string_lossy().into_owned();
                Some((place_on_desktop(&state.borrow(), file), name))
            })
            .collect();
        let from: Vec<Option<Place>> = {
            let s = state.borrow();
            files
                .iter()
                .map(|file| place_on_desktop(&s, file))
                .collect()
        };
        let done = file_ops::run(&window, files, job, Instant::now()).await;
        pasted.extend(done.into_iter().map(|(i, name)| (from[i], name)));
        if clip.cut {
            file_clipboard::clear(&clipboard);
            state.borrow_mut().cut.clear();
            area.queue_draw();
        }
        let (true, Some(at)) = (here, at) else {
            return;
        };
        let first = icon_at(at);
        let (from, names): (Vec<_>, Vec<_>) = pasted.into_iter().unzip();
        let pasted: Vec<_> = spaced(&from, first).into_iter().zip(names).collect();
        place_at(&area, &mut state.borrow_mut(), &pasted, !moved);
    });
}

/// The place of a file's icon, if it's on the desktop.
fn place_on_desktop(state: &State, file: &gio::File) -> Option<Place> {
    file.parent().filter(|dir| dir.equal(&desktop_dir()))?;
    let key = file.basename()?.to_string_lossy().into_owned();
    state.places.get(&key).copied()
}

/// Select the icons of the files `names`, the first with the focus.
fn select_named<'a>(state: &mut State, names: impl Iterator<Item = &'a String>) -> Vec<usize> {
    let found: Vec<usize> = names
        .filter_map(|name| state.items.iter().position(|it| &it.key == name))
        .collect();
    if let Some(&first) = found.first()
        && !state.view.hidden
    {
        state.selected = found.iter().copied().collect();
        (state.focused, state.anchor) = (Some(first), Some(first));
    }
    found
}

/// With Auto Arrange on, new icons come after the others in the order they were made, not by name.
fn put_last<'a>(state: &mut State, names: impl Iterator<Item = &'a String>) {
    for (n, name) in names.enumerate() {
        // Past the grid; arranging gives it its cell.
        state.places.insert(name.clone(), (i32::MAX, n as i32));
    }
}

/// Where XP puts icons pasted together, the first's top-left corner at `first`, by the places of
/// what they're of: as far from it as those were from one another. From a folder's window without
/// places, such as its Details, each a cell right and down from the one before.
fn spaced(from: &[Option<Place>], first: Place) -> Vec<Place> {
    let from: Vec<Place> = match from.iter().copied().collect() {
        Some(places) => places,
        None => (0..from.len() as i32)
            .map(|n| desktop_grid::origin((n, n)))
            .collect(),
    };
    from.iter()
        .map(|&(x, y)| (first.0 + x - from[0].0, first.1 + y - from[0].1))
        .collect()
}

/// Show the files `icons`, with their top-left corners at their places, pushing others on, and
/// select them. `new` ones go last with Auto Arrange on.
fn place_at(area: &gtk::DrawingArea, state: &mut State, icons: &[((i32, i32), String)], new: bool) {
    if icons.is_empty() {
        return;
    }
    put_by_hand(state);
    if new && state.view.auto_arrange {
        put_last(state, icons.iter().map(|(_, name)| name));
    }
    reload(area, state);
    let found = select_named(state, icons.iter().map(|(_, name)| name));
    let places: Vec<(usize, (i32, i32))> = found
        .iter()
        .filter_map(|&i| {
            let (at, _) = icons.iter().find(|(_, name)| *name == state.items[i].key)?;
            Some((i, *at))
        })
        .collect();
    settle(state, &places, if new { &found } else { &[] });
    area.queue_draw();
}

/// Show the files `names`, new on the desktop, in the first free cells in turn.
fn show_in_turn(area: &gtk::DrawingArea, state: &mut State, names: &[String]) {
    if state.view.auto_arrange {
        put_last(state, names.iter());
    } else if let Some(grid) = state.grid {
        // Those the desktop's watch already found have places by their names' order.
        for name in names {
            state.places.remove(name);
        }
        let mut taken: Vec<Rect> = (state.items.iter().zip(&state.placed))
            .filter(|(it, _)| state.places.contains_key(&it.key))
            .map(|(_, p)| p.bounds(false))
            .collect();
        for name in names {
            if let Some(cell) = grid.first_free(&taken) {
                taken.push(desktop_grid::bounds(cell));
                state
                    .places
                    .insert(name.clone(), desktop_grid::origin(cell));
            }
        }
    }
    reload(area, state);
}

/// Put XP's own icons on the desktop, or take them off it, by their keys: Show on Desktop, and
/// Desktop Items' OK. XP then sorts all the icons again, unless one was moved by hand since they
/// last were: then the others stay, and what's new takes the first free cells.
pub fn show_own(icons: &[(&str, bool)]) {
    own_names::show(icons);
    let Some((Some(area), state)) = DESKTOP.with_borrow(|d| {
        d.as_ref()
            .map(|(area, state)| (area.upgrade(), state.clone()))
    }) else {
        return;
    };
    let mut state = state.borrow_mut();
    reload(&area, &mut state);
    if !state.view.moved {
        let column = state.view.sorted;
        arrange_by(&area, &mut state, column);
    }
}

/// Desktop Items' OK changed the icons' pictures.
pub fn show_pictures() {
    let desktop = DESKTOP.with_borrow(|d| {
        let (area, state) = d.as_ref()?;
        Some((area.upgrade()?, state.clone()))
    });
    if let Some((area, state)) = desktop {
        reload(&area, &mut state.borrow_mut());
    }
}

/// Undo put `files` back: those on the desktop take the first free cells in turn.
pub fn came_back(files: &[gio::File]) {
    let Some((Some(area), state)) = DESKTOP.with_borrow(|d| {
        d.as_ref()
            .map(|(area, state)| (area.upgrade(), state.clone()))
    }) else {
        return;
    };
    let names: Vec<String> = files
        .iter()
        .filter(|file| on_desktop(file) && file.query_exists(gio::Cancellable::NONE))
        .map(file_ops::base_name)
        .collect();
    if !names.is_empty() {
        show_in_turn(&area, &mut state.borrow_mut(), &names);
    }
}

/// What Create Shortcut makes shortcuts to: the selected icons' files, or XP's own icons.
fn sources(state: &State) -> Vec<Source> {
    in_order(state)
        .into_iter()
        .filter_map(|i| {
            let item = &state.items[i];
            source(item).map(Source::File).or_else(|| {
                let (icon, uri) = match item.key.as_str() {
                    MY_COMPUTER => ("computer", "file:///"),
                    MY_NETWORK_PLACES => ("network-workgroup", NETWORK),
                    RECYCLE_BIN => ("user-trash", recycle_bin::URI),
                    _ => return None,
                };
                let name = item.name.clone();
                Some(Source::Place { name, icon, uri })
            })
        })
        .collect()
}

/// Make shortcuts in `dir`, and give each one's name by its source's index. Where they can't be
/// made, XP offers to put them on the desktop; when that's where, it's an error.
fn make_shortcuts(
    area: &gtk::DrawingArea,
    sources: &[Source],
    dir: &gio::File,
    naming: Naming<'static>,
) -> Vec<(usize, String)> {
    const NOT_HERE: &str = "Windows cannot create a shortcut here.\nDo you want the shortcut to be \
                            placed on the desktop instead?";
    let mut made = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        let error = match shortcut::create(source, dir, naming) {
            Ok(name) => {
                made.push((i, name));
                continue;
            }
            Err(e) => e,
        };
        log!("cannot make a shortcut in {}: {error}", dir.uri());
        let Some(window) = area.root().and_downcast::<gtk::Window>() else {
            break;
        };
        let (area, rest) = (area.clone(), sources[i..].to_vec());
        let desktop = desktop_dir();
        let elsewhere = !dir.equal(&desktop);
        glib::spawn_future_local(async move {
            if !elsewhere {
                // Whatever the reason.
                const FAILED: &str =
                    "Windows could not create the shortcut. Check to see if the disk is full.";
                message_box::information_shown(&window, "Shortcut", FAILED).await;
            } else if message_box::yes(&window, "Shortcut", NOT_HERE).await {
                // The desktop's watch sees them come.
                make_shortcuts(&area, &rest, &desktop, naming);
            }
        });
        break;
    }
    made
}

/// XP's Create Shortcut: shortcuts to the selected icons beside them, in the first free cells in
/// turn. They're selected if `select`, unless one is to an icon of XP's own: then the selection
/// stays, as when Send To's Desktop makes them.
fn create_shortcuts(area: &gtk::DrawingArea, state: &mut State, select: bool) {
    let sources = sources(state);
    let own = state
        .selected
        .iter()
        .any(|&i| state.items[i].file.is_none());
    let made = make_shortcuts(area, &sources, &desktop_dir(), Naming::ShortcutTo);
    let names: Vec<String> = made.iter().map(|(_, name)| name.clone()).collect();
    show_in_turn(area, state, &names);
    if select && !own {
        select_named(state, made.iter().map(|(_, name)| name));
    }
    area.queue_draw();
}

/// XP's Paste Shortcut, from the desktop's menu opened at `at`.
fn paste_shortcut(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>, at: (f64, f64)) {
    let (area, state) = (area.clone(), state.clone());
    glib::spawn_future_local(async move {
        let Some(clip) = file_clipboard::read(&area.clipboard()).await else {
            return;
        };
        let sources: Vec<Source> = clip.files.iter().cloned().map(Source::File).collect();
        let made = make_shortcuts(&area, &sources, &desktop_dir(), Naming::ShortcutTo);
        let mut s = state.borrow_mut();
        let (from, names): (Vec<_>, Vec<_>) = made
            .into_iter()
            .map(|(i, name)| (place_on_desktop(&s, &clip.files[i]), name))
            .unzip();
        let first = icon_at(at);
        let pasted: Vec<_> = spaced(&from, first).into_iter().zip(names).collect();
        place_at(&area, &mut s, &pasted, true);
    });
}

/// Follow the clipboard: the files cut to it, by this or another program, show faded.
fn watch_clipboard(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>) {
    let (area, state) = (area.downgrade(), Rc::downgrade(state));
    area.upgrade()
        .expect("the desktop's area")
        .clipboard()
        .connect_changed(move |clipboard| {
            let (clipboard, area, state) = (clipboard.clone(), area.clone(), state.clone());
            glib::spawn_future_local(async move {
                let cut = match file_clipboard::read_now(&clipboard).await {
                    Some(clip) if clip.cut => clip.files.iter().map(|f| f.uri().into()).collect(),
                    _ => BTreeSet::new(),
                };
                if let (Some(area), Some(state)) = (area.upgrade(), state.upgrade()) {
                    state.borrow_mut().cut = cut;
                    area.queue_draw();
                }
            });
        });
}

/// Move the selected icons' files to the Recycle Bin, once the user says yes: XP's Delete, from
/// the menu and the keyboard. Or `for_good`, delete them: Shift+Delete. Files dropped on the
/// Recycle Bin go without asking, as in XP.
///
/// Of XP's own icons it asks first, whether to take them off the desktop, and does nothing with the
/// Recycle Bin selected. Then it asks about the files, whatever the answer was.
fn delete(area: &gtk::DrawingArea, state: &Rc<RefCell<State>>, for_good: bool) {
    let (own, files) = {
        let s = state.borrow();
        let own: Vec<(String, String)> = (s.selected.iter().map(|&i| &s.items[i]))
            .filter(|it| it.file.is_none())
            .map(|it| (it.key.clone(), it.name.clone()))
            .collect();
        (own, selected_files(&s))
    };
    let Some(window) = area.root().and_downcast::<gtk::Window>() else {
        return;
    };
    if own.iter().any(|(key, _)| key == RECYCLE_BIN) {
        return;
    }
    let (area, state) = (area.clone(), state.clone());
    glib::spawn_future_local(async move {
        if !own.is_empty() {
            let text = about_own(&own, !files.is_empty());
            if message_box::yes_to_delete(&window, "Confirm Delete", &text).await {
                let off: Vec<_> = own.iter().map(|(key, _)| (key.as_str(), false)).collect();
                own_names::show(&off);
                reload(&area, &mut state.borrow_mut());
            }
        }
        ask_and_delete(&window, files, for_good).await;
    });
}

/// What XP asks before it takes its own icons, by their keys and names, off the desktop, perhaps
/// with `files`.
fn about_own(own: &[(String, String)], files: bool) -> String {
    let which = match own {
        [(_, name)] if !files => format!("the {name} icon"),
        _ => "these icons".to_owned(),
    };
    let documents = own.iter().any(|(key, _)| key == MY_DOCUMENTS);
    let after = match (own.len(), documents, files) {
        (1, true, _) => {
            "The contents of this folder will not be deleted. You can restore this icon to the \
             desktop using the Display control panel."
        }
        (1, false, false) => "To restore it later, go to Display in Control Panel.",
        (1, false, true) => {
            "One or more of the items you are about to delete cannot be restored from the Recycle \
             Bin.\nTo restore them later, go to Display in Control Panel."
        }
        (_, _, false) => "To restore them later, go to Control Panel.",
        (_, _, true) => {
            "Some of the items you are about to delete cannot be restored from the Recycle Bin.\n\
             To restore them later, go to Control Panel."
        }
    };
    format!("Are you sure you want to delete {which} from your desktop?\n\n{after}")
}

/// Move files to the Recycle Bin or delete them `for_good`, once the user says yes.
pub async fn ask_and_delete(window: &gtk::Window, files: Vec<gio::File>, for_good: bool) {
    let started = Instant::now();
    let Some(first) = files.first() else {
        return;
    };
    let (name, folder) = file_ops::name_and_folder(first).await;
    let what = match files.len() {
        1 if folder => Some(Deleted::Folder { name: &name }),
        // The job itself asks about a read-only file.
        1 if file_ops::read_only(first).await => None,
        1 => Some(Deleted::File { name: &name }),
        n => Some(Deleted::Several(n)),
    };
    if let Some(what) = what {
        let bin = (!for_good).then(recycle_bin::icon);
        let question = Question::Delete { what, bin };
        if message_box::ask(window, question, false).await != Answer::Yes {
            return;
        }
    }
    let job = if for_good { Job::Delete } else { Job::Recycle };
    file_ops::run(window, files, job, started).await;
}

/// XP's Undo, from the menu and Ctrl+Z.
fn undo_last(area: &gtk::DrawingArea) {
    if let Some(window) = area.root().and_downcast::<gtk::Window>() {
        glib::spawn_future_local(async move { undo::undo(&window).await });
    }
}

/// Do a job to files dropped on an icon. The desktop's watch sees them go.
fn run_job(area: &gtk::DrawingArea, files: Vec<gio::File>, job: Job) {
    let Some(window) = area.root().and_downcast::<gtk::Window>() else {
        return;
    };
    glib::spawn_future_local(async move {
        file_ops::run(&window, files, job, Instant::now()).await;
    });
}

/// The Start menu's programs with hot keys, by name, read again when what's installed changes.
struct ProgramKeys {
    _monitor: gio::AppInfoMonitor,
    keys: Vec<(String, gio::AppInfo)>,
}

thread_local!(static PROGRAM_KEYS: RefCell<Option<ProgramKeys>> = const { RefCell::new(None) });

fn program_keys() -> Vec<(String, gio::AppInfo)> {
    let mut keys: Vec<_> = (gio::AppInfo::all().into_iter())
        .filter(gio::AppInfo::should_show)
        .filter_map(|app| Some((Start::of_program(&app).hot_key?.code()?, app)))
        .collect();
    keys.sort_by_cached_key(|(_, app)| app.name().to_lowercase());
    keys
}

/// Have labwc bind the hot keys of the Start menu's programs and of the desktop's shortcuts.
fn bind_hot_keys(items: &[Item]) {
    let codes = PROGRAM_KEYS.with_borrow_mut(|programs| {
        let programs = programs.get_or_insert_with(|| {
            let monitor = gio::AppInfoMonitor::get();
            monitor.connect_changed(|_| {
                let keys = program_keys();
                PROGRAM_KEYS.with_borrow_mut(|programs| {
                    if let Some(programs) = programs {
                        programs.keys = keys;
                    }
                });
                DESKTOP.with(|d| {
                    if let Some((_, state)) = d.borrow().as_ref() {
                        bind_hot_keys(&state.borrow().items);
                    }
                });
            });
            ProgramKeys {
                _monitor: monitor,
                keys: program_keys(),
            }
        });
        let codes = programs.keys.iter().map(|(code, _)| code.clone());
        let mut codes: Vec<String> = codes.chain(items.iter().filter_map(hot_key_of)).collect();
        codes.sort();
        codes.dedup();
        codes
    });
    hot_key::bind(&codes);
}

/// Open the shortcut with this hot key: if several have it, the one XP gives it to at logon, the
/// first by name in the Start menu, or else on the desktop.
pub fn open_hot_key(code: &str) {
    let program = PROGRAM_KEYS.with_borrow(|programs| {
        let (_, app) = (programs.as_ref()?.keys.iter()).find(|(key, _)| key == code)?;
        Some(app.clone())
    });
    let found = DESKTOP.with(|d| {
        let d = d.borrow();
        let (area, state) = d.as_ref()?;
        let state = state.borrow();
        let item = (state.items.iter()).find(|item| hot_key_of(item).as_deref() == Some(code));
        Some((area.upgrade()?, item.map(Item::opening)))
    });
    match (program, found) {
        (Some(app), found) => {
            let window = found.and_then(|(area, _)| area.root().and_downcast::<gtk::Window>());
            usage::launch(window.as_ref(), &app);
        }
        (None, Some((area, Some(opening)))) => open(&area, vec![opening]),
        _ => {}
    }
}

/// A shortcut's hot key, as labwc writes it.
fn hot_key_of(item: &Item) -> Option<String> {
    let file = item.opening().shortcut?;
    Start::of_file(&file).hot_key?.code()
}

/// Open icons in turn. XP asks whether to delete a shortcut to what's gone: for good, not to
/// the Recycle Bin.
fn open(area: &impl IsA<gtk::Widget>, icons: Vec<Opening>) {
    let area = area.clone();
    glib::spawn_future_local(async move {
        let mut prints = Vec::new();
        for Opening { open, shortcut } in icons {
            let start = shortcut.as_ref().map(Start::of_file).unwrap_or_default();
            if let Some((file, name)) = shortcut.and_then(|f| shortcut::gone(&f).map(|n| (f, n))) {
                let Some(window) = area.root().and_downcast::<gtk::Window>() else {
                    return;
                };
                let question = Question::ShortcutGone { name: &name };
                if message_box::ask(&window, question, false).await == Answer::Yes {
                    file_ops::run(&window, vec![file], Job::Delete, Instant::now()).await;
                }
                continue;
            }
            match open {
                Open::Uri(uri) => {
                    let window = area.root().and_downcast::<gtk::Window>();
                    open_with::open_as(window.as_ref(), &uri, start);
                }
                Open::App(app) => {
                    let window = area.root().and_downcast::<gtk::Window>();
                    crate::usage::launch(window.as_ref(), &app);
                }
                Open::With(app, file) => crate::usage::open_with(&app, &[file]),
                Open::Print(file) => prints.push(file),
            }
        }
        if let Some(window) = area.root().and_downcast::<gtk::Window>()
            && !prints.is_empty()
        {
            print::print(&window, &prints).await;
        }
    });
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
        if state.view.hidden {
            return Vec::new();
        }
        let active = widget
            .root()
            .and_downcast::<gtk::Window>()
            .is_some_and(|w| w.is_active())
            && state.rename.is_none();
        let (ox, oy) = (origin.0 as i32, origin.1 as i32);
        state
            .placed
            .iter()
            .zip(&state.items)
            .enumerate()
            .map(|(i, (p, item))| {
                let selected = state.selected.contains(&i);
                let focused = state.focused == Some(i);
                let whole = selected && focused && active;
                let (label, bounds) = (p.label_rect(whole), p.bounds(whole));
                let mut line = format!(
                    "item {},{} {}x{} icon {},{} {}x{} label {},{} {}x{}",
                    ox + p.x,
                    oy + p.y,
                    bounds.width,
                    bounds.height,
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
                if focused {
                    line.push_str(" focused");
                }
                if state.look(i, active).cut {
                    line.push_str(" cut");
                }
                let _ = write!(line, " {:?}", item.name);
                line
            })
            .collect()
    })
}
