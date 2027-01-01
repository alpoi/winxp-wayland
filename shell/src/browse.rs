//! XP's Browse For Folder (shell32's SHBrowseForFolder), as the Create Shortcut wizard opens it:
//! a tree of the desktop's places, folders and files, or as the Extraction Wizard does: folders
//! alone. Laid out as XP's, whose window grows from
//! its grip or edges and keeps its size (`xp.sh probe windows`, scenes `browse*`).
//!
//! The tree is drawn here, as comctl32's tree view draws it, and does as it was seen to in XP:
//!
//! - A click selects a row wherever it falls on it, and opens it. If that was beside the last one
//!   selected, that one closes. The keyboard only selects.
//! - Everything has a button until it's been opened, files too, but not folders known to be
//!   empty. One that can't be read just has nothing in it.
//! - What it shows isn't kept up to date.
//!
//! My Computer holds the drives: the whole file system, as Local Disk, and what is mounted beside
//! it. It has no path itself, so it can't be chosen.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gdk4_wayland::prelude::*;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};

use crate::balloon::Balloon;
use crate::desktop::{self, Listed, themed};
use crate::desktop_icon::{Rect, focus_rect};
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS};
use crate::{dialogs, luna, message_box, own_icons};

/// Its client area, as it opens.
const SIZE: (i32, i32) = (318, 288);
/// A row's height, and how much further in each level is.
const ROW: i32 = 17;
const INDENT: i32 = 19;
/// Where the desktop's icon and label are in its row; a button is in the indent before the icon.
const ICON_X: i32 = 3;
const LABEL_X: i32 = 22;
const BUTTON: (i32, i32) = (4, 4);
/// Where a label's text starts, how much wider the label is, and the box to edit it than that.
const TEXT_X: i32 = 2;
const AROUND_TEXT: i32 = 7;
/// The underline's row, of the row the pointer's on.
const UNDERLINE: i32 = 14;
const AROUND_EDIT: i32 = 13;
const EDIT_LEFT: i32 = 3;
const EDIT_MIN_WIDTH: i32 = 38;
/// How long what's typed is one search.
pub const SEARCH_TIME: Duration = Duration::from_secs(1);

pub const HIGHLIGHT: u32 = 0x31_6a_c5;
pub const FACE: u32 = 0xec_e9_d8;
const HOT: u32 = 0x00_00_80;
pub const WHITE: u32 = 0xff_ff_ff;

const DESKTOP: usize = 0;

struct Node {
    parent: Option<usize>,
    depth: i32,
    name: String,
    icon: gio::Icon,
    folder: bool,
    shortcut: bool,
    /// What choosing it gives: none for My Computer.
    file: Option<gio::File>,
    /// The folder that opens under it.
    dir: Option<gio::File>,
    /// Once they've been read.
    children: Option<Vec<usize>>,
    loading: bool,
    expanded: bool,
    /// Whether the folder was found empty, once it's been looked at.
    empty: OnceCell<bool>,
    /// The label's width.
    width: i32,
}

struct Edit {
    node: usize,
    /// While a message box says why not.
    refused: bool,
}

/// What it's opened for.
pub struct Purpose {
    title: &'static str,
    text: &'static str,
    /// Whether it shows nothing but folders.
    folders: bool,
}

/// A shortcut's target.
pub const TARGET: Purpose = Purpose {
    title: "Browse For Folder",
    text: "Select the target of the shortcut below:",
    folders: false,
};

/// Where a ZIP file's files go. Broken where XP wraps it.
pub const DESTINATION: Purpose = Purpose {
    title: "Select a destination.",
    text: "Select the place where you want to extract the selected\nitem(s).  Then click the OK \
           button.",
    folders: true,
};

struct Browse {
    folders: bool,
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    entry: gtk::Entry,
    balloon: Rc<Balloon>,
    /// In rows, and in pixels.
    vertical: gtk::Adjustment,
    horizontal: gtk::Adjustment,
    ok: gtk::Button,
    make: gtk::Button,
    cancel: gtk::Button,
    nodes: RefCell<Vec<Node>>,
    /// The nodes that show, in order.
    rows: RefCell<Vec<usize>>,
    selected: Cell<usize>,
    hot: Cell<Option<usize>>,
    /// Whether the focus shows: XP shows it from the first key on.
    cues: Cell<bool>,
    edit: RefCell<Option<Edit>>,
    /// Whether the tree gets the focus from the box over a name.
    named: Cell<bool>,
    search: RefCell<(String, Option<Instant>)>,
    icons: RefCell<HashMap<String, Option<Pixbuf>>>,
    buttons: Option<Pixbuf>,
}

thread_local! {
    static OPEN: RefCell<Weak<Browse>> = const { RefCell::new(Weak::new()) };
}

