//! XP's Open dialog (comdlg32's GetOpenFileName), as the Browse... buttons of Run, Open With,
//! Change Icon and Display Properties open it, with its List, Icons and Tiles views (the
//! last two in file_view.rs) and Details (details.rs), and its Save As dialog (GetSaveFileName),
//! as Themes' Save As... does (scene `display-themes-save`). Laid out as XP's, which grows
//! from its grip or edges and keeps its size until the program that opened it ends, here the
//! shell (`xp.sh probe windows`, scenes `open-dialog*`).
//!
//! As seen in XP:
//!
//! - The list runs down, then across, in columns as wide as its widest name, and has room for its
//!   scroll bar whether it shows or not. It scrolls by whole columns.
//! - Selecting a file puts its name in File name; selecting a folder leaves what's there. Open and
//!   Enter take whichever was touched last: what's selected, or the name.
//! - A name may be a path, or a pattern, which then chooses the files that show in place of Files
//!   of type's, in other folders too until another type is picked.
//! - Going elsewhere keeps the name, except that a folder's path typed there is selected.
//! - It opens in List, and keeps the view picked as it goes from folder to folder. But My Recent
//!   Documents opens in Details each time, and another view picked there is for that visit.
//! - My Computer's drives and folders are in groups, but in List (drives.rs).
//! - Look in lists the desktop's places and My Computer's, and the folders down to the one shown.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Instant;

use gdk4_wayland::prelude::*;
use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib, pango};

use crate::balloon::Balloon;
use crate::browse::{self, COMMAND, FACE, HIGHLIGHT, SEARCH_TIME, WHITE, set_color};
use crate::desktop::{self, Listed, themed};
use crate::desktop_icon::{Look, Rect, focus_rect, icon_surface};
use crate::details::{self, About, Columns, Part, Rank, Touch};
use crate::drives::{self, Drive, Group, Layout};
use crate::file_view::{self, Grid, ICONS, Labelled, State, Step, View};
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS, MY_NETWORK_PLACES};
use crate::popup_menu::{self, Entry, Item};
use crate::tiled::Tiled;
use crate::{dialogs, luna, message_box, notifications, own_icons, recent, thumbnails};

/// Its client area, as it first opens, which is its smallest.
const SIZE: (i32, i32) = (555, 385);
/// An item's height, where its label is, and the label's text in that.
const ROW: i32 = 17;
const LABEL_X: i32 = 16;
const TEXT: (i32, i32) = (2, 2);
/// How much wider than its text a label is, a column, and the box to edit a name.
const AROUND_TEXT: i32 = 4;
const AROUND_COLUMN: i32 = 28;
const AROUND_EDIT: i32 = 20;
/// The narrowest column.
const COLUMN: i32 = 96;
/// Where that box is, from the label.
const EDIT_LEFT: i32 = 2;
/// How much further in each level of Look in's list is.
const INDENT: i32 = 10;
const BAR: i32 = 17;
/// What a key scrolls Details sideways.
const SIDEWAYS: i32 = 5;

/// What a type of files takes.
#[derive(Clone, Copy)]
pub enum Kind {
    All,
    /// By the ends of their names, in lower case.
    Suffixes(&'static [&'static str]),
    /// Files that can be run.
    Executables,
    /// Those, and programs' desktop entries.
    Programs,
}

impl Kind {
    fn takes(self, path: &Path) -> bool {
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match self {
            Kind::All => true,
            Kind::Suffixes(suffixes) => suffixes.contains(&extension.as_str()),
            Kind::Executables => dialogs::is_executable_file(path),
            Kind::Programs => extension == "desktop" || dialogs::is_executable_file(path),
        }
    }
}

/// What it's opened for.
pub struct Purpose {
    pub title: &'static str,
    /// Files of type's, the first chosen.
    pub kinds: &'static [(&'static str, Kind)],
    /// The folder it opens in.
    pub folder: PathBuf,
    /// What File name has at first.
    pub name: String,
    /// The end of the window's ID, which labwc places it by (compositor/labwc/rc.xml).
    pub from: &'static str,
    /// Whether it's to save a file, comdlg32's GetSaveFileName: it gives the name it's to have,
    /// once it's asked about one that's there.
    pub save: bool,
}

/// What it can show.
#[derive(Clone)]
enum Place {
    Recent,
    Desktop,
    Documents,
    Computer,
    Network,
    Folder(gio::File),
}

impl Place {
    /// The place a folder is, My Documents and the desktop by their own names.
    fn of(dir: &gio::File) -> Place {
        if dir.equal(&desktop::documents_dir()) {
            Place::Documents
        } else if dir.equal(&desktop::desktop_dir()) {
            Place::Desktop
        } else {
            Place::Folder(dir.clone())
        }
    }

    fn dir(&self) -> Option<gio::File> {
        match self {
            Place::Desktop => Some(desktop::desktop_dir()),
            Place::Documents => Some(desktop::documents_dir()),
            Place::Network => Some(gio::File::for_uri(desktop::NETWORK)),
            Place::Folder(dir) => Some(dir.clone()),
            Place::Recent | Place::Computer => None,
        }
    }

    fn is(&self, other: &Place) -> bool {
        match (self, other) {
            (Place::Folder(a), Place::Folder(b)) => a.equal(b),
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    /// Where Up One Level goes. `drives` are My Computer's.
    fn up(&self, drives: &[Listed]) -> Option<Place> {
        match self {
            Place::Recent | Place::Desktop => None,
            Place::Documents | Place::Computer | Place::Network => Some(Place::Desktop),
            Place::Folder(dir) if drives.iter().any(|drive| drive.file.equal(dir)) => {
                Some(Place::Computer)
            }
            Place::Folder(dir) => Some(dir.parent().map_or(Place::Computer, |up| Place::of(&up))),
        }
    }

    fn name(&self) -> String {
        match self {
            Place::Recent => "My Recent Documents".into(),
            Place::Desktop => "Desktop".into(),
            Place::Documents => own_names::name(MY_DOCUMENTS),
            Place::Computer => own_names::name(MY_COMPUTER),
            Place::Network => own_names::name(MY_NETWORK_PLACES),
            Place::Folder(dir) => dir
                .basename()
                .map(|name| glib::filename_display_name(name).into())
                .unwrap_or_default(),
        }
    }

    fn icon(&self) -> gio::Icon {
        match self {
            Place::Recent => themed("document-open-recent"),
            Place::Desktop => themed("user-desktop"),
            Place::Documents => own_icons::icon("folder-documents"),
            Place::Computer => own_icons::icon("computer"),
            Place::Network => own_icons::icon("network-workgroup"),
            Place::Folder(dir) => dir
                .query_info(
                    "standard::icon",
                    gio::FileQueryInfoFlags::NONE,
                    gio::Cancellable::NONE,
                )
                .ok()
                .and_then(|info| info.icon())
                .map_or_else(|| themed("folder"), desktop::file_icon),
        }
    }
}

/// The places bar's, and what their tooltips say.
const PLACES: [(Place, &str); 5] = [
    (Place::Recent, "Shows recently opened files and folders."),
    (
        Place::Desktop,
        "Shows the files, folders, program shortcuts, and other items on the desktop.",
    ),
    (
        Place::Documents,
        "Contains letters, reports, and other documents and files.",
    ),
    (
        Place::Computer,
        "Shows the disk drives and hardware connected to this computer.",
    ),
    (
        Place::Network,
        "Shows shortcuts to Web sites, network computers, and FTP sites.",
    ),
];

/// Those the desktop lists before what's on it.
const OWN: [Place; 3] = [Place::Documents, Place::Computer, Place::Network];

/// A row of Look in's list.
#[derive(Clone)]
struct Level {
    place: Place,
    name: String,
    icon: gio::Icon,
    depth: i32,
}

/// Look in's list while `here` shows, and which row that is.
fn levels(here: &Place, drives: &[Listed]) -> (Vec<Level>, usize) {
    let level = |place: Place, depth| Level {
        name: place.name(),
        icon: place.icon(),
        place,
        depth,
    };
    let mut levels = vec![
        level(Place::Recent, 0),
        level(Place::Desktop, 0),
        level(Place::Documents, 1),
        level(Place::Computer, 1),
    ];
    levels.extend(drives.iter().map(|drive| Level {
        place: Place::of(&drive.file),
        name: drive.name.clone(),
        icon: drive.icon.clone(),
        depth: 2,
    }));
    levels.push(level(Place::Network, 1));

    // The folders from `here` up to one that's there.
    let mut down = Vec::new();
    let mut at = here.clone();
    let mut row = loop {
        if let Some(row) = levels.iter().position(|level| level.place.is(&at)) {
            break row;
        }
        let up = at.up(drives).unwrap_or(Place::Desktop);
        down.push(at);
        at = up;
    };
    // XP has the desktop's own folders after its places.
    let mut depth = levels[row].depth;
    if matches!(at, Place::Desktop) && !down.is_empty() {
        row = levels.len() - 1;
    }
    for place in down.into_iter().rev() {
        (row, depth) = (row + 1, depth + 1);
        levels.insert(row, level(place, depth));
    }
    // An open folder is the one shown.
    if browse::is_plain_folder(&levels[row].icon) {
        levels[row].icon = gio::ThemedIcon::from_names(&["folder-open", "folder"]).upcast();
    }
    (levels, row)
}

/// What a typed name asks for.
#[derive(Debug, PartialEq)]
enum Typed {
    /// A pattern, and the folder before it.
    Pattern(Option<PathBuf>, String),
    Path(PathBuf),
}

/// What `text` names, from the folder `here`.
fn typed(text: &str, here: &Path, home: &Path) -> Typed {
    let text = text.trim();
    let text = text
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(text);
    let path = |text: &str| match text.strip_prefix('~') {
        Some("") => home.to_owned(),
        Some(rest) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => here.join(text),
    };
    let name = text.rfind('/').map_or(0, |slash| slash + 1);
    let (dir, name) = text.split_at(name);
    if name.contains(['*', '?']) {
        let dir = Some(dir).filter(|dir| !dir.is_empty()).map(path);
        return Typed::Pattern(dir, name.to_owned());
    }
    Typed::Path(path(text))
}

/// Whether a name fits a pattern of * and ?, whatever its case.
fn fits(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.to_lowercase(), name.to_lowercase());
    let (pattern, name): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), name.chars().collect());
    // The last * passed, and how much of the name it holds.
    let (mut p, mut n, mut star) = (0, 0, None);
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == '?' || c == name[n] => (p, n) = (p + 1, n + 1),
            _ => {
                let Some((at, held)) = star else {
                    return false;
                };
                star = Some((at, held + 1));
                (p, n) = (at + 1, held + 1);
            }
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// How many rows a column has in a view this high, without a scroll bar.
fn rows_in(height: i32) -> usize {
    ((height - BAR) / ROW).max(1) as usize
}