/// Open it for `owner`, at the file `location` names. `chosen` gets the path of what's chosen.
pub fn open(
    owner: &gtk::Window,
    purpose: &Purpose,
    location: Location,
    chosen: impl Fn(&Path) + 'static,
) {
    let window = gtk::ApplicationWindow::builder()
        .title(purpose.title)
        .default_width(SIZE.0)
        .default_height(SIZE.1)
        .build();
    window.add_css_class("browse");
    window.set_application(owner.application().as_ref());
    dialogs::keep_access_keys(&window, message_box::by_keyboard());
    dialogs::keep_focus(&window, message_box::by_keyboard());
    message_box::follow_input(&window);

    let area = gtk::DrawingArea::builder()
        .focusable(true)
        .hexpand(true)
        .vexpand(true)
        .build();
    let entry = gtk::Entry::builder()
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
    view.add_overlay(&entry);
    let vertical = gtk::Adjustment::new(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    let horizontal = gtk::Adjustment::new(0.0, 0.0, 0.0, 5.0, 0.0, 0.0);
    let tree = gtk::Grid::builder()
        .css_classes(["tree"])
        .margin_top(9)
        .margin_start(17)
        .margin_end(17)
        .build();
    tree.attach(&view, 0, 0, 1, 1);
    for (orientation, adjustment, at) in [
        (gtk::Orientation::Vertical, &vertical, (1, 0)),
        (gtk::Orientation::Horizontal, &horizontal, (0, 1)),
    ] {
        let bar = gtk::Scrollbar::new(orientation, Some(adjustment));
        bar.set_visible(false);
        tree.attach(&bar, at.0, at.1, 1, 1);
        // Only when there's more than fits.
        adjustment.connect_changed(move |a| bar.set_visible(a.upper() > a.page_size()));
    }

    let text = gtk::Label::builder()
        .label(purpose.text)
        .xalign(0.0)
        .yalign(0.0)
        .height_request(39)
        .margin_top(11)
        .margin_start(15)
        .margin_end(15)
        .build();
    let button = |label: &str, width: i32| {
        let button = gtk::Button::with_mnemonic(label);
        button.set_size_request(width, 23);
        button
    };
    let make = button("_Make New Folder", 105);
    make.set_hexpand(true);
    make.set_halign(gtk::Align::Start);
    let (ok, cancel) = (button("OK", 75), button("Cancel", 75));
    ok.set_sensitive(false);
    let buttons = gtk::Box::builder()
        .spacing(6)
        .margin_top(15)
        .margin_bottom(11)
        .margin_start(15)
        .margin_end(15)
        .build();
    for button in [&make, &ok, &cancel] {
        buttons.append(button);
    }
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.set_size_request(310, 254);
    column.append(&text);
    column.append(&tree);
    column.append(&buttons);
    let content = gtk::Overlay::builder().child(&column).build();
    content.add_overlay(&grip(&window));
    window.set_child(Some(&content));
    window.set_default_widget(Some(&ok));

    // Once it's been sized, XP's tree has 2px more each way, and keeps them.
    let sized = move |window: &gtk::ApplicationWindow| {
        if (window.default_width(), window.default_height()) != SIZE {
            tree.set_margin_end(15);
            buttons.set_margin_top(13);
        }
    };
    window.connect_default_width_notify(sized.clone());
    window.connect_default_height_notify(sized);

    let balloon = Balloon::new(&area, false, || {});
    let browse = Rc::new(Browse {
        folders: purpose.folders,
        window: window.clone(),
        area,
        entry,
        balloon,
        vertical,
        horizontal,
        ok,
        make,
        cancel,
        nodes: RefCell::default(),
        rows: RefCell::default(),
        selected: Cell::new(DESKTOP),
        hot: Cell::new(None),
        cues: Cell::new(message_box::by_keyboard()),
        edit: RefCell::default(),
        named: Cell::new(false),
        search: RefCell::default(),
        icons: RefCell::default(),
        buttons: luna::tree_button(),
    });
    browse.connect(chosen);
    browse.cancel.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        }
    });
    dialogs::close_on_escape(&window);
    // It opens where it would at its first size, which labwc centres, but as large as it was left.
    window.connect_map(|window| {
        let window = window.clone();
        glib::idle_add_local_once(move || {
            let (width, height) = kept_size();
            window.set_default_size(width, height);
        });
    });
    // The window holds it, until it closes.
    window.connect_close_request({
        let browse = Cell::new(Some(browse.clone()));
        move |window| {
            let size = format!("{} {}\n", window.width(), window.height());
            crate::save_state(&size_path(), &size);
            browse.take();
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
    OPEN.with(|open| open.replace(Rc::downgrade(&browse)));

    glib::spawn_future_local(async move {
        browse.plant().await;
        // XP has it filled when it shows.
        browse.begin_at(location).await;
        browse.window.present();
        // labwc places it by its ID (compositor/labwc/rc.xml).
        if let Some(toplevel) = browse
            .window
            .surface()
            .and_downcast::<gdk4_wayland::WaylandToplevel>()
        {
            toplevel.set_application_id("winxp-browse");
        }
    });
    message_box::modal_to(window.upcast_ref(), owner);
}

fn size_path() -> std::path::PathBuf {
    crate::state_path("browse-size")
}

/// The size it was left at, though never less than its first.
fn kept_size() -> (i32, i32) {
    let kept = std::fs::read_to_string(size_path()).unwrap_or_default();
    let mut kept = kept.split_whitespace().map(|n| n.parse().unwrap_or(0));
    let mut at_least = |least: i32| kept.next().unwrap_or(0).max(least);
    (at_least(SIZE.0), at_least(SIZE.1))
}

/// Where it opens.
pub enum Location {
    /// At My Computer.
    None,
    /// At My Documents, though it can't be chosen until it's clicked.
    Missing,
    /// At My Documents.
    Documents,
    File(gio::File),
}

/// The size grip: three diagonals of dots in the corner, which the window is sized by.
pub fn grip(window: &gtk::ApplicationWindow) -> gtk::DrawingArea {
    let grip = gtk::DrawingArea::builder()
        .content_width(17)
        .content_height(17)
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .build();
    grip.set_cursor_from_name(Some("nwse-resize"));
    grip.set_draw_func(|_, cr, _, _| {
        for (x, y) in [(13, 5), (9, 9), (13, 9), (5, 13), (9, 13), (13, 13)] {
            // The highlight, then the dot, whose right column is a shade off.
            for (color, dx, dy, width, height) in [
                (WHITE, 1, 1, 2, 2),
                (0xb8_b4_a3, 0, 0, 2, 2),
                (0xb8_b4_a1, 1, 0, 1, 1),
                (0xb8_b5_a1, 1, 1, 1, 1),
            ] {
                set_color(cr, color);
                cr.rectangle(
                    (x + dx).into(),
                    (y + dy).into(),
                    width.into(),
                    height.into(),
                );
                let _ = cr.fill();
            }
        }
    });
    let press = gtk::GestureClick::new();
    press.connect_pressed({
        let window = window.downgrade();
        move |press, _, x, y| {
            let at = window.upgrade().and_then(|window| {
                let point = gtk::graphene::Point::new(x as f32, y as f32);
                let at = press.widget()?.compute_point(&window, &point)?;
                Some((window.surface().and_downcast::<gdk::Toplevel>()?, at))
            });
            if let (Some((toplevel, at)), Some(device)) = (at, press.device()) {
                toplevel.begin_resize(
                    gdk::SurfaceEdge::SouthEast,
                    Some(&device),
                    1,
                    at.x().into(),
                    at.y().into(),
                    press.current_event_time(),
                );
                // labwc keeps the release, without which the next press wouldn't count.
                press.reset();
            }
        }
    });
    grip.add_controller(press);
    grip
}

pub fn set_color(cr: &cairo::Context, rgb: u32) {
    let part = |shift: u32| f64::from(rgb >> shift & 0xff) / 255.0;
    cr.set_source_rgb(part(16), part(8), part(0));
}

/// Whether a folder has nothing in it that shows, as far as can be told.
/// Whether there's nothing to show in a folder, or none in it if only `folders` show.
fn is_empty(dir: &gio::File, folders: bool) -> bool {
    dir.path()
        .and_then(|path| std::fs::read_dir(path).ok())
        .is_some_and(|mut entries| {
            !entries.any(|e| {
                e.is_ok_and(|e| {
                    !e.file_name().as_encoded_bytes().starts_with(b".")
                        && (!folders || e.file_type().is_ok_and(|kind| kind.is_dir()))
                })
            })
        })
}

/// Whether an icon is a folder's without one of its own: GIO names its type first.
pub fn is_plain_folder(icon: &gio::Icon) -> bool {
    icon.downcast_ref::<gio::ThemedIcon>().is_some_and(|icon| {
        let names = icon.names();
        (names.first()).is_some_and(|name| name == "folder" || name == "inode-directory")
    })
}

/// My Computer's drives and folders: the file system, what's mounted for the user, then the
/// shared documents and the user's.
pub fn computer() -> Vec<Listed> {
    let place = |name: String, icon: gio::Icon, file: gio::File| Listed {
        name,
        icon,
        folder: true,
        shortcut: false,
        dir: Some(file.clone()),
        file,
    };
    let mut places = vec![place(
        "Local Disk (/)".into(),
        themed("drive-harddisk"),
        gio::File::for_path("/"),
    )];
    for mount in gio::VolumeMonitor::get().mounts() {
        let root = mount.root();
        if root.path().is_some() && !mount.is_shadowed() {
            let icon = desktop::file_icon(mount.icon());
            places.push(place(mount.name().into(), icon, root));
        }
    }
    if let Some(shared) = glib::user_special_dir(glib::UserDirectory::PublicShare) {
        let shared = gio::File::for_path(shared);
        places.push(place("Shared Documents".into(), themed("folder"), shared));
    }
    let user = glib::user_name();
    places.push(place(
        format!("{}'s Documents", user.to_string_lossy()),
        themed("folder"),
        desktop::documents_dir(),
    ));
    places
}

/// The first of `names` that begins with `typed`, whatever its case, from the `from`th on and
/// round.
pub fn search(names: &[&str], from: usize, typed: &str) -> Option<usize> {
    let typed = typed.to_lowercase();
    (from..names.len())
        .chain(0..from)
        .find(|&i| names[i].to_lowercase().starts_with(&typed))
}

/// The row at the top once the rows `from` to `to` have been brought into a view of `page` rows,
/// `from` above all.
pub fn scrolled_to(top: i32, page: i32, from: i32, to: i32) -> i32 {
    top.max(to - page + 1).min(from)
}

impl Browse {
    fn connect(self: &Rc<Self>, chosen: impl Fn(&Path) + 'static) {
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |area, cr, width, height| {
            if let Some(browse) = weak.upgrade()
                && let Err(e) = browse.draw(area, cr, width, height)
            {
                log!("cannot draw the tree: {e}");
            }
        });
        let weak = Rc::downgrade(self);
        let unseen = Cell::new(true);
        self.area.connect_resize(move |_, _, _| {
            if let Some(browse) = weak.upgrade() {
                browse.update_bars();
                // Until now there was no view to bring the selection into.
                if unseen.take()
                    && let Some(row) = browse.row(browse.selected.get())
                {
                    browse.bring_in(row, row);
                }
            }
        });
        for adjustment in [&self.vertical, &self.horizontal] {
            let weak = Rc::downgrade(self);
            adjustment.connect_value_changed(move |adjustment| {
                // By whole rows and pixels.
                let whole = adjustment.value().round();
                if whole != adjustment.value() {
                    adjustment.set_value(whole);
                } else if let Some(browse) = weak.upgrade() {
                    browse.place_entry();
                    browse.area.queue_draw();
                }
            });
        }
        let area = self.area.downgrade();
        self.window.connect_is_active_notify(move |_| {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        });
        let weak = Rc::downgrade(self);
        self.area.connect_has_focus_notify(move |area| {
            area.queue_draw();
            // Back from the box over a name, the default button's frame stays where it was.
            if let Some(browse) = weak.upgrade()
                && area.has_focus()
                && !browse.named.take()
            {
                browse.window.set_default_widget(Some(&browse.ok));
            }
        });
        // The button with the focus is the default one.
        for button in [&self.make, &self.ok, &self.cancel] {
            let window = self.window.downgrade();
            button.connect_has_focus_notify(move |button| {
                if let Some(window) = window.upgrade()
                    && button.has_focus()
                {
                    window.set_default_widget(Some(button));
                }
            });
        }

        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, _, x, y| {
            if let Some(browse) = weak.upgrade() {
                browse.pressed(x as i32, y as i32);
            }
        });
        self.area.add_controller(press);
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        let moved = move |_: &gtk::EventControllerMotion, x: f64, y: f64| {
            if let Some(browse) = weak.upgrade() {
                browse.set_hot(browse.on_item(x as i32, y as i32));
            }
        };
        motion.connect_enter(moved.clone());
        motion.connect_motion(moved);
        let weak = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(browse) = weak.upgrade() {
                browse.set_hot(None);
            }
        });
        self.area.add_controller(motion);
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let vertical = self.vertical.clone();
        scroll.connect_scroll(move |_, _, notches| {
            vertical.set_value(vertical.value() + (notches * 3.0).round());
            glib::Propagation::Stop
        });
        self.area.add_controller(scroll);
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| match weak.upgrade() {
            Some(browse) if !mods.intersects(COMMAND) => browse.key(key),
            _ => glib::Propagation::Proceed,
        });
        self.area.add_controller(keys);

        // On a button, its access key alone presses Make New Folder, as in any Win32 dialog.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let Some(browse) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            browse.cues.set(true);
            let button = GtkWindowExt::focus(&browse.window).is_some_and(|w| w.is::<gtk::Button>());
            if button && !mods.intersects(COMMAND) && matches!(key, gdk::Key::m | gdk::Key::M) {
                browse.make.emit_clicked();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(keys);

        let weak = Rc::downgrade(self);
        self.make.connect_clicked(move |_| {
            if let Some(browse) = weak.upgrade() {
                glib::spawn_future_local(async move { browse.make_folder().await });
            }
        });
        let weak = Rc::downgrade(self);
        self.ok.connect_clicked(move |_| {
            let Some(browse) = weak.upgrade() else {
                return;
            };
            // A name that was refused is being typed again.
            if browse.edit.borrow().is_some() {
                return;
            }
            let path = browse.nodes.borrow()[browse.selected.get()]
                .file
                .as_ref()
                .and_then(|file| file.path());
            if let Some(path) = path {
                browse.window.close();
                chosen(&path);
            }
        });
        self.connect_entry();
    }

    /// The box over a new folder's name.
    fn connect_entry(self: &Rc<Self>) {
        let place = Rc::downgrade(self);
        let end = Rc::downgrade(self);
        connect_name(
            &self.entry,
            &self.balloon,
            move || {
                if let Some(browse) = place.upgrade() {
                    browse.place_entry();
                }
            },
            move |commit, by_key| {
                if let Some(browse) = end.upgrade() {
                    browse.end_edit(commit);
                    if by_key && browse.edit.borrow().is_none() {
                        browse.named.set(true);
                        browse.area.grab_focus();
                    }
                }
            },
        );
    }

    /// The desktop, open: My Documents, My Computer, then what's on it.
    async fn plant(self: &Rc<Self>) {
        let dir = desktop::desktop_dir();
        self.add(
            None,
            Listed {
                name: "Desktop".into(),
                icon: themed("user-desktop"),
                folder: true,
                shortcut: false,
                file: dir.clone(),
                dir: Some(dir),
            },
        );
        self.load(DESKTOP).await;
        self.nodes.borrow_mut()[DESKTOP].expanded = true;
        self.refresh();
    }

    fn add(&self, parent: Option<usize>, listed: Listed) -> usize {
        let width = self.text_width(&listed.name) + AROUND_TEXT;
        let mut nodes = self.nodes.borrow_mut();
        let depth = parent.map_or(0, |p| nodes[p].depth + 1);
        nodes.push(Node {
            parent,
            depth,
            name: listed.name,
            icon: listed.icon,
            folder: listed.folder,
            shortcut: listed.shortcut,
            file: Some(listed.file),
            dir: listed.dir,
            children: None,
            loading: false,
            expanded: false,
            empty: OnceCell::new(),
            width,
        });
        nodes.len() - 1
    }

    fn text_width(&self, text: &str) -> i32 {
        self.area.create_pango_layout(Some(text)).pixel_size().0
    }

    /// Read what's under a node, once.
    async fn load(self: &Rc<Self>, i: usize) {
        let dir = {
            let mut nodes = self.nodes.borrow_mut();
            let node = &mut nodes[i];
            if node.children.is_some() || node.loading {
                return;
            }
            node.loading = true;
            node.dir.clone()
        };
        let mut children = Vec::new();
        if i == DESKTOP {
            let documents = desktop::documents_dir();
            children.push(self.add(
                Some(i),
                Listed {
                    name: own_names::name(MY_DOCUMENTS),
                    icon: own_icons::icon("folder-documents"),
                    folder: true,
                    shortcut: false,
                    file: documents.clone(),
                    dir: Some(documents),
                },
            ));
            let root = gio::File::for_path("/");
            let computer = self.add(
                Some(i),
                Listed {
                    name: own_names::name(MY_COMPUTER),
                    icon: own_icons::icon("computer"),
                    folder: true,
                    shortcut: false,
                    file: root,
                    dir: None,
                },
            );
            self.nodes.borrow_mut()[computer].file = None;
            children.push(computer);
        }
        let listed = if self.nodes.borrow()[i].file.is_none() {
            computer()
        } else if let Some(dir) = dir {
            let mut listed = list(&dir).await;
            if self.folders {
                listed.retain(|l| l.folder && !l.shortcut);
            }
            listed.sort_by(Listed::cmp);
            listed
        } else {
            Vec::new()
        };
        children.extend(listed.into_iter().map(|l| self.add(Some(i), l)));
        let mut nodes = self.nodes.borrow_mut();
        nodes[i].children = Some(children);
        nodes[i].loading = false;
    }

    /// Whether a node has a button.
    fn opens(&self, i: usize) -> bool {
        let nodes = self.nodes.borrow();
        let node = &nodes[i];
        match (&node.children, &node.dir) {
            (Some(children), _) => !children.is_empty(),
            (None, Some(dir)) => !node.empty.get_or_init(|| is_empty(dir, self.folders)),
            (None, None) => true,
        }
    }

    /// Select where it opens.
    async fn begin_at(self: &Rc<Self>, location: Location) {
        let children = self.nodes.borrow()[DESKTOP].children.clone();
        let children = children.unwrap_or_default();
        match location {
            Location::None => self.selected.set(children[1]),
            Location::Missing => self.selected.set(children[0]),
            Location::Documents => {
                self.select(children[0]);
                self.ok.grab_focus();
                return;
            }
            Location::File(file) => {
                if let Some(i) = self.reveal(&file).await {
                    self.select(i);
                    self.ok.grab_focus();
                    return;
                }
                self.selected.set(children[0]);
            }
        }
        self.area.grab_focus();
    }

    /// Open the tree down to `file`, under the nearest of XP's places: My Documents, the
    /// desktop, then My Computer's, the file system last.
    async fn reveal(self: &Rc<Self>, file: &gio::File) -> Option<usize> {
        let top = self.nodes.borrow()[DESKTOP].children.clone()?;
        let computer = top[1];
        self.load(computer).await;
        let leads = |i: usize| {
            let nodes = self.nodes.borrow();
            let node = &nodes[i];
            let holds = |dir: &gio::File| dir.equal(file) || file.has_prefix(dir);
            node.file.as_ref().is_some_and(|f| f.equal(file))
                || !node.shortcut && node.dir.as_ref().is_some_and(holds)
        };
        let drives = self.nodes.borrow()[computer].children.clone()?;
        // The file system holds everything.
        let mut at = [top[0], DESKTOP]
            .into_iter()
            .chain(drives.iter().skip(1).copied())
            .chain(drives.first().copied())
            .find(|&i| leads(i))?;
        while !self.nodes.borrow()[at]
            .file
            .as_ref()
            .is_some_and(|f| f.equal(file))
        {
            self.load(at).await;
            let children = self.nodes.borrow()[at].children.clone()?;
            at = children.into_iter().find(|&i| leads(i))?;
        }
        let mut up = self.nodes.borrow()[at].parent;
        while let Some(i) = up {
            let mut nodes = self.nodes.borrow_mut();
            nodes[i].expanded = true;
            up = nodes[i].parent;
        }
        self.refresh();
        Some(at)
    }

    /// Work out which nodes show.
    fn refresh(&self) {
        let rows = {
            let nodes = self.nodes.borrow();
            let mut rows = Vec::new();
            let mut next = vec![DESKTOP];
            while let Some(i) = next.pop() {
                rows.push(i);
                if nodes[i].expanded {
                    next.extend(nodes[i].children.iter().flatten().rev());
                }
            }
            rows
        };
        self.rows.replace(rows);
        self.update_bars();
        self.area.queue_draw();
    }

    /// Fit the scroll bars to the rows and the view. Each takes room from the other.
    fn update_bars(&self) {
        let (rows, widest) = {
            let (nodes, rows) = (self.nodes.borrow(), self.rows.borrow());
            let right = |&i: &usize| LABEL_X + nodes[i].depth * INDENT + nodes[i].width;
            let widest = rows.iter().map(right).max().unwrap_or(0);
            (rows.len() as i32, widest)
        };
        let shown = |a: &gtk::Adjustment| if a.upper() > a.page_size() { ROW } else { 0 };
        let width = self.area.width() + shown(&self.vertical);
        let height = self.area.height() + shown(&self.horizontal);
        // Before the view has a size, there's nothing to fit.
        if width <= ROW || height <= ROW {
            return;
        }
        let mut down = rows > height / ROW;
        let across = widest > width - if down { ROW } else { 0 };
        down = down || across && rows > (height - ROW) / ROW;
        let fit = |a: &gtk::Adjustment, upper: i32, page: i32, step: f64| {
            let most = f64::from((upper - page).max(0));
            let (upper, page) = (f64::from(upper), f64::from(page.min(upper)));
            a.configure(a.value().min(most), 0.0, upper, step, page, page);
        };
        let page = (height - if across { ROW } else { 0 }) / ROW;
        fit(&self.vertical, rows, page, 1.0);
        let page = width - if down { ROW } else { 0 };
        fit(&self.horizontal, widest, page, 5.0);
        self.place_entry();
    }

    /// The row of a node that shows.
    fn row(&self, i: usize) -> Option<i32> {
        let row = self.rows.borrow().iter().position(|&r| r == i);
        row.map(|row| row as i32)
    }

    fn bring_in(&self, from: i32, to: i32) {
        let (top, page) = (self.vertical.value(), self.vertical.page_size());
        let top = scrolled_to(top as i32, (page as i32).max(1), from, to);
        self.vertical.set_value(top.into());
    }

    fn select(&self, i: usize) {
        self.selected.set(i);
        let chosen = self.nodes.borrow()[i].file.is_some();
        self.ok.set_sensitive(chosen);
        if let Some(row) = self.row(i) {
            self.bring_in(row, row);
        }
        self.area.queue_draw();
    }

    /// Open a node, and bring what's under it into view.
    async fn expand(self: &Rc<Self>, i: usize) {
        self.load(i).await;
        {
            let mut nodes = self.nodes.borrow_mut();
            let node = &mut nodes[i];
            node.expanded = node.children.as_ref().is_some_and(|c| !c.is_empty());
        }
        self.refresh();
        if let Some(row) = self.row(i) {
            let depth = self.nodes.borrow()[i].depth;
            let under = {
                let (nodes, rows) = (self.nodes.borrow(), self.rows.borrow());
                let after = rows.iter().skip(row as usize + 1);
                after.take_while(|&&r| nodes[r].depth > depth).count()
            };
            if under > 0 {
                self.bring_in(row, row + under as i32);
            }
        }
    }

    fn collapse(&self, i: usize) {
        self.nodes.borrow_mut()[i].expanded = false;
        self.refresh();
        // What's selected under it no longer shows.
        let mut up = self.nodes.borrow()[self.selected.get()].parent;
        while let Some(p) = up {
            if p == i {
                self.select(i);
                return;
            }
            up = self.nodes.borrow()[p].parent;
        }
    }

    /// The node in the row at `y`, and how far right of its icon's place `x` is.
    fn at(&self, x: i32, y: i32) -> Option<(usize, i32)> {
        let row = self.vertical.value() as usize + (y.max(0) / ROW) as usize;
        let i = *self.rows.borrow().get(row)?;
        let icon = ICON_X + self.nodes.borrow()[i].depth * INDENT;
        Some((i, x + self.horizontal.value() as i32 - icon))
    }

    /// The node whose icon or label is at a point.
    fn on_item(&self, x: i32, y: i32) -> Option<usize> {
        let (i, x) = self.at(x, y)?;
        (0..LABEL_X - ICON_X + self.nodes.borrow()[i].width)
            .contains(&x)
            .then_some(i)
    }

    fn set_hot(&self, hot: Option<usize>) {
        if self.hot.replace(hot) != hot {
            self.area.queue_draw();
        }
    }

    fn pressed(self: &Rc<Self>, x: i32, y: i32) {
        self.area.grab_focus();
        // A name that was refused is being typed again.
        if self.edit.borrow().is_some() {
            return;
        }
        let Some((i, x)) = self.at(x, y) else {
            return;
        };
        let (expanded, depth) = {
            let node = &self.nodes.borrow()[i];
            (node.expanded, node.depth)
        };
        let on_button = depth > 0 && (-INDENT..0).contains(&x) && self.opens(i);
        if on_button && expanded {
            self.collapse(i);
            return;
        }
        if !on_button {
            let last = self.selected.get();
            self.select(i);
            let beside = {
                let nodes = self.nodes.borrow();
                last != i && nodes[last].parent == nodes[i].parent && nodes[last].expanded
            };
            if beside {
                self.collapse(last);
            }
            if expanded {
                return;
            }
        }
        let this = self.clone();
        glib::spawn_future_local(async move { this.expand(i).await });
    }

    fn key(self: &Rc<Self>, key: gdk::Key) -> glib::Propagation {
        use gdk::Key;
        let i = self.selected.get();
        let (parent, first, expanded) = {
            let node = &self.nodes.borrow()[i];
            let first = node.children.as_ref().and_then(|c| c.first().copied());
            (node.parent, first, node.expanded)
        };
        let row = self.row(i).unwrap_or(0);
        let last = self.rows.borrow().len() as i32 - 1;
        let page = (self.vertical.page_size() as i32 - 1).max(1);
        let to_row = |row: i32| {
            let i = self.rows.borrow()[row.clamp(0, last) as usize];
            self.select(i);
        };
        self.area.queue_draw();
        let expand = || {
            let this = self.clone();
            glib::spawn_future_local(async move { this.expand(i).await });
        };
        match key {
            Key::Up | Key::KP_Up => to_row(row - 1),
            Key::Down | Key::KP_Down => to_row(row + 1),
            Key::Page_Up | Key::KP_Page_Up => to_row(row - page),
            Key::Page_Down | Key::KP_Page_Down => to_row(row + page),
            Key::Home | Key::KP_Home => to_row(0),
            Key::End | Key::KP_End => to_row(last),
            Key::Left | Key::KP_Left if expanded => self.collapse(i),
            Key::Left | Key::KP_Left | Key::BackSpace => {
                if let Some(parent) = parent {
                    self.select(parent);
                }
            }
            Key::Right | Key::KP_Right if expanded => {
                if let Some(first) = first {
                    self.select(first);
                }
            }
            Key::Right | Key::KP_Right | Key::KP_Add | Key::KP_Multiply => expand(),
            Key::KP_Subtract => self.collapse(i),
            // Whichever button has the default one's frame.
            Key::Return | Key::KP_Enter => {
                self.ok.activate();
            }
            _ => match key.to_unicode().filter(|c| !c.is_control()) {
                Some(c) => self.type_ahead(c),
                None => return glib::Propagation::Proceed,
            },
        }
        glib::Propagation::Stop
    }

    /// Select the next row that begins with what's typed.
    fn type_ahead(&self, c: char) {
        let found = {
            let mut search_for = self.search.borrow_mut();
            let (typed, at) = &mut *search_for;
            if at.is_none_or(|at| at.elapsed() > SEARCH_TIME) {
                typed.clear();
            }
            typed.push(c);
            *at = Some(Instant::now());
            let (nodes, rows) = (self.nodes.borrow(), self.rows.borrow());
            let names: Vec<&str> = rows.iter().map(|&i| nodes[i].name.as_str()).collect();
            let from = self.row(self.selected.get()).unwrap_or(0) as usize;
            search(&names, from, typed).map(|row| rows[row])
        };
        if let Some(i) = found {
            self.select(i);
        }
    }

    /// Make a folder in the one selected, or beside the file selected, and have it named.
    async fn make_folder(self: &Rc<Self>) {
        if self.edit.borrow().is_some() {
            return;
        }
        let at = {
            let nodes = self.nodes.borrow();
            let selected = self.selected.get();
            let node = &nodes[selected];
            // My Computer is no place for one.
            match (&node.dir, node.parent) {
                (Some(dir), _) => Some((selected, dir.clone())),
                (None, Some(parent)) if node.file.is_some() => {
                    nodes[parent].dir.clone().map(|dir| (parent, dir))
                }
                _ => None,
            }
        };
        let made = at.and_then(|(parent, dir)| {
            let file = desktop::new_file(&dir, "New Folder", "");
            file.make_directory(gio::Cancellable::NONE)
                .map_err(|e| log!("cannot make {}: {e}", file.uri()))
                .ok()
                .map(|()| (parent, file))
        });
        let Some((parent, file)) = made else {
            message_box::error(
                Some(self.window.upcast_ref()),
                "Invalid location",
                "You cannot create a new folder here.  Choose a different location.",
                || {},
            );
            return;
        };
        self.load(parent).await;
        let is_it = |i: &usize| {
            let nodes = self.nodes.borrow();
            nodes[*i].file.as_ref().is_some_and(|f| f.equal(&file))
        };
        let children = self.nodes.borrow()[parent].children.clone();
        let mut children = children.unwrap_or_default();
        // It's there already if the folder hadn't been read.
        let i = match children.iter().copied().find(is_it) {
            Some(i) => i,
            None => {
                let name = file.basename().unwrap_or_default();
                let listed = Listed {
                    name: name.to_string_lossy().into_owned(),
                    icon: themed("folder"),
                    folder: true,
                    shortcut: false,
                    file: file.clone(),
                    dir: Some(file.clone()),
                };
                let i = self.add(Some(parent), listed);
                let nodes = self.nodes.borrow();
                // Among the folders, after XP's own places.
                let own = if parent == DESKTOP { 2 } else { 0 };
                let before = |&c: &usize| {
                    let (c, new) = (&nodes[c], &nodes[i]);
                    c.folder && desktop::logical_cmp(&c.name, &new.name).is_lt()
                };
                let after = children.iter().skip(own).take_while(|c| before(c)).count();
                children.insert(own.min(children.len()) + after, i);
                i
            }
        };
        self.nodes.borrow_mut()[parent].children = Some(children);
        self.expand(parent).await;
        self.select(i);
        self.begin_edit(i);
    }

    fn begin_edit(&self, node: usize) {
        self.edit.replace(None);
        let name = self.nodes.borrow()[node].name.clone();
        self.entry.set_text(&name);
        self.edit.replace(Some(Edit {
            node,
            refused: false,
        }));
        self.place_entry();
        self.entry.set_visible(true);
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
        self.area.queue_draw();
    }

    /// Put the box over its label, as wide as its text needs.
    fn place_entry(&self) {
        let Some(node) = self.edit.borrow().as_ref().map(|edit| edit.node) else {
            return;
        };
        let depth = self.nodes.borrow()[node].depth;
        let row = self.row(node).unwrap_or(0) - self.vertical.value() as i32;
        let x = LABEL_X + depth * INDENT - EDIT_LEFT - self.horizontal.value() as i32;
        let width = self.text_width(&self.entry.text()) + AROUND_TEXT + AROUND_EDIT;
        self.entry.set_size_request(width.max(EDIT_MIN_WIDTH), ROW);
        self.entry.set_margin_start(x.max(0));
        self.entry.set_margin_top((row * ROW).max(0));
    }

    /// Close the box, renaming the folder to what it holds if `commit`.
    fn end_edit(self: &Rc<Self>, commit: bool) {
        let node = match &*self.edit.borrow() {
            Some(edit) if !edit.refused => edit.node,
            _ => return,
        };
        self.balloon.hide();
        let (file, name) = {
            let node = &self.nodes.borrow()[node];
            (node.file.clone(), node.name.clone())
        };
        let renamed = match file {
            Some(file) if commit => desktop::renamed(&file, &name, false, &self.entry.text()),
            _ => Ok(None),
        };
        match renamed {
            Ok(renamed) => {
                if let Some((file, name)) = renamed {
                    let width = self.text_width(&name) + AROUND_TEXT;
                    let node = &mut self.nodes.borrow_mut()[node];
                    node.dir = Some(file.clone());
                    node.file = Some(file);
                    node.name = name;
                    node.width = width;
                }
                self.edit.replace(None);
                self.entry.set_visible(false);
                self.refresh();
            }
            // The box stays while XP says why not, then starts again.
            Err((title, why)) => {
                if let Some(edit) = self.edit.borrow_mut().as_mut() {
                    edit.refused = true;
                }
                let this = self.clone();
                let owner = self.window.upcast_ref();
                message_box::file_error(Some(owner), title, &why, move || this.begin_edit(node));
            }
        }
    }

    fn icon(&self, icon: &gio::Icon) -> Option<Pixbuf> {
        let key = IconExt::to_string(icon).map_or_else(String::new, Into::into);
        let mut icons = self.icons.borrow_mut();
        icons
            .entry(key)
            .or_insert_with(|| {
                let theme = gtk::IconTheme::for_display(&self.area.display());
                desktop::pixbuf(&theme, icon, 16)
            })
            .clone()
    }

    fn draw(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
        width: i32,
        height: i32,
    ) -> Result<(), cairo::Error> {
        set_color(cr, WHITE);
        cr.paint()?;
        cr.translate(-self.horizontal.value(), 0.0);
        let active = self.window.is_active() && area.has_focus();
        let editing = self.edit.borrow().as_ref().map(|edit| edit.node);
        let layout = area.create_pango_layout(None);
        let arrow = self.icon(&themed("emblem-symbolic-link"));
        let top = self.vertical.value() as usize;
        let shown = (height / ROW + 1) as usize;
        for (row, &i) in self.rows.borrow().iter().skip(top).take(shown).enumerate() {
            let opens = self.opens(i);
            let nodes = self.nodes.borrow();
            let node = &nodes[i];
            let (x, y) = (node.depth * INDENT, row as i32 * ROW);
            if x > width + self.horizontal.value() as i32 {
                continue;
            }
            if node.depth > 0 && opens {
                self.draw_button(cr, x + ICON_X - INDENT, y, node.expanded)?;
            }
            // A plain folder is an open one while it's selected.
            let icon = if self.selected.get() == i && is_plain_folder(&node.icon) {
                self.icon(&gio::ThemedIcon::from_names(&["folder-open", "folder"]).upcast())
            } else {
                self.icon(&node.icon)
            };
            let arrow = arrow.as_ref().filter(|_| node.shortcut);
            for icon in icon.iter().chain(arrow) {
                cr.set_source_pixbuf(icon, (x + ICON_X).into(), y.into());
                cr.paint()?;
            }
            if editing == Some(i) {
                continue;
            }
            let label = Rect {
                x: x + LABEL_X,
                y,
                width: node.width,
                height: ROW,
            };
            let selected = self.selected.get() == i;
            let hot = self.hot.get() == Some(i);
            if selected {
                set_color(cr, if active { HIGHLIGHT } else { FACE });
                cr.rectangle(label.x.into(), y.into(), label.width.into(), ROW.into());
                cr.fill()?;
            }
            set_color(
                cr,
                match (selected, active, hot) {
                    (true, true, _) => WHITE,
                    (false, _, true) => HOT,
                    _ => 0,
                },
            );
            layout.set_text(&node.name);
            let text_x = f64::from(label.x + TEXT_X);
            cr.move_to(text_x, (y + 2).into());
            pangocairo::functions::show_layout(cr, &layout);
            if hot {
                let width = label.width - AROUND_TEXT;
                cr.rectangle(text_x, (y + UNDERLINE).into(), width.into(), 1.0);
                cr.fill()?;
            }
            if selected && active && self.cues.get() {
                focus_rect(cr, label)?;
            }
        }
        Ok(())
    }

    /// Luna's plus or minus in an indent, or one like it.
    fn draw_button(
        &self,
        cr: &cairo::Context,
        x: i32,
        y: i32,
        expanded: bool,
    ) -> Result<(), cairo::Error> {
        let (x, y) = (f64::from(x + BUTTON.0), f64::from(y + BUTTON.1));
        if let Some(buttons) = &self.buttons {
            cr.set_source_pixbuf(buttons, x, if expanded { y - 9.0 } else { y });
            cr.rectangle(x, y, 9.0, 9.0);
            return cr.fill();
        }
        set_color(cr, 0x7b_9e_bd);
        cr.set_line_width(1.0);
        cr.rectangle(x + 0.5, y + 0.5, 8.0, 8.0);
        cr.stroke()?;
        set_color(cr, 0);
        cr.rectangle(x + 2.0, y + 4.0, 5.0, 1.0);
        if !expanded {
            cr.rectangle(x + 4.0, y + 2.0, 1.0, 5.0);
        }
        cr.fill()
    }
}