struct Dialog {
    title: &'static str,
    kinds: &'static [(&'static str, Kind)],
    save: bool,
    window: gtk::ApplicationWindow,
    look_in: gtk::DropDown,
    /// Whether Look in is being filled, not chosen from.
    filling: Cell<bool>,
    levels: RefCell<Vec<Level>>,
    /// Back, Up One Level, Create New Folder and the View Menu.
    tools: [gtk::Button; 4],
    places: Vec<gtk::Button>,
    area: gtk::DrawingArea,
    /// List's, in columns, and Details', in pixels.
    across: gtk::Adjustment,
    /// Details', in rows, and the other views' and groups', in pixels.
    down: gtk::Adjustment,
    /// What's around the list, whose size its scroll bars don't change.
    list: gtk::Box,
    view: Cell<View>,
    /// The view that isn't My Recent Documents' or My Pictures' own.
    kept: Cell<View>,
    /// Details' header and columns, how the pointer has a title, and the column whose edge it
    /// drags, with its width less where that began.
    header: gtk::DrawingArea,
    columns: RefCell<Columns>,
    touch: Cell<Option<Touch>>,
    edge: Cell<Option<(usize, i32)>>,
    /// The box over a new folder's name, and which item it's over.
    name_box: gtk::Entry,
    balloon: Rc<Balloon>,
    editing: Cell<Option<usize>>,
    /// While a message box says why a name can't be.
    refused: Cell<bool>,
    entry: gtk::Entry,
    types: gtk::DropDown,
    open: gtk::Button,
    cancel: gtk::Button,
    here: RefCell<Place>,
    back: RefCell<Vec<Place>>,
    /// Counts what's been gone to: a folder read too late isn't shown.
    going: Cell<u32>,
    /// All that's in it, and those that show, by their place there.
    listed: RefCell<Vec<Listed>>,
    items: RefCell<Vec<usize>>,
    /// My Computer's groups, with how many of `items` each has, and what they're by.
    groups: RefCell<Vec<(Group, usize)>>,
    group_by: Cell<details::Column>,
    /// How many items across they have.
    group_columns: Cell<usize>,
    pattern: RefCell<Option<String>>,
    column: Cell<i32>,
    selected: Cell<Option<usize>>,
    focused: Cell<usize>,
    /// Whether what's selected was touched after the name.
    picked: Cell<bool>,
    /// Whether the focus shows: XP shows it from the first key on.
    cues: Cell<bool>,
    search: RefCell<(String, Option<Instant>)>,
    icons: RefCell<HashMap<(String, i32), Option<Pixbuf>>>,
    /// What tiles say under the names of `listed`, once they've shown.
    lines: RefCell<HashMap<usize, Vec<String>>>,
    /// Their thumbnails, once they've shown, or that they have none, and whether more are being read.
    thumbnails: RefCell<HashMap<usize, Option<Pixbuf>>>,
    reading: Cell<bool>,
    /// What Details says of them, and what it's from.
    cells: RefCell<HashMap<usize, Vec<String>>>,
    about: RefCell<HashMap<usize, About>>,
    chosen: Box<dyn Fn(&Path)>,
}

thread_local! {
    static OPEN: RefCell<Weak<Dialog>> = const { RefCell::new(Weak::new()) };
    /// The size it was left at.
    static KEPT: Cell<(i32, i32)> = const { Cell::new(SIZE) };
}

/// Open it for `owner`. `chosen` gets the path of the file that's chosen.
pub fn open(owner: &gtk::Window, purpose: Purpose, chosen: impl Fn(&Path) + 'static) {
    let (width, height) = KEPT.get();
    let window = gtk::ApplicationWindow::builder()
        .title(purpose.title)
        .default_width(width)
        .default_height(height)
        .build();
    window.add_css_class("open-dialog");
    window.set_application(owner.application().as_ref());
    dialogs::keep_access_keys(&window, message_box::cues());
    dialogs::keep_focus(&window, message_box::cues());
    message_box::follow_input(&window);

    let label = |text: &str, target: &gtk::Widget, width: i32| {
        gtk::Label::builder()
            .label(text)
            .use_underline(true)
            .mnemonic_widget(target)
            .width_request(width)
            .xalign(0.0)
            .valign(gtk::Align::Start)
            .margin_top(5)
            .build()
    };
    let line = |margin_top: i32| {
        gtk::Box::builder()
            .margin_top(margin_top)
            .margin_end(6)
            .build()
    };

    let look_in = gtk::DropDown::builder()
        .css_classes(["look-in"])
        .hexpand(true)
        .valign(gtk::Align::Start)
        .height_request(22)
        .build();
    notifications::without_scroll_bar(&look_in);
    dialogs::combo_keys(&look_in);
    let say = |opening: &'static str, saving| if purpose.save { saving } else { opening };
    let look_in_label = label(say("Look _in:", "Save _in:"), look_in.upcast_ref(), 86);
    look_in_label.set_xalign(1.0);
    look_in_label.set_margin_top(4);
    look_in_label.set_margin_start(6);
    look_in_label.set_margin_end(7);
    let tools = [
        tool("back", "go-previous", "Go To Last Folder Visited"),
        tool("up", "go-up", "Up One Level"),
        tool("new-folder", "folder-new", "Create New Folder"),
        tool("views", "view-list", "View Menu"),
    ];
    let bar = gtk::Box::builder()
        .margin_start(12)
        .margin_end(78)
        .valign(gtk::Align::Start)
        .build();
    for button in &tools {
        bar.append(button);
    }
    dialogs::one_stop(&tools);
    let top = line(7);
    for widget in [
        look_in_label.upcast_ref::<gtk::Widget>(),
        look_in.upcast_ref(),
        bar.upcast_ref(),
    ] {
        top.append(widget);
    }

    let (places_bar, places) = places_bar();

    let area = gtk::DrawingArea::builder()
        .focusable(true)
        .hexpand(true)
        .vexpand(true)
        .build();
    let name_box = gtk::Entry::builder()
        .css_classes(["name"])
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .width_chars(0)
        .max_width_chars(0)
        .visible(false)
        .build();
    let view = gtk::Overlay::builder()
        .child(&area)
        .overflow(gtk::Overflow::Hidden)
        .build();
    view.add_overlay(&name_box);
    let across = gtk::Adjustment::new(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    let scroll_bar = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&across));
    scroll_bar.set_visible(false);
    // Only when there's more than fits.
    across.connect_changed({
        let scroll_bar = scroll_bar.downgrade();
        move |across| {
            if let Some(scroll_bar) = scroll_bar.upgrade() {
                scroll_bar.set_visible(across.upper() > across.page_size());
            }
        }
    });
    let down = gtk::Adjustment::new(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    let down_bar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&down));
    down_bar.set_visible(false);
    down.connect_changed({
        let down_bar = down_bar.downgrade();
        move |down| {
            if let Some(down_bar) = down_bar.upgrade() {
                down_bar.set_visible(down.upper() - down.lower() > down.page_size());
            }
        }
    });
    let header = gtk::DrawingArea::builder()
        .content_height(details::HEADER)
        .visible(false)
        .build();
    let headed = gtk::Box::new(gtk::Orientation::Vertical, 0);
    headed.append(&header);
    headed.append(&view);
    let beside = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    beside.append(&headed);
    beside.append(&down_bar);
    let list = gtk::Box::builder()
        .css_classes(["files"])
        .orientation(gtk::Orientation::Vertical)
        .margin_end(6)
        .build();
    // Between both bars is a corner that's neither's.
    let corner = gtk::Box::builder()
        .css_classes(["corner"])
        .width_request(BAR)
        .build();
    down_bar
        .bind_property("visible", &corner, "visible")
        .sync_create()
        .build();
    scroll_bar.set_hexpand(true);
    let below = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    below.append(&scroll_bar);
    below.append(&corner);
    scroll_bar
        .bind_property("visible", &below, "visible")
        .sync_create()
        .build();
    list.append(&beside);
    list.append(&below);

    let entry = gtk::Entry::builder()
        .css_classes(["combo"])
        .hexpand(true)
        .width_chars(1)
        .activates_default(true)
        .build();
    let drop = gtk::Button::builder()
        .css_classes(["combo"])
        .focusable(false)
        .build();
    let combo = gtk::Box::builder()
        .css_name("combobox")
        .hexpand(true)
        .valign(gtk::Align::Start)
        .height_request(22)
        .build();
    combo.append(&entry);
    combo.append(&drop);
    let names: Vec<&str> = purpose.kinds.iter().map(|(name, _)| *name).collect();
    let types = gtk::DropDown::from_strings(&names);
    types.set_hexpand(true);
    types.set_valign(gtk::Align::Start);
    types.set_margin_top(2);
    types.set_size_request(-1, 21);
    notifications::without_scroll_bar(&types);
    dialogs::combo_keys(&types);
    let button = |label: &str| {
        let button = gtk::Button::with_mnemonic(label);
        button.set_size_request(75, 23);
        button.set_margin_start(33);
        button
    };
    let (open, cancel) = (button(say("_Open", "_Save")), button("Cancel"));
    let named = line(9);
    let typed = line(3);
    for (line, text, widget, button) in [
        (
            &named,
            "File _name:",
            combo.upcast_ref::<gtk::Widget>(),
            &open,
        ),
        (
            &typed,
            say("Files of _type:", "Save as _type:"),
            types.upcast_ref(),
            &cancel,
        ),
    ] {
        let target = if line == &named {
            entry.upcast_ref()
        } else {
            widget
        };
        let label = label(text, target, 94);
        label.set_margin_start(2);
        line.append(&label);
        line.append(widget);
        line.append(button);
    }
    typed.set_margin_bottom(8);

    let right = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right.append(&list);
    right.append(&named);
    right.append(&typed);
    let under = gtk::Box::builder().margin_top(7).spacing(6).build();
    under.append(&places_bar);
    under.append(&right);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.set_size_request(SIZE.0, SIZE.1);
    column.append(&top);
    column.append(&under);
    let content = gtk::Overlay::builder().child(&column).build();
    content.add_overlay(&browse::grip(&window));
    window.set_child(Some(&content));
    window.set_default_widget(Some(&open));

    let balloon = Balloon::new(&area, false, || {});
    let dialog = Rc::new(Dialog {
        title: purpose.title,
        kinds: purpose.kinds,
        save: purpose.save,
        window: window.clone(),
        look_in,
        filling: Cell::new(false),
        levels: RefCell::default(),
        tools,
        places,
        area,
        across,
        down,
        list,
        view: Cell::new(View::List),
        kept: Cell::new(View::List),
        header,
        columns: RefCell::new(Columns::of_folder()),
        touch: Cell::new(None),
        edge: Cell::new(None),
        name_box,
        balloon,
        editing: Cell::new(None),
        refused: Cell::new(false),
        entry,
        types,
        open,
        cancel,
        here: RefCell::new(Place::Computer),
        back: RefCell::default(),
        going: Cell::new(0),
        listed: RefCell::default(),
        items: RefCell::default(),
        groups: RefCell::default(),
        group_by: Cell::new(details::Column::Type),
        group_columns: Cell::new(0),
        pattern: RefCell::default(),
        column: Cell::new(1),
        selected: Cell::new(None),
        focused: Cell::new(0),
        picked: Cell::new(false),
        cues: Cell::new(message_box::cues()),
        search: RefCell::default(),
        icons: RefCell::default(),
        lines: RefCell::default(),
        thumbnails: RefCell::default(),
        reading: Cell::new(false),
        cells: RefCell::default(),
        about: RefCell::default(),
        chosen: Box::new(chosen),
    });
    dialog.connect();
    dialogs::close_on_escape(&window);
    // The window holds it, until it closes.
    window.connect_close_request({
        let dialog = Cell::new(Some(dialog.clone()));
        move |window| {
            KEPT.set((window.width(), window.height()));
            dialog.take();
            glib::Propagation::Proceed
        }
    });
    window.connect_unmap({
        let owner = owner.downgrade();
        move |_| {
            if let Some(owner) = owner.upgrade() {
                message_box::give_keyboard(&owner);
            }
        }
    });
    OPEN.with(|open| open.replace(Rc::downgrade(&dialog)));

    let id = format!("winxp-file-open-{}", purpose.from);
    glib::spawn_future_local(async move {
        // XP has it filled when it shows.
        let folder = Place::of(&gio::File::for_path(&purpose.folder));
        if !dialog.show_place(folder).await {
            dialog.show_place(Place::Documents).await;
        }
        dialog.entry.set_text(&purpose.name);
        dialog.name_again();
        dialog.window.present();
        if let Some(toplevel) = dialog
            .window
            .surface()
            .and_downcast::<gdk4_wayland::WaylandToplevel>()
        {
            toplevel.set_application_id(&id);
        }
    });
    message_box::modal_to(window.upcast_ref(), owner);
}

/// A button of the tool bar, with shell32's image, or the theme's `icon`.
fn tool(name: &str, icon: &str, tip: &str) -> gtk::Button {
    let image = gtk::Image::builder()
        .pixel_size(16)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .build();
    let button = gtk::Button::builder()
        .css_classes(["tool"])
        .tooltip_text(tip)
        .build();
    match luna::open_tool(name) {
        Some(normal) => {
            let disabled = greyed(&normal).unwrap_or_else(|| normal.clone());
            let show = move |button: &gtk::Button| {
                let pixbuf = if button.is_sensitive() {
                    &normal
                } else {
                    &disabled
                };
                let image = first_image(button.upcast_ref());
                if let Some(image) = image {
                    image.set_paintable(Some(&gdk::Texture::for_pixbuf(pixbuf)));
                }
            };
            button.connect_sensitive_notify(show.clone());
            button.connect_realize(show);
        }
        None => image.set_icon_name(Some(icon)),
    }
    if name == "views" {
        button.add_css_class("wide");
        let arrow = gtk::DrawingArea::builder()
            .content_width(7)
            .content_height(16)
            .build();
        arrow.set_draw_func(|area, cr, _, _| {
            popup_menu::fill(area, cr, &[(2, 7, 5, 1), (3, 8, 3, 1), (4, 9, 1, 1)], 0);
        });
        let both = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        both.append(&image);
        both.append(&arrow);
        button.set_child(Some(&both));
    } else {
        button.set_child(Some(&image));
    }
    button
}

/// An image as comctl32 draws it disabled (ILS_SATURATE): grey, as bright as it was with red and
/// blue swapped, at 150/255.
fn greyed(pixbuf: &Pixbuf) -> Option<Pixbuf> {
    let pixbuf = pixbuf.add_alpha(false, 0, 0, 0).ok()?;
    let (w, h, stride) = (pixbuf.width(), pixbuf.height(), pixbuf.rowstride());
    let mut bytes = pixbuf.read_pixel_bytes().to_vec();
    for row in bytes.chunks_mut(stride as usize) {
        for pixel in row.as_chunks_mut::<4>().0.iter_mut().take(w as usize) {
            let [r, g, b, a] = pixel.map(f64::from);
            let grey = (0.0722 * r + 0.7152 * g + 0.2126 * b).round() as u8;
            *pixel = [grey, grey, grey, (a * 150.0 / 255.0).round() as u8];
        }
    }
    let bytes = glib::Bytes::from_owned(bytes);
    Some(Pixbuf::from_bytes(
        &bytes,
        Colorspace::Rgb,
        true,
        8,
        w,
        h,
        stride,
    ))
}

/// The places bar, whose last place is cut off at its first height, and its buttons.
fn places_bar() -> (gtk::Widget, Vec<gtk::Button>) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let buttons: Vec<gtk::Button> = PLACES
        .iter()
        .map(|(place, tip)| {
            let icon = dialogs::static_gicon(&place.icon(), false, false);
            icon.set_halign(gtk::Align::Center);
            let label = gtk::Label::builder()
                .label(place.name())
                .wrap(true)
                .justify(gtk::Justification::Center)
                .max_width_chars(1)
                // Even, as the 87px it's in are odd: XP rounds the middle down, GTK up.
                .width_request(78)
                .lines(2)
                .build();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 1);
            content.append(&icon);
            content.append(&label);
            let button = gtk::Button::builder()
                .css_classes(["place"])
                .tooltip_text(*tip)
                .child(&content)
                .build();
            button.set_size_request(87, 71);
            column.append(&button);
            button
        })
        .collect();
    dialogs::one_stop(&buttons);
    let clip = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::External)
        .child(&column)
        .vexpand(true)
        .build();
    // It doesn't scroll.
    clip.vadjustment()
        .connect_value_changed(|at| at.set_value(0.0));
    let bar = gtk::Overlay::builder()
        .css_classes(["places"])
        .margin_start(6)
        .margin_bottom(11)
        .width_request(87)
        .build();
    if let Some(texture) = luna::open_places() {
        bar.set_child(Some(&Tiled::new(texture, 4, 4, 4, 4)));
        bar.add_overlay(&clip);
    } else {
        bar.set_child(Some(&clip));
    }
    (bar.upcast(), buttons)
}

/// The first image in a widget, however deep.
fn first_image(widget: &gtk::Widget) -> Option<gtk::Image> {
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(image) = c.downcast_ref::<gtk::Image>() {
            return Some(image.clone());
        }
        if let Some(image) = first_image(&c) {
            return Some(image);
        }
        child = c.next_sibling();
    }
    None
}

/// A 16px icon as a selected one's drawn.
fn tinted(icon: &gio::Icon) -> Option<gdk::Texture> {
    let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
    let pixbuf = desktop::pixbuf(&theme, icon, 16)?;
    let look = Look {
        tinted: true,
        ..Look::NORMAL
    };
    let mut surface = icon_surface(&pixbuf, look).ok()?;
    let (width, height, stride) = (surface.width(), surface.height(), surface.stride());
    let bytes = glib::Bytes::from(&*surface.data().ok()?);
    let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
    Some(gdk::MemoryTexture::new(width, height, format, &bytes, stride as usize).upcast())
}

/// The rows of Look in: an icon and a name, in the list as far in as its level.
fn level_factory(in_list: bool) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.append(&gtk::Image::builder().pixel_size(16).build());
        row.append(&gtk::Label::new(None));
        item.set_child(Some(&row));
    });
    let show = move |item: &gtk::ListItem| {
        let level = item.item().and_downcast::<glib::BoxedAnyObject>();
        let (Some(level), Some(row)) = (level, item.child()) else {
            return;
        };
        let level = level.borrow::<Level>();
        let image = row.first_child().and_downcast::<gtk::Image>();
        let label = row.last_child().and_downcast::<gtk::Label>();
        if let (Some(image), Some(label)) = (image, label) {
            match tinted(&level.icon).filter(|_| in_list && item.is_selected()) {
                Some(tinted) => image.set_paintable(Some(&tinted)),
                None => image.set_from_gicon(&level.icon),
            }
            image.set_margin_start(if in_list { level.depth * INDENT } else { 0 });
            label.set_label(&level.name);
        }
    };
    factory.connect_bind(move |_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            show(item);
            // It's selected by the pointer too.
            item.connect_selected_notify(show);
        }
    });
    factory
}

impl Dialog {
    fn connect(self: &Rc<Self>) {
        self.connect_area();
        self.connect_header();
        self.connect_controls();
        let (place, end) = (Rc::downgrade(self), Rc::downgrade(self));
        browse::connect_name(
            &self.name_box,
            &self.balloon,
            move || {
                if let Some(dialog) = place.upgrade() {
                    dialog.place_name_box();
                }
            },
            move |commit, by_key| {
                if let Some(dialog) = end.upgrade() {
                    dialog.end_edit(commit);
                    if by_key && dialog.editing.get().is_none() {
                        dialog.area.grab_focus();
                    }
                }
            },
        );
    }