/// Have `entry` edit a name in a list, as XP's: `changed` as it's typed, and `ended` with whether
/// to keep it, and whether a key ended it or the focus leaving.
pub fn connect_name(
    entry: &gtk::Entry,
    balloon: &Rc<Balloon>,
    changed: impl Fn() + 'static,
    ended: impl Fn(bool, bool) + 'static,
) {
    let (weak, tip) = (entry.downgrade(), balloon.clone());
    entry
        .delegate()
        .expect("an entry's text")
        .connect_insert_text(move |text, typed, at| {
            // XP leaves refused characters out of what's typed or pasted, and says so.
            if let Some(entry) = weak.upgrade()
                && typed.contains(desktop::REFUSED)
            {
                text.stop_signal_emission_by_name("insert-text");
                text.insert_text(&typed.replace(desktop::REFUSED, ""), at);
                let x = entry.margin_start() + entry.width_request() / 2;
                let y = entry.margin_top() + ROW;
                tip.show(desktop::REFUSED_WHY, (x, y), desktop::REFUSED_TIME);
            }
        });
    let tip = balloon.clone();
    entry.connect_changed(move |_| {
        tip.hide();
        changed();
    });
    let ended = Rc::new(ended);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let ended = ended.clone();
        move |_, key, _, _| {
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter => ended(true, true),
                gdk::Key::Escape => ended(false, true),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    });
    entry.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(move |_| ended(true, false));
    entry.add_controller(focus);
}