    fn connect_area(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |area, cr, width, _| {
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            if let Err(e) = dialog.draw(area, cr, width) {
                log!("cannot draw the files: {e}");
            }
            dialog.read_thumbnails();
        });
        let weak = Rc::downgrade(self);
        self.area.connect_resize(move |_, _, _| {
            if let Some(dialog) = weak.upgrade() {
                let columns = dialog.group_columns.get();
                dialog.fit();
                if dialog.group_columns.get() != columns && dialog.grouped().is_some() {
                    dialog.bring_in(dialog.focused.get());
                }
            }
        });
        let weak = Rc::downgrade(self);
        self.across.connect_value_changed(move |across| {
            // By whole columns.
            let whole = across.value().round();
            if whole != across.value() {
                across.set_value(whole);
            } else if let Some(dialog) = weak.upgrade() {
                dialog.place_name_box();
                dialog.area.queue_draw();
                dialog.header.queue_draw();
            }
        });
        let weak = Rc::downgrade(self);
        self.down.connect_value_changed(move |down| {
            let whole = down.value().round();
            if whole != down.value() {
                down.set_value(whole);
            } else if let Some(dialog) = weak.upgrade() {
                dialog.place_name_box();
                dialog.area.queue_draw();
            }
        });
        let weak = Rc::downgrade(self);
        self.area.connect_has_focus_notify(move |area| {
            area.queue_draw();
            if let Some(dialog) = weak.upgrade()
                && area.has_focus()
            {
                dialog.picked.set(dialog.selected.get().is_some());
                dialog.window.set_default_widget(Some(&dialog.open));
            }
        });
        let area = self.area.downgrade();
        self.window.connect_is_active_notify(move |_| {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        });

        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, presses, x, y| {
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            dialog.area.grab_focus();
            // A name that was refused is being typed again.
            if dialog.editing.get().is_some() {
                return;
            }
            let at = dialog.at(x as i32, y as i32);
            dialog.select(at);
            if presses == 2 && at.is_some() {
                dialog.accept();
            }
        });
        self.area.add_controller(press);
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let weak = Rc::downgrade(self);
        scroll.connect_scroll(move |_, _, notches| {
            if let Some(dialog) = weak.upgrade() {
                let by = match dialog.grid() {
                    Some(grid) => (&dialog.down, f64::from(grid.line)),
                    None if dialog.in_details() => (&dialog.down, dialog.down.step_increment()),
                    None => (&dialog.across, 1.0),
                };
                (by.0).set_value(by.0.value() + (notches * 3.0 * by.1).round());
            }
            glib::Propagation::Stop
        });
        self.area.add_controller(scroll);
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| match weak.upgrade() {
            Some(dialog) if !mods.intersects(COMMAND) => dialog.key(key),
            _ => glib::Propagation::Proceed,
        });
        self.area.add_controller(keys);
    }

    /// Details' header: titles sort, and edges are dragged, or fit their columns.
    fn connect_header(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.header.set_draw_func(move |header, cr, width, _| {
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            let layout = header.create_pango_layout(None);
            let (columns, touch) = (dialog.columns.borrow(), dialog.touch.get());
            let scrolled = dialog.across.value() as i32;
            if let Err(e) = details::draw_header(cr, &layout, &columns, touch, scrolled, width) {
                log!("cannot draw the columns: {e}");
            }
        });
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_motion(move |_, x, _| {
            if let Some(dialog) = weak.upgrade()
                && !matches!(dialog.touch.get(), Some(Touch::Pressed(_)))
                && dialog.edge.get().is_none()
            {
                let part = dialog.header_part(x);
                let edge = matches!(part, Some(Part::Edge(_)));
                let cursor = edge.then_some("col-resize");
                dialog.header.set_cursor_from_name(cursor);
                dialog.set_touch(dialog.title_at(x).map(Touch::Hot));
            }
        });
        let weak = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(dialog) = weak.upgrade()
                && !matches!(dialog.touch.get(), Some(Touch::Pressed(_)))
            {
                dialog.set_touch(None);
            }
        });
        self.header.add_controller(motion);

        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, presses, x, _| {
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            match dialog.header_part(x) {
                Some(Part::Edge(column)) if presses == 2 => {
                    dialog.edge.set(None);
                    dialog.fit_column(column);
                }
                Some(Part::Edge(column)) => {
                    let width = dialog.columns.borrow().width_of(column);
                    dialog.edge.set(Some((column, width - x as i32)));
                }
                // XP takes a double click for one.
                Some(Part::Title(_)) if presses % 2 == 0 => {}
                Some(Part::Title(column)) => dialog.set_touch(Some(Touch::Pressed(column))),
                None => {}
            }
        });
        self.header.add_controller(press);
        let drag = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        drag.connect_drag_update(move |drag, dx, _| {
            if let Some(dialog) = weak.upgrade()
                && let (Some((column, from)), Some((x, _))) =
                    (dialog.edge.get(), drag.start_point())
            {
                dialog.set_column(column, from + (x + dx) as i32);
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_end(move |drag, dx, dy| {
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            dialog.edge.set(None);
            let touch = dialog.touch.replace(None);
            dialog.header.queue_draw();
            let Some((x, y)) = drag.start_point().map(|(x, y)| (x + dx, y + dy)) else {
                return;
            };
            if !(0.0..f64::from(details::HEADER)).contains(&y) {
                return;
            }
            let at = dialog.title_at(x);
            dialog.set_touch(at.map(Touch::Hot));
            if let Some(Touch::Pressed(column)) = touch
                && at == Some(column)
            {
                dialog.sort_by(column);
            }
        });
        self.header.add_controller(drag);
    }

    fn header_part(&self, x: f64) -> Option<Part> {
        let x = x as i32 + self.across.value() as i32;
        self.columns.borrow().at(x)
    }

    /// The column a point lights or presses: by its edge too, which reaches into the next.
    fn title_at(&self, x: f64) -> Option<usize> {
        self.header_part(x).map(|part| match part {
            Part::Title(column) | Part::Edge(column) => column,
        })
    }

    fn set_touch(&self, touch: Option<Touch>) {
        if self.touch.replace(touch) != touch {
            self.header.queue_draw();
        }
    }

    fn set_column(&self, column: usize, width: i32) {
        self.columns.borrow_mut().set_width(column, width);
        self.fit();
        self.header.queue_draw();
        self.area.queue_draw();
    }

    /// Make a column as wide as its widest text.
    fn fit_column(&self, column: usize) {
        let items = self.items.borrow().clone();
        let widest = items
            .iter()
            .filter_map(|&i| self.cells(i).get(column).map(|text| self.text_width(text)))
            .max();
        let width = (self.columns.borrow()).fitting(column, widest.unwrap_or(0));
        self.set_column(column, width);
    }

    /// Sort by a column, or the other way; or group My Computer's by it.
    fn sort_by(&self, column: usize) {
        if self.editing.get().is_some() {
            return;
        }
        if matches!(*self.here.borrow(), Place::Computer) {
            let by = self.columns.borrow().kinds().nth(column);
            self.group_by.set(by.unwrap_or(details::Column::Type));
        } else {
            self.columns.borrow_mut().sort_by(column);
        }
        self.sort_again();
    }

    /// Sort or group the items again, the same ones staying selected and focused.
    fn sort_again(&self) {
        let items = self.items.borrow().clone();
        let of = |item: Option<usize>| item.and_then(|item| items.get(item).copied());
        let (selected, focused) = (of(self.selected.get()), of(Some(self.focused.get())));
        self.sort_items();
        let items = self.items.borrow();
        let to = |i: Option<usize>| i.and_then(|i| items.iter().position(|&at| at == i));
        self.selected.set(to(selected));
        self.focused.set(to(focused).unwrap_or(0));
        drop(items);
        self.fit();
        self.header.queue_draw();
        self.area.queue_draw();
    }

    /// Put the items that show in the order of the column they're sorted by. They start as in
    /// `listed`, by name.
    fn sort_items(&self) {
        self.groups.take();
        if matches!(*self.here.borrow(), Place::Computer) {
            self.group_items();
            return;
        }
        let sort = self.columns.borrow().sort;
        let column = sort.and_then(|sort| self.columns.borrow().kinds().nth(sort.column));
        let (Some(sort), Some(column)) = (sort, column) else {
            return;
        };
        let mut items = self.items.borrow_mut();
        items.sort_unstable();
        let listed = self.listed.borrow();
        let keys: Vec<(Rank, details::Key)> = items
            .iter()
            .map(|&i| {
                let rank = self.rank(i, &listed[i]);
                // Names are in order already: don't ask for what isn't needed.
                let about = match column {
                    details::Column::Size | details::Column::Modified => self.about(i, &listed[i]),
                    _ => About::default(),
                };
                (rank, details::key(column, &listed[i], rank, about))
            })
            .collect();
        *items = (details::sorted(&keys, sort.down).into_iter())
            .map(|at| items[at])
            .collect();
    }

    /// Put My Computer's in groups, but in List.
    fn group_items(&self) {
        let (listed, mut items) = (self.listed.borrow(), self.items.borrow_mut());
        items.sort_unstable();
        if self.view.get() == View::List {
            return;
        }
        let by = self.group_by.get();
        let mut grouped: Vec<(Group, usize)> = items
            .iter()
            .map(|&i| (Group::of(by, &listed[i]), i))
            .collect();
        grouped.sort();
        *items = grouped.iter().map(|item| item.1).collect();
        let runs = grouped.chunk_by(|a, b| a.0 == b.0);
        (self.groups).replace(runs.map(|run| (run[0].0, run.len())).collect());
    }

    /// Where My Computer's groups are, if it's in groups.
    fn grouped(&self) -> Option<Layout> {
        let groups = self.groups.borrow();
        (!groups.is_empty()).then(|| Layout::new(&groups, self.grid(), self.list.width()))
    }

    fn rank(&self, i: usize, listed: &Listed) -> Rank {
        match *self.here.borrow() {
            Place::Desktop if i < OWN.len() => Rank::Own,
            _ if listed.folder => Rank::Folder,
            _ => Rank::File,
        }
    }

    fn about(&self, i: usize, listed: &Listed) -> About {
        *(self.about.borrow_mut())
            .entry(i)
            .or_insert_with(|| About::of(&listed.file))
    }

    /// What Details says of one of `listed`, in each column.
    fn cells(&self, i: usize) -> Vec<String> {
        if let Some(cells) = self.cells.borrow().get(&i) {
            return cells.clone();
        }
        let listed = &self.listed.borrow()[i];
        let columns = self.columns.borrow();
        let cells: Vec<String> = if matches!(*self.here.borrow(), Place::Computer) {
            let drive = Drive::of(listed);
            (columns.kinds())
                .map(|column| details::computer_text(column, listed, drive))
                .collect()
        } else {
            let (rank, about) = (self.rank(i, listed), self.about(i, listed));
            (columns.kinds())
                .map(|column| details::text(column, listed, rank, about))
                .collect()
        };
        self.cells.borrow_mut().insert(i, cells.clone());
        cells
    }

    fn in_details(&self) -> bool {
        self.view.get() == View::Details
    }

    fn connect_controls(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, _, _, _| {
            if let Some(dialog) = weak.upgrade() {
                dialog.cues.set(true);
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(keys);

        self.look_in.set_factory(Some(&level_factory(false)));
        self.look_in.set_list_factory(Some(&level_factory(true)));
        let weak = Rc::downgrade(self);
        self.window.connect_focus_widget_notify(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.tint_look_in();
            }
        });
        let weak = Rc::downgrade(self);
        self.look_in.connect_selected_notify(move |look_in| {
            let Some(dialog) = weak.upgrade().filter(|dialog| !dialog.filling.get()) else {
                return;
            };
            let place = dialog
                .levels
                .borrow()
                .get(look_in.selected() as usize)
                .map(|l| l.place.clone());
            if let Some(place) = place {
                dialog.go(place);
            }
        });
        let [back, up, make, views] = &self.tools;
        let on = |button: &gtk::Button, act: fn(&Rc<Dialog>)| {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(dialog) = weak.upgrade() {
                    act(&dialog);
                }
            });
        };
        on(back, Self::go_back);
        on(up, Self::go_up);
        on(make, Self::make_folder);
        on(views, Self::show_views);
        on(&self.open, Self::accept);
        on(&self.cancel, |dialog| dialog.window.close());
        for (button, (place, _)) in self.places.iter().zip(&PLACES) {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(dialog) = weak.upgrade() {
                    dialog.go(place.clone());
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.types.connect_selected_notify(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.pattern.take();
                dialog.filter();
            }
        });
        if let Some(text) = self.entry.delegate() {
            let weak = Rc::downgrade(self);
            text.connect_has_focus_notify(move |text| {
                if let Some(dialog) = weak.upgrade()
                    && text.has_focus()
                {
                    dialog.picked.set(false);
                    dialog.window.set_default_widget(Some(&dialog.open));
                }
            });
        }
        // The button with the focus is the default one.
        for button in [&self.open, &self.cancel] {
            let window = self.window.downgrade();
            button.connect_has_focus_notify(move |button| {
                if let Some(window) = window.upgrade()
                    && button.has_focus()
                {
                    window.set_default_widget(Some(button));
                }
            });
        }
    }

    /// Go to a place, where Back will come back from.
    fn go(self: &Rc<Self>, place: Place) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let from = this.here.borrow().clone();
            if this.show_place(place).await && !this.here.borrow().is(&from) {
                this.back.borrow_mut().push(from);
                this.tools[0].set_sensitive(true);
            }
        });
    }

    fn go_back(self: &Rc<Self>) {
        let Some(place) = self.back.borrow_mut().pop() else {
            return;
        };
        let this = self.clone();
        glib::spawn_future_local(async move { this.show_place(place).await });
    }

    fn go_up(self: &Rc<Self>) {
        let up = self.here.borrow().up(&browse::computer());
        if let Some(up) = up {
            self.go(up);
        }
    }

    /// Show what's in a place, unless it can't be read: then a message box says so.
    async fn show_place(self: &Rc<Self>, place: Place) -> bool {
        let going = self.going.get() + 1;
        self.going.set(going);
        let drives = browse::computer();
        // When each of My Recent Documents was last, not its file's own date.
        let mut used = HashMap::new();
        let mut listed = match place.dir() {
            Some(dir) => match browse::read(&dir).await {
                Ok(listed) => listed,
                // Without a network, it's only empty.
                Err(e) if matches!(place, Place::Network) => {
                    log!("cannot read {}: {e}", dir.uri());
                    Vec::new()
                }
                Err(e) => {
                    if going == self.going.get() && self.window.is_visible() {
                        self.refuse_place(&dir, &e);
                    }
                    return false;
                }
            },
            None if matches!(place, Place::Recent) => {
                let (listed, times): (Vec<Listed>, Vec<i64>) = recent_files().into_iter().unzip();
                let about = |at| About {
                    modified: Some(at),
                    ..About::default()
                };
                used.extend(times.into_iter().map(about).enumerate());
                listed
            }
            None => drives.clone(),
        };
        if going != self.going.get() {
            return false;
        }
        if place.dir().is_some() {
            listed.sort_by(Listed::cmp);
        }
        if matches!(place, Place::Desktop) {
            let own = OWN.map(own_item);
            listed.splice(0..0, own);
        }
        self.end_edit(false);
        self.listed.replace(listed);
        self.lines.take();
        self.thumbnails.take();
        self.cells.take();
        self.about.replace(used);
        self.columns.replace(match place {
            Place::Recent => Columns::of_recent(),
            Place::Computer => Columns::of_computer(),
            Place::Network => Columns::of_network(),
            _ => Columns::of_folder(),
        });
        self.group_by.set(details::Column::Type);
        self.fill_look_in(&place, &drives);
        let [back, up, make, _] = &self.tools;
        back.set_sensitive(!self.back.borrow().is_empty());
        up.set_sensitive(place.up(&drives).is_some());
        make.set_sensitive(!matches!(place, Place::Computer));
        for (button, (of, _)) in self.places.iter().zip(&PLACES) {
            if of.is(&place) {
                button.add_css_class("here");
            } else {
                button.remove_css_class("here");
            }
        }
        let view = match place {
            Place::Recent => View::Details,
            // Where a view chosen lasts from one to the next.
            _ if is_pictures(&place) && is_pictures(&self.here.borrow()) => self.view.get(),
            _ if is_pictures(&place) => View::Thumbnails,
            _ => self.kept.get(),
        };
        self.here.replace(place);
        self.show_view(view);
        self.filter();
        true
    }

    /// Say that a folder can't be read, and have Look in show the one that still does.
    fn refuse_place(self: &Rc<Self>, dir: &gio::File, e: &glib::Error) {
        let here = self.here.borrow().clone();
        self.fill_look_in(&here, &browse::computer());
        let why = if e.matches(gio::IOErrorEnum::PermissionDenied) {
            "Access is denied."
        } else {
            "The system cannot find the path specified."
        };
        let text = format!("{} is not accessible.\n\n{why}", dir.parse_name());
        message_box::error(Some(self.window.upcast_ref()), self.title, &text, || {});
    }

    fn fill_look_in(&self, place: &Place, drives: &[Listed]) {
        let (levels, row) = levels(place, drives);
        let model = gio::ListStore::new::<glib::BoxedAnyObject>();
        for level in &levels {
            model.append(&glib::BoxedAnyObject::new(level.clone()));
        }
        self.filling.set(true);
        self.levels.replace(levels);
        self.look_in.set_model(Some(&model));
        self.look_in.set_selected(row as u32);
        self.filling.set(false);
        self.tint_look_in();
    }

    /// Draw Look in's icon as selected while it has the focus and its list is closed.
    fn tint_look_in(&self) {
        let Some(button) = self.look_in.first_child() else {
            return;
        };
        let focused = GtkWindowExt::focus(&self.window).as_ref() == Some(&button);
        let levels = self.levels.borrow();
        let level = levels.get(self.look_in.selected() as usize);
        if let (Some(image), Some(level)) = (first_image(&button), level) {
            match tinted(&level.icon).filter(|_| focused) {
                Some(tinted) => image.set_paintable(Some(&tinted)),
                None => image.set_from_gicon(&level.icon),
            }
        }
    }

    /// Work out which files show, of the type chosen or by the pattern typed.
    fn filter(&self) {
        let kind = (self.kinds.get(self.types.selected() as usize)).map_or(Kind::All, |k| k.1);
        let pattern = self.pattern.borrow();
        let shows = |listed: &Listed| {
            let file = listed.file.path();
            listed.folder
                || listed.dir.is_some()
                || match (&*pattern, file) {
                    (Some(pattern), _) => fits(pattern, &listed.name),
                    (None, Some(path)) => kind.takes(&path),
                    (None, None) => false,
                }
        };
        let listed = self.listed.borrow();
        let items: Vec<usize> = (0..listed.len()).filter(|&i| shows(&listed[i])).collect();
        self.items.replace(items);
        drop(listed);
        self.sort_items();
        self.selected.set(None);
        self.picked.set(false);
        self.focused.set(0);
        self.across.set_value(0.0);
        self.measure();
        self.fit_grid(0.0);
    }

    /// How items are put in rows, but in List.
    fn grid(&self) -> Option<&'static Grid> {
        Grid::of(self.view.get())
    }

    fn show_view(&self, view: View) {
        self.view.set(view);
        self.header.set_visible(view == View::Details);
    }

    /// Show the files another way, from the first, or from as far as the focused one needs.
    fn set_view(&self, view: View) {
        let here = self.here.borrow();
        if !matches!(*here, Place::Recent) && !is_pictures(&here) {
            self.kept.set(view);
        }
        drop(here);
        if self.view.get() == view {
            return;
        }
        self.show_view(view);
        self.across.set_value(0.0);
        self.down.set_value(0.0);
        if matches!(*self.here.borrow(), Place::Computer) {
            self.sort_again();
        }
        self.fit();
        if self.grouped().is_some() && matches!(view, View::Thumbnails | View::Tiles) {
            self.scroll_groups(view);
            self.area.queue_draw();
            return;
        }
        // XP puts thumbnails where the icons would be: a little further down when those needn't
        // scroll.
        let icons = self
            .items
            .borrow()
            .len()
            .div_ceil(ICONS.columns(self.list.width())) as i32;
        let fits = icons * ICONS.pitch.1 <= self.list.height();
        self.fit_grid(if view == View::Thumbnails && fits {
            f64::NEG_INFINITY
        } else {
            0.0
        });
        if self.focused.get() < self.items.borrow().len() {
            self.bring_in(self.focused.get());
        }
        self.place_name_box();
        self.area.queue_draw();
    }

    /// Scroll groups to where XP does in a new view: thumbnails to where icons would have the
    /// focused one in view, and tiles nowhere.
    fn scroll_groups(&self, view: View) {
        let item = self.focused.get();
        let (width, page) = (self.list.width(), self.list.height());
        let top = if view == View::Thumbnails && item < self.items.borrow().len() {
            let name = self.listed.borrow()[self.items.borrow()[item]].name.clone();
            let layout = self.area.create_pango_layout(None);
            let height = Labelled::new(&layout, View::Icons, &name, &[], false).height();
            Layout::new(&self.groups.borrow(), Some(&ICONS), width).bring_in(item, height, 0, page)
        } else {
            0
        };
        self.fit_grid(top.into());
    }

    /// Make the columns as wide as the widest name.
    fn measure(&self) {
        let listed = self.listed.borrow();
        let items = self.items.borrow();
        let widest = items
            .iter()
            .map(|&i| self.text_width(&listed[i].name))
            .max();
        self.column
            .set((widest.unwrap_or(0) + AROUND_COLUMN).max(COLUMN));
        self.fit();
        self.area.queue_draw();
    }

    fn text_width(&self, text: &str) -> i32 {
        self.area.create_pango_layout(Some(text)).pixel_size().0
    }

    /// How many items a column holds.
    fn rows(&self) -> usize {
        let bar = self.across.upper() > self.across.page_size();
        rows_in(self.area.height() + if bar { BAR } else { 0 })
    }

    /// Fit the scroll bar to the columns and the view.
    fn fit(&self) {
        let width = self.area.width();
        if width == 0 {
            return;
        }
        let columns = self.grouped().map_or(0, |groups| groups.columns());
        self.group_columns.set(columns);
        if self.grid().is_some() {
            self.across.configure(0.0, 0.0, 1.0, 1.0, 1.0, 1.0);
            self.fit_grid(self.down.value());
            return;
        }
        if self.in_details() {
            self.fit_details();
            return;
        }
        self.down.configure(0.0, 0.0, 1.0, 1.0, 1.0, 1.0);
        let columns = self.items.borrow().len().div_ceil(self.rows()) as i32;
        let (upper, page) = if columns * self.column.get() > width {
            let page = (width / self.column.get()).max(1);
            (columns.max(page + 1), page)
        } else {
            (1, 1)
        };
        let most = f64::from(upper - page);
        let (upper, page) = (f64::from(upper), f64::from(page));
        let value = self.across.value().min(most);
        self.across.configure(value, 0.0, upper, 1.0, page, page);
        self.place_name_box();
    }

    /// Fit Details' scroll bars, each of which takes room the other may need.
    fn fit_details(&self) {
        let (width, height) = (self.list.width(), self.list.height());
        let total = self.columns.borrow().width();
        // In rows, or groups in pixels.
        let (rows, row, line) = match self.grouped() {
            Some(groups) => (groups.height(), 1, details::ROW),
            None => (self.items.borrow().len() as i32, details::ROW, 1),
        };
        let page_of = |wide: bool| {
            let bar = if wide { BAR } else { 0 };
            ((height - details::HEADER - bar) / row).max(1)
        };
        let mut wide = total > width;
        let tall = rows > page_of(wide);
        let shown = width - if tall { BAR } else { 0 };
        wide = total > shown;
        let page = page_of(wide);
        let fit = |adjustment: &gtk::Adjustment, all: i32, page: i32, line: i32| {
            let (upper, page) = (f64::from(all.max(page)), f64::from(page));
            let value = adjustment.value().clamp(0.0, upper - page);
            adjustment.configure(value, 0.0, upper, line.into(), page, page);
        };
        fit(&self.down, rows, page, line);
        fit(&self.across, total, shown.max(1), SIDEWAYS);
        self.place_name_box();
    }

    /// Fit the other views' scroll bar, scrolled to `top` if it goes as far.
    fn fit_grid(&self, top: f64) {
        let (width, height) = (self.list.width(), self.list.height());
        let Some(grid) = self.grid().filter(|_| width > 0) else {
            return;
        };
        let items = self.items.borrow().len();
        let extent = |width: i32| {
            if let Some(groups) = self.grouped() {
                return (0, groups.height());
            }
            let columns = grid.columns(width);
            let last_row = items.saturating_sub(1) / columns * columns;
            let tallest = (last_row..items)
                .map(|item| self.labelled(item, false).height())
                .max();
            grid.extent(items, columns, tallest.unwrap_or(0))
        };
        let (mut lower, mut upper) = extent(width);
        if upper - lower > height {
            (lower, upper) = extent(width - BAR);
        }
        let page = f64::from(height);
        let (lower, upper) = (
            f64::from(lower),
            f64::from(upper).max(f64::from(lower) + page),
        );
        let top = top.min(upper - page).max(lower);
        // Without a scroll bar, from the start.
        let top = if upper - lower > page { top } else { lower };
        (self.down).configure(top, lower, upper, grid.line.into(), page, page);
        self.place_name_box();
    }

    /// How many items a row has, but in List.
    fn columns(&self, grid: &Grid) -> usize {
        grid.columns(self.list.width() - if self.has_bar() { BAR } else { 0 })
    }

    /// Whether there's a scroll bar beside the files.
    fn has_bar(&self) -> bool {
        self.down.upper() - self.down.lower() > self.down.page_size()
    }

    /// An item's label in Tiles or Icons, `full` for the focused one's.
    fn labelled(&self, item: usize, full: bool) -> Labelled {
        let i = self.items.borrow()[item];
        let listed = &self.listed.borrow()[i];
        let layout = self.area.create_pango_layout(None);
        let view = self.view.get();
        let mut lines = self.lines.borrow_mut();
        let more: &[String] = if view == View::Tiles {
            let recent = matches!(*self.here.borrow(), Place::Recent);
            (lines.entry(i)).or_insert_with(|| file_view::tile_lines(listed, recent))
        } else {
            &[]
        };
        Labelled::new(&layout, view, &listed.name, more, full)
    }

    /// Whether the list has the focus, in the window that does.
    fn active(&self) -> bool {
        self.window.is_active() && self.area.has_focus()
    }

    /// The same, as the item shows now.
    fn shown(&self, item: usize) -> Labelled {
        self.labelled(item, self.active() && self.focused.get() == item)
    }

    /// Where an item is in the view.
    fn corner(&self, item: usize) -> (i32, i32) {
        if let Some(groups) = self.grouped() {
            let (x, y) = groups.corner(item);
            let left = if self.in_details() {
                self.across.value() as i32
            } else {
                0
            };
            return (x - left, y - self.down.value() as i32);
        }
        if let Some(grid) = self.grid() {
            let (x, y) = grid.corner(item, self.columns(grid));
            return (x, y - self.down.value() as i32);
        }
        if self.in_details() {
            let row = item as i32 - self.down.value() as i32;
            return (-(self.across.value() as i32), row * details::ROW);
        }
        let rows = self.rows();
        let column = (item / rows) as i32 - self.across.value() as i32;
        (column * self.column.get(), (item % rows) as i32 * ROW)
    }

    /// The item whose icon or label is at a point.
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        if let Some(grid) = self.grid() {
            let y = y + self.down.value() as i32;
            let item = match self.grouped() {
                Some(groups) => groups.cell(x, y),
                None => grid.cell(x, y, self.columns(grid)),
            };
            let y = y - self.down.value() as i32;
            let item = item.filter(|&item| item < self.items.borrow().len())?;
            let corner = self.corner(item);
            return (self.shown(item).hit(x - corner.0, y - corner.1)).then_some(item);
        }
        if self.in_details() {
            let item = match self.grouped() {
                Some(groups) => groups.cell(x, y + self.down.value() as i32)?,
                None => (y / details::ROW + self.down.value() as i32) as usize,
            };
            let i = *self.items.borrow().get(item)?;
            let layout = self.area.create_pango_layout(None);
            let name = &self.listed.borrow()[i].name;
            let (_, label) = details::label(&layout, name, self.columns.borrow().width_of(0));
            let x = x - self.corner(item).0;
            return (details::ICON_X..label.x + label.width)
                .contains(&x)
                .then_some(item);
        }
        let (rows, column) = (self.rows(), self.column.get());
        let row = usize::try_from(y / ROW).ok().filter(|&row| row < rows)?;
        let item = (x / column + self.across.value() as i32) as usize * rows + row;
        let i = *self.items.borrow().get(item)?;
        let label = self.text_width(&self.listed.borrow()[i].name) + AROUND_TEXT;
        (x % column < LABEL_X + label).then_some(item)
    }

    /// Select an item, or none, and name it if it's a file.
    fn select(&self, item: Option<usize>) {
        self.selected.set(item);
        self.picked.set(item.is_some());
        if let Some(item) = item {
            self.focused.set(item);
            self.bring_in(item);
            let name = {
                let i = self.items.borrow()[item];
                let listed = &self.listed.borrow()[i];
                (listed.dir.is_none() && !listed.folder).then(|| listed.name.clone())
            };
            if let Some(name) = name {
                self.entry.set_text(&name);
            }
        }
        self.area.queue_draw();
    }

    fn bring_in(&self, item: usize) {
        if let Some(groups) = self.grouped() {
            let height = if self.in_details() {
                ROW
            } else {
                self.shown(item).height()
            };
            let (top, page) = (self.down.value() as i32, self.down.page_size() as i32);
            if self.has_bar() {
                let top = groups.bring_in(item, height, top, page);
                self.down.set_value(top.into());
            }
            return;
        }
        if self.grid().is_some() {
            let top = self.corner(item).1 + self.down.value() as i32;
            let bottom = top + self.shown(item).height();
            let page = self.down.page_size() as i32;
            if self.down.upper() - self.down.lower() > self.down.page_size() {
                let to = (self.down.value() as i32).max(bottom - page).min(top);
                self.down.set_value(to.into());
            }
            return;
        }
        if self.in_details() {
            let (top, page) = (self.down.value() as i32, self.down.page_size() as i32);
            let top = browse::scrolled_to(top, page, item as i32, item as i32);
            self.down.set_value(top.into());
            return;
        }
        let column = (item / self.rows()) as i32;
        let (left, page) = (self.across.value(), self.across.page_size());
        if self.across.upper() > page {
            let left = browse::scrolled_to(left as i32, page as i32, column, column);
            self.across.set_value(left.into());
        }
    }

    fn key(self: &Rc<Self>, key: gdk::Key) -> glib::Propagation {
        use gdk::Key;
        let last = self.items.borrow().len() as i32 - 1;
        let (at, rows) = (self.focused.get() as i32, self.rows() as i32);
        // A view's worth of columns, the last cut off too.
        let page = rows * (self.area.width() + self.column.get() - 1).div_euclid(self.column.get());
        let to = |item: i32| {
            if last >= 0 {
                self.select(Some(item.clamp(0, last) as usize));
            }
        };
        self.area.queue_draw();
        if let Some(grid) = self.grid() {
            let step = match key {
                Key::Up | Key::KP_Up => Some(Step::Up),
                Key::Down | Key::KP_Down => Some(Step::Down),
                Key::Left | Key::KP_Left => Some(Step::Left),
                Key::Right | Key::KP_Right => Some(Step::Right),
                Key::Page_Up | Key::KP_Page_Up => Some(Step::PageUp),
                Key::Page_Down | Key::KP_Page_Down => Some(Step::PageDown),
                _ => None,
            };
            if let Some(step) = step {
                if last >= 0 {
                    let (columns, height) = (self.columns(grid), self.list.height());
                    let (at, last) = (at as usize, last as usize);
                    to(match self.grouped() {
                        Some(groups) => groups.moved(step, at, height),
                        None => grid.moved(step, at, last, columns, height),
                    } as i32);
                }
                return glib::Propagation::Stop;
            }
        }
        if self.in_details() {
            // A view's worth of rows but one; sideways it only scrolls.
            let page = (self.down.page_size() as i32 - 1).max(1);
            let paged = |step: Step, rows: i32| match self.grouped() {
                Some(groups) if last >= 0 => {
                    let page = Layout::details_page(self.area.height());
                    groups.moved(step, at as usize, page) as i32
                }
                _ => at + rows,
            };
            let scroll = |by: i32| (self.across).set_value(self.across.value() + f64::from(by));
            match key {
                Key::Left | Key::KP_Left => scroll(-SIDEWAYS),
                Key::Right | Key::KP_Right => scroll(SIDEWAYS),
                Key::Page_Up | Key::KP_Page_Up => to(paged(Step::PageUp, -page)),
                Key::Page_Down | Key::KP_Page_Down => to(paged(Step::PageDown, page)),
                _ => return self.key_anywhere(key, at, last),
            }
            return glib::Propagation::Stop;
        }
        match key {
            // To the next column, if it has that row.
            Key::Left | Key::KP_Left => to(if at >= rows { at - rows } else { at }),
            Key::Right | Key::KP_Right => to(if at + rows <= last { at + rows } else { at }),
            Key::Page_Up | Key::KP_Page_Up => to(at - page),
            Key::Page_Down | Key::KP_Page_Down => to(at + page),
            _ => return self.key_anywhere(key, at, last),
        }
        glib::Propagation::Stop
    }

    /// A key that does the same in every view, `at` being the focused item.
    fn key_anywhere(self: &Rc<Self>, key: gdk::Key, at: i32, last: i32) -> glib::Propagation {
        use gdk::Key;
        let to = |item: i32| {
            if last >= 0 {
                self.select(Some(item.clamp(0, last) as usize));
            }
        };
        match key {
            Key::Up | Key::KP_Up => to(at - 1),
            Key::Down | Key::KP_Down => to(at + 1),
            Key::Home | Key::KP_Home => to(0),
            Key::End | Key::KP_End => to(last),
            Key::BackSpace => self.go_up(),
            Key::Return | Key::KP_Enter => self.accept(),
            _ => match key.to_unicode().filter(|c| !c.is_control()) {
                Some(c) => self.type_ahead(c),
                None => return glib::Propagation::Proceed,
            },
        }
        glib::Propagation::Stop
    }

    /// Select the next item that begins with what's typed.
    fn type_ahead(&self, c: char) {
        let found = {
            let mut search = self.search.borrow_mut();
            let (typed, at) = &mut *search;
            if at.is_none_or(|at| at.elapsed() > SEARCH_TIME) {
                typed.clear();
            }
            typed.push(c);
            *at = Some(Instant::now());
            let (listed, items) = (self.listed.borrow(), self.items.borrow());
            let names: Vec<&str> = items.iter().map(|&i| listed[i].name.as_str()).collect();
            // A first letter goes on from the one that's selected.
            let first = typed.chars().count() == 1 && self.selected.get().is_some();
            let from = (self.focused.get() + usize::from(first)).min(names.len());
            browse::search(&names, from, typed)
        };
        if let Some(item) = found {
            self.select(Some(item));
        }
    }

    /// Open what's selected, or what's named.
    fn accept(self: &Rc<Self>) {
        // A name that was refused is being typed again.
        if self.editing.get().is_some() {
            return;
        }
        if let Some(item) = self.selected.get().filter(|_| self.picked.get()) {
            let i = self.items.borrow()[item];
            self.take(i);
            return;
        }
        let text = self.entry.text();
        if text.trim().is_empty() {
            return;
        }
        // By the name that shows, which a launcher's file doesn't have, whatever its case: as
        // written first.
        let shown = {
            let listed = self.listed.borrow();
            let lower = text.to_lowercase();
            (listed
                .iter()
                .position(|listed| listed.name == text.as_str()))
            .or_else(|| listed.iter().position(|l| l.name.to_lowercase() == lower))
        };
        if let Some(i) = shown {
            self.name_again();
            self.take(i);
            return;
        }
        let dir = self.here.borrow().dir().and_then(|dir| dir.path());
        let home = glib::home_dir();
        let path = match typed(&text, dir.as_deref().unwrap_or(&home), &home) {
            Typed::Pattern(dir, pattern) => {
                if let Some(dir) = dir {
                    if !dir.is_dir() {
                        self.not_found(&text, false);
                        return;
                    }
                    self.entry.set_text(&pattern);
                    self.go(Place::of(&gio::File::for_path(normal(&dir))));
                }
                self.pattern.replace(Some(pattern));
                self.filter();
                self.name_again();
                return;
            }
            Typed::Path(path) => path,
        };
        if path.is_dir() {
            self.go(Place::of(&gio::File::for_path(normal(&path))));
            self.name_again();
        } else if self.save && path.parent().is_some_and(Path::is_dir) {
            self.save_to(self.with_suffix(path));
        } else if let Some(path) = self.found(&path) {
            self.choose(&path);
        } else {
            self.not_found(&text, path.parent().is_some_and(Path::is_dir));
        }
    }

    /// Say that there's no such file, or `there` being false, folder.
    fn not_found(self: &Rc<Self>, text: &str, there: bool) {
        let why = if there {
            "File not found.\nPlease verify the correct file name was given."
        } else {
            "Path does not exist.\nPlease verify the correct path was given."
        };
        let weak = Rc::downgrade(self);
        let text = format!("{text}\n{why}");
        message_box::warning(self.window.upcast_ref(), self.title, &text, move || {
            if let Some(dialog) = weak.upgrade() {
                dialog.name_again();
            }
        });
    }

    /// The file at a path, or with one of the type's extensions after it.
    fn found(&self, path: &Path) -> Option<PathBuf> {
        if path.exists() {
            return Some(path.to_owned());
        }
        let kind = self.kinds.get(self.types.selected() as usize)?.1;
        let Kind::Suffixes(suffixes) = kind else {
            return None;
        };
        suffixes.iter().find_map(|suffix| {
            let mut path = path.as_os_str().to_owned();
            path.push(".");
            path.push(suffix);
            Some(PathBuf::from(path)).filter(|path| path.exists())
        })
    }

    fn name_again(&self) {
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
    }

    /// Go into a folder, or choose a file.
    fn take(self: &Rc<Self>, i: usize) {
        let (file, dir, own) = {
            let listed = &self.listed.borrow()[i];
            // My Computer and My Network Places are no folders of the disk.
            let own = [Place::Computer, Place::Network]
                .into_iter()
                .find(|own| listed.file.equal(&own_item(own.clone()).file));
            (listed.file.clone(), listed.dir.clone(), own)
        };
        if let Some(place) = own.or_else(|| dir.map(|dir| Place::of(&dir))) {
            self.go(place);
        } else if let Some(path) = file.path() {
            if self.save {
                self.save_to(path);
            } else {
                self.choose(&path);
            }
        }
    }

    /// A path with the type's extension after it, if it hasn't one of them.
    fn with_suffix(&self, path: PathBuf) -> PathBuf {
        match self.kinds.get(self.types.selected() as usize) {
            Some((_, kind @ Kind::Suffixes([suffix, ..]))) if !kind.takes(&path) => {
                let mut path = path.into_os_string();
                path.push(".");
                path.push(suffix);
                path.into()
            }
            _ => path,
        }
    }

    /// Choose a name to save by, unless a file has it that isn't to be replaced.
    fn save_to(self: &Rc<Self>, path: PathBuf) {
        if !path.exists() {
            self.choose(&path);
            return;
        }
        let dialog = self.clone();
        glib::spawn_future_local(async move {
            let question = format!(
                "{} already exists.\nDo you want to replace it?",
                path.display()
            );
            if message_box::warned_yes(dialog.window.upcast_ref(), dialog.title, &question).await {
                dialog.choose(&path);
            } else {
                dialog.name_again();
            }
        });
    }

    fn choose(&self, path: &Path) {
        self.window.close();
        (self.chosen)(path);
    }

    /// The View Menu, below its button.
    fn show_views(self: &Rc<Self>) {
        let views = &self.tools[3];
        let here = self.view.get();
        let item = |label: &str, view: View| {
            let weak = Rc::downgrade(self);
            Entry::Item(Item {
                bullet: view == here,
                raised: true,
                ..Item::new(label, true, move || {
                    if let Some(dialog) = weak.upgrade() {
                        dialog.set_view(view);
                    }
                })
            })
        };
        let entries = vec![
            item("T_humbnails", View::Thumbnails),
            item("Tile_s", View::Tiles),
            item("Ico_ns", View::Icons),
            item("_List", View::List),
            item("_Details", View::Details),
        ];
        views.add_css_class("open");
        // From the button's corner, beyond its padding, and as if that were the screen's: where the
        // window is can't be known.
        let (origin, x, y) = ((3, 3), -3.0, 19.0);
        let keyboard = message_box::cues();
        let menu = popup_menu::popup_at(views, origin, x, y, entries, keyboard);
        let views = views.downgrade();
        menu.connect_closed(move |_| {
            if let Some(views) = views.upgrade() {
                views.remove_css_class("open");
            }
        });
    }

    /// Make a folder in the one shown, after all that's in it, and have it named.
    fn make_folder(self: &Rc<Self>) {
        if self.editing.get().is_some() {
            return;
        }
        let Some(dir) = self.here.borrow().dir() else {
            return;
        };
        let file = desktop::new_file(&dir, "New Folder", "");
        if let Err(e) = file.make_directory(gio::Cancellable::NONE) {
            log!("cannot make {}: {e}", file.uri());
            message_box::error(
                Some(self.window.upcast_ref()),
                "Unable to Create Folder",
                "Unable to create the folder 'New Folder'\n\nAccess is denied.",
                || {},
            );
            return;
        }
        let name = file.basename().unwrap_or_default();
        let i = self.listed.borrow().len();
        self.listed.borrow_mut().push(Listed {
            name: glib::filename_display_name(name).into(),
            icon: themed("folder"),
            folder: true,
            shortcut: false,
            file: file.clone(),
            dir: Some(file),
        });
        self.items.borrow_mut().push(i);
        self.measure();
        let item = self.items.borrow().len() - 1;
        self.select(Some(item));
        self.begin_edit(item);
    }

    fn begin_edit(&self, item: usize) {
        self.editing.set(None);
        self.refused.set(false);
        let i = self.items.borrow()[item];
        let name = self.listed.borrow()[i].name.clone();
        self.name_box.set_text(&name);
        self.editing.set(Some(item));
        self.place_name_box();
        self.name_box.set_visible(true);
        self.name_box.grab_focus();
        self.name_box.select_region(0, -1);
        self.area.queue_draw();
    }

    /// Put the box over its label, as wide as its text needs.
    fn place_name_box(&self) {
        let Some(item) = self.editing.get() else {
            return;
        };
        let (x, y) = self.corner(item);
        let text = self.text_width(&self.name_box.text());
        let (x, y, width) = if self.view.get() == View::List {
            (x + LABEL_X - EDIT_LEFT, y, text + AROUND_EDIT)
        } else if self.in_details() {
            (x + details::LABEL_X - EDIT_LEFT, y, text + AROUND_EDIT)
        } else {
            let i = self.items.borrow()[item];
            let was = self.text_width(&self.listed.borrow()[i].name);
            let (left, top, width) = self.labelled(item, false).edit(was, text);
            (x + left, y + top, width)
        };
        let centred = self.view.get() == View::Icons;
        EditableExt::set_alignment(&self.name_box, if centred { 0.5 } else { 0.0 });
        self.name_box.set_size_request(width, ROW);
        self.name_box.set_margin_start(x.max(0));
        self.name_box.set_margin_top(y.max(0));
    }

    /// Close the box, renaming the folder to what it holds if `commit`.
    fn end_edit(self: &Rc<Self>, commit: bool) {
        let Some(item) = self.editing.get().filter(|_| !self.refused.get()) else {
            return;
        };
        self.balloon.hide();
        let i = self.items.borrow()[item];
        let (file, name) = {
            let listed = &self.listed.borrow()[i];
            (listed.file.clone(), listed.name.clone())
        };
        let renamed = if commit {
            desktop::renamed(&file, &name, false, &self.name_box.text())
        } else {
            Ok(None)
        };
        match renamed {
            Ok(renamed) => {
                self.editing.set(None);
                self.name_box.set_visible(false);
                if let Some((file, name)) = renamed {
                    let listed = &mut self.listed.borrow_mut()[i];
                    listed.dir = Some(file.clone());
                    listed.file = file;
                    listed.name = name;
                }
                self.lines.borrow_mut().remove(&i);
                self.cells.borrow_mut().remove(&i);
                self.thumbnails.borrow_mut().remove(&i);
                self.measure();
            }
            // The box stays while XP says why not, then starts again.
            Err((title, why)) => {
                self.refused.set(true);
                let this = self.clone();
                let owner = self.window.upcast_ref();
                message_box::file_error(Some(owner), title, &why, move || this.begin_edit(item));
            }
        }
    }

    fn icon(&self, icon: &gio::Icon, size: i32) -> Option<Pixbuf> {
        let key = IconExt::to_string(icon).map_or_else(String::new, Into::into);
        let mut icons = self.icons.borrow_mut();
        icons
            .entry((key, size))
            .or_insert_with(|| {
                let theme = gtk::IconTheme::for_display(&self.area.display());
                desktop::pixbuf(&theme, icon, size)
            })
            .clone()
    }

    fn draw(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
        width: i32,
    ) -> Result<(), cairo::Error> {
        set_color(cr, WHITE);
        cr.paint()?;
        if let Some(grid) = self.grid() {
            return self.draw_grid(cr, grid);
        }
        if self.in_details() {
            return self.draw_details(cr, width);
        }
        let active = self.active();
        let layout = area.create_pango_layout(None);
        let arrow = self.icon(&themed("emblem-symbolic-link"), 16);
        let (listed, items) = (self.listed.borrow(), self.items.borrow());
        let first = self.across.value() as usize * self.rows();
        for (item, &i) in items.iter().enumerate().skip(first) {
            let (x, y) = self.corner(item);
            if x >= width {
                break;
            }
            let listed = &listed[i];
            let selected = self.selected.get() == Some(item);
            let look = Look {
                tinted: selected && active,
                ..Look::NORMAL
            };
            let icon = self.icon(&listed.icon, 16);
            let arrow = arrow.as_ref().filter(|_| listed.shortcut);
            for icon in icon.iter().chain(arrow) {
                cr.set_source_surface(icon_surface(icon, look)?, x.into(), y.into())?;
                cr.paint()?;
            }
            if self.editing.get() == Some(item) {
                continue;
            }
            layout.set_text(&listed.name);
            let label = Rect {
                x: x + LABEL_X,
                y,
                width: layout.pixel_size().0 + AROUND_TEXT,
                height: ROW,
            };
            self.draw_label(cr, &layout, &listed.name, label, item)?;
        }
        Ok(())
    }

    fn draw_details(&self, cr: &cairo::Context, width: i32) -> Result<(), cairo::Error> {
        let (height, left) = (self.area.height(), self.corner(0).0);
        let placed: Vec<_> = self.columns.borrow().placed().collect();
        let sort = self.columns.borrow().sort;
        if let Some(&(_, at, wide)) = sort.and_then(|sort| placed.get(sort.column)) {
            set_color(cr, details::TINT);
            cr.rectangle((left + at).into(), 0.0, wide.into(), height.into());
            cr.fill()?;
        }
        let active = self.active();
        let layout = self.area.create_pango_layout(None);
        let arrow = self.icon(&themed("emblem-symbolic-link"), 16);
        self.draw_groups(cr)?;
        let items = self.items.borrow().clone();
        let first = if self.grouped().is_some() {
            0
        } else {
            self.down.value() as usize
        };
        for (item, &i) in items.iter().enumerate().skip(first) {
            let y = self.corner(item).1;
            if y >= height {
                break;
            }
            let cells = self.cells(i);
            for (&(column, at, wide), text) in placed.iter().zip(&cells).skip(1) {
                if left + at < width && left + at + wide > 0 {
                    set_color(cr, 0);
                    details::draw_cell(cr, &layout, column, text, (left + at, wide), y)?;
                }
            }
            let listed = &self.listed.borrow()[i];
            let name = self.columns.borrow().width_of(0);
            cr.save()?;
            cr.rectangle(left.into(), y.into(), name.into(), details::ROW.into());
            cr.clip();
            let selected = self.selected.get() == Some(item);
            let look = Look {
                tinted: selected && active,
                ..Look::NORMAL
            };
            let icon = self.icon(&listed.icon, 16);
            let arrow = arrow.as_ref().filter(|_| listed.shortcut);
            for icon in icon.iter().chain(arrow) {
                let x = left + details::ICON_X;
                cr.set_source_surface(icon_surface(icon, look)?, x.into(), y.into())?;
                cr.paint()?;
            }
            if self.editing.get() != Some(item) {
                let (text, label) = details::label(&layout, &listed.name, name);
                let label = Rect {
                    x: left + label.x,
                    y,
                    ..label
                };
                self.draw_label(cr, &layout, &text, label, item)?;
            }
            cr.restore()?;
        }
        Ok(())
    }

    /// Draw a name in its label, in List and Details.
    fn draw_label(
        &self,
        cr: &cairo::Context,
        layout: &pango::Layout,
        text: &str,
        label: Rect,
        item: usize,
    ) -> Result<(), cairo::Error> {
        let (active, selected) = (self.active(), self.selected.get() == Some(item));
        if selected {
            set_color(cr, if active { HIGHLIGHT } else { FACE });
            cr.rectangle(
                label.x.into(),
                label.y.into(),
                label.width.into(),
                label.height.into(),
            );
            cr.fill()?;
        }
        set_color(cr, if selected && active { WHITE } else { 0 });
        layout.set_text(text);
        cr.move_to((label.x + TEXT.0).into(), (label.y + TEXT.1).into());
        pangocairo::functions::show_layout(cr, layout);
        if active && self.cues.get() && self.focused.get() == item {
            focus_rect(cr, label)?;
        }
        Ok(())
    }

    /// Draw the groups' titles.
    fn draw_groups(&self, cr: &cairo::Context) -> Result<(), cairo::Error> {
        let Some(groups) = self.grouped() else {
            return Ok(());
        };
        let layout = self.area.create_pango_layout(None);
        let left = if self.in_details() {
            self.across.value() as i32
        } else {
            0
        };
        for (&(group, _), top) in self.groups.borrow().iter().zip(groups.tops()) {
            let corner = (-left, top - self.down.value() as i32);
            drives::draw_title(cr, &layout, group, corner)?;
        }
        Ok(())
    }

    /// The items of a grid that are in view, or nearly.
    fn in_view(&self, grid: &Grid) -> std::ops::Range<usize> {
        let items = self.items.borrow().len();
        if self.grouped().is_some() {
            return 0..items;
        }
        let (top, height) = (self.down.value() as i32, self.list.height());
        let columns = self.columns(grid);
        // A full label can reach into the row below.
        let first = (top / grid.pitch.1 - 1).max(0) as usize * columns;
        let end = ((top + height) / grid.pitch.1 + 1) as usize * columns;
        first..end.min(items)
    }

    /// The first file in view whose thumbnail hasn't been read.
    fn unread(&self) -> Option<(usize, PathBuf)> {
        let grid = self
            .grid()
            .filter(|_| self.view.get() == View::Thumbnails)?;
        let (listed, items) = (self.listed.borrow(), self.items.borrow());
        let read = self.thumbnails.borrow();
        let mut shown = items[self.in_view(grid)].iter();
        shown.find_map(|&i| {
            let listed = &listed[i];
            // My Pictures and the like only ever show their own icon.
            let plain = listed.dir.is_none() || browse::is_plain_folder(&listed.icon);
            let file = listed.dir.as_ref().unwrap_or(&listed.file);
            (plain && !read.contains_key(&i)).then_some(())?;
            Some((i, file.path()?))
        })
    }

    /// Read the thumbnails in view, one after another, as XP does: icons show until then.
    fn read_thumbnails(self: &Rc<Self>) {
        if self.reading.get() || self.unread().is_none() {
            return;
        }
        self.reading.set(true);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Some(dialog) = weak.upgrade() {
                let Some((i, path)) = dialog.unread() else {
                    dialog.reading.set(false);
                    break;
                };
                let going = dialog.going.get();
                drop(dialog);
                let read = gio::spawn_blocking(move || thumbnails::of(&path)).await;
                let Some(dialog) = weak.upgrade() else {
                    break;
                };
                if going == dialog.going.get() {
                    let thumbnail = read.ok().flatten().map(|read| read.pixbuf());
                    dialog.thumbnails.borrow_mut().insert(i, thumbnail);
                    dialog.area.queue_draw();
                }
            }
        });
    }

    fn draw_grid(&self, cr: &cairo::Context, grid: &Grid) -> Result<(), cairo::Error> {
        let active = self.active();
        self.draw_groups(cr)?;
        let layout = self.area.create_pango_layout(None);
        let arrow = self.icon(&themed("emblem-symbolic-link"), 32);
        let arrow = if grid.icon == 32 {
            arrow
        } else {
            arrow.and_then(|arrow| {
                thumbnails::large_arrow(&arrow, self.view.get() == View::Thumbnails)
            })
        };
        let items = self.items.borrow().len();
        let focused = self.focused.get();
        // The focused one last, over what its label reaches.
        let others = self.in_view(grid).filter(|&item| item != focused);
        for item in others.chain((focused < items).then_some(focused)) {
            let corner = self.corner(item);
            let (image, shortcut) = {
                let i = self.items.borrow()[item];
                let listed = &self.listed.borrow()[i];
                let thumbnail = self.thumbnails.borrow().get(&i).cloned().flatten();
                let thumbnail = thumbnail.filter(|_| self.view.get() == View::Thumbnails);
                let image = thumbnail.or_else(|| self.icon(&listed.icon, grid.icon));
                (image, listed.shortcut)
            };
            let arrow = arrow.as_ref().filter(|_| shortcut);
            let state = State {
                selected: self.selected.get() == Some(item),
                active,
                focused: focused == item,
                cue: self.cues.get(),
                editing: self.editing.get() == Some(item),
            };
            let images = (image.as_ref(), arrow);
            (self.shown(item)).draw(cr, &layout, images, corner, state)?;
        }
        Ok(())
    }
}