pub const COMMAND: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK
    .union(gdk::ModifierType::ALT_MASK)
    .union(gdk::ModifierType::SUPER_MASK);

/// What's in a folder, or as much of it as can be read.
async fn list(dir: &gio::File) -> Vec<Listed> {
    read(dir).await.unwrap_or_else(|e| {
        log!("cannot read {}: {e}", dir.uri());
        Vec::new()
    })
}

/// What's in a folder, as the desktop shows files, read in parts so that a long one doesn't hold
/// the shell up.
pub async fn read(dir: &gio::File) -> Result<Vec<Listed>, glib::Error> {
    let flags = gio::FileQueryInfoFlags::NONE;
    let entries = dir
        .enumerate_children_future(desktop::LISTED, flags, glib::Priority::DEFAULT)
        .await?;
    let mut listed = Vec::new();
    loop {
        match entries
            .next_files_future(200, glib::Priority::DEFAULT)
            .await
        {
            Ok(infos) if !infos.is_empty() => listed.extend(
                infos
                    .iter()
                    .filter_map(|info| Listed::new(&dir.child(info.name()), info)),
            ),
            Ok(_) => break,
            Err(e) => {
                log!("cannot read all of {}: {e}", dir.uri());
                break;
            }
        }
    }
    Ok(listed)
}

/// For `winxp-shell --tree`: the rows in `widget`, if it is the tree's, as `xp.sh probe items`
/// gives them: each its label's rect, or "-" out of view.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    let Some(browse) = OPEN.with(|open| open.borrow().upgrade()) else {
        return Vec::new();
    };
    if browse.area.upcast_ref::<gtk::Widget>() != widget {
        return Vec::new();
    }
    let top = browse.vertical.value() as i32;
    let left = origin.0 as i32 - browse.horizontal.value() as i32;
    let rows = browse.rows.borrow().clone();
    rows.iter()
        .enumerate()
        .map(|(row, &i)| {
            let opens = browse.opens(i);
            let node = &browse.nodes.borrow()[i];
            let y = (row as i32 - top) * ROW;
            let mut line = "  ".repeat(node.depth as usize);
            if (0..browse.area.height()).contains(&y) {
                let x = left + LABEL_X + node.depth * INDENT;
                let y = origin.1 as i32 + y;
                let _ = write!(line, "{x},{y} {}x{ROW}", node.width);
            } else {
                line.push('-');
            }
            if opens {
                line.push_str(if node.expanded {
                    " expanded"
                } else {
                    " collapsed"
                });
            }
            if browse.selected.get() == i {
                line.push_str(" selected");
            }
            let _ = write!(line, " {:?}", node.name);
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As XP scrolled: My Computer opened in the third row, its last folder in the eleventh, and
    /// a folder opened with more in it than fits.
    #[test]
    fn scrolls_as_xps() {
        assert_eq!(scrolled_to(0, 10, 4, 10), 1);
        assert_eq!(scrolled_to(0, 10, 4, 9), 0);
        assert_eq!(scrolled_to(0, 10, 7, 200), 7);
        assert_eq!(scrolled_to(5, 10, 2, 2), 2);
    }

    /// The search takes the selected row too, goes round, and leaves case aside.
    #[test]
    fn searches_as_xps() {
        let names = ["Desktop", "My Documents", "My Computer", "New Shortcut"];
        assert_eq!(search(&names, 1, "m"), Some(1));
        assert_eq!(search(&names, 2, "my d"), Some(1));
        assert_eq!(search(&names, 0, "N"), Some(3));
        assert_eq!(search(&names, 0, "s"), None);
    }
}