/// A path without its `.` and `..`, which GIO resolves in the name alone, as XP does.
fn normal(path: &Path) -> PathBuf {
    gio::File::for_path(path)
        .path()
        .unwrap_or_else(|| path.to_owned())
}

/// Whether a place is My Pictures, or in it.
fn is_pictures(place: &Place) -> bool {
    let pictures = glib::user_special_dir(glib::UserDirectory::Pictures);
    let dir = place.dir().and_then(|dir| dir.path());
    dir.zip(pictures)
        .is_some_and(|(dir, pictures)| dir.starts_with(pictures))
}

/// One of XP's own places, as the desktop lists it.
fn own_item(place: Place) -> Listed {
    let file = match place {
        Place::Computer => gio::File::for_uri("computer:///"),
        _ => place.dir().unwrap_or_else(desktop::desktop_dir),
    };
    Listed {
        name: place.name(),
        icon: place.icon(),
        folder: true,
        shortcut: false,
        dir: Some(file.clone()),
        file,
    }
}

/// My Recent Documents' by name, the folders they're in among them, and when each was last used.
fn recent_files() -> Vec<(Listed, i64)> {
    let documents = recent::documents();
    let folders = recent::folders(&documents).into_iter().map(|(dir, used)| {
        let listed = Listed {
            name: Place::Folder(dir.clone()).name(),
            icon: themed("folder"),
            folder: false,
            shortcut: true,
            file: dir.clone(),
            dir: Some(dir),
        };
        (listed, used)
    });
    let mut files: Vec<(Listed, i64)> = folders.collect();
    files.extend(documents.into_iter().map(|document| {
        let listed = Listed {
            name: document.name,
            icon: document.icon,
            folder: false,
            shortcut: true,
            file: gio::File::for_uri(&document.uri),
            dir: None,
        };
        (listed, document.used)
    }));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

/// For `winxp-shell --tree`: the files in `widget`, if it is the list's, as `xp.sh probe items`
/// gives them: each its rect, or "-" out of view.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    let Some(dialog) = OPEN.with(|open| open.borrow().upgrade()) else {
        return Vec::new();
    };
    if dialog.header.upcast_ref::<gtk::Widget>() == widget {
        let (left, columns) = (
            dialog.corner(0).0 + origin.0 as i32,
            dialog.columns.borrow(),
        );
        let placed = columns.placed();
        return placed
            .map(|(column, at, width)| {
                let (x, y, height) = (left + at, origin.1, details::HEADER);
                format!("{x},{y} {width}x{height} {column:?}")
            })
            .collect();
    }
    if dialog.area.upcast_ref::<gtk::Widget>() != widget {
        return Vec::new();
    }
    let (listed, items) = (dialog.listed.borrow(), dialog.items.borrow());
    let tops = dialog.grouped().map(|groups| groups.tops().collect());
    let tops: Vec<i32> = tops.unwrap_or_default();
    let groups = dialog.groups.borrow();
    let titles = groups.iter().zip(tops).map(|((group, count), top)| {
        let y = top - dialog.down.value() as i32 + origin.1 as i32;
        format!("group at {y} of {count} {:?}", group.title())
    });
    titles
        .chain(items.iter().enumerate().map(|(item, &i)| {
            let (x, y) = dialog.corner(item);
            let (width, height) = match dialog.grid() {
                Some(grid) => (grid.width(), dialog.shown(item).height()),
                None if dialog.in_details() => (dialog.columns.borrow().width(), ROW),
                None => (dialog.column.get(), ROW),
            };
            let shows = (1 - width..dialog.area.width()).contains(&x)
                && (1 - height..dialog.area.height()).contains(&y);
            let mut line = if shows {
                let (x, y) = (x + origin.0 as i32, y + origin.1 as i32);
                format!("{x},{y} {width}x{height}")
            } else {
                "-".to_owned()
            };
            if dialog.selected.get() == Some(item) {
                line.push_str(" selected");
            }
            if dialog.focused.get() == item {
                line.push_str(" focused");
            }
            if dialog.in_details() {
                for text in dialog.cells(i) {
                    let _ = write!(line, " {text:?}");
                }
            } else {
                let _ = write!(line, " {:?}", listed[i].name);
            }
            line
        }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// XP's views 279px and 342px high, which its list's 15 and 19 rows come from.
    #[test]
    fn columns_are_xps() {
        assert_eq!(rows_in(279), 15);
        assert_eq!(rows_in(342), 19);
        assert_eq!(rows_in(5), 1);
    }

    #[test]
    fn patterns_fit() {
        for (pattern, name) in [
            ("t*", "TASKMAN"),
            ("*.txt", "a.TXT"),
            ("?.b", "a.b"),
            ("*", ""),
            ("a*b*c", "aXbXbc"),
        ] {
            assert!(fits(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in [("t*", "notepad"), ("?.b", "ab.b"), ("*.txt", "a.txt2")] {
            assert!(!fits(pattern, name), "{pattern} {name}");
        }
    }

    #[test]
    fn names_are_paths() {
        let (here, home) = (Path::new("/usr"), Path::new("/home/me"));
        let path = |text: &str| typed(text, here, home);
        assert_eq!(path("bin/ls"), Typed::Path("/usr/bin/ls".into()));
        assert_eq!(path("/etc"), Typed::Path("/etc".into()));
        assert_eq!(path("~/a"), Typed::Path("/home/me/a".into()));
        assert_eq!(path("\"a b\""), Typed::Path("/usr/a b".into()));
        assert_eq!(path("*.txt"), Typed::Pattern(None, "*.txt".into()));
        assert_eq!(
            path("~/a/b?"),
            Typed::Pattern(Some("/home/me/a/".into()), "b?".into())
        );
    }
}
