//! XP's Properties of files and folders (shell32's), from the desktop's menu or Alt+Enter: the
//! General tab of a file, of a folder, or of several items together. A single shortcut's other
//! tabs are shortcut_properties.rs'. Those of XP's own icons are still to come.
//!
//! Laid out as XP's, each control at its place and size in the 361x477 client area, or 361x423
//! with a folder (`xp.sh probe windows`, scenes `file-properties*`). The tab control is 349px
//! wide at 6,7, its page 341px at 10,29.
//!
//! - The attributes are Linux's nearest: Read-only takes away a file's write permission, and
//!   Hidden lists its name in its folder's `.hidden`, which GIO's and KDE's programs follow. What
//!   Advanced sets (archiving, indexing, NTFS' compression and encryption) has none.
//! - A folder can't be read-only in XP either: alone, its box starts filled, and is about the
//!   files in it. Files that differ start with a filled box too, and only such boxes have a third
//!   state.
//! - Changes wait for OK or Apply, the program picked with Change too, and a new name for OK:
//!   Apply goes gray without giving it, and Cancel then drops it. With a folder, XP asks whether
//!   the attributes are for what's in it as well.
//! - The size is of all that's in the folders, their own left out, and counted as it's found.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::dialogs::{self, check_box, close_on_escape, keep_access_keys, keep_focus};
use crate::message_box::{self, AttributeAnswer};
use crate::shortcut_properties::{self, ShortcutPage};
use crate::web_document::WebPage;
use crate::{clock, desktop, file_ops, file_types, open_with, shortcut_fields};

/// How wide the values are.
const VALUE: i32 = 246;
/// What Win32's Edit leaves before its text in Tahoma. In one folder's font it leaves nothing.
const EDIT_MARGIN: i32 = 3;

thread_local! {
    /// The windows open, each with its files.
    static OPEN: RefCell<Vec<(Vec<String>, glib::WeakRef<gtk::ApplicationWindow>)>> =
        const { RefCell::new(Vec::new()) };
}

/// A file as it was when the dialog opened.
struct Subject {
    file: gio::File,
    path: PathBuf,
    name: String,
    icon: gio::Icon,
    shortcut: bool,
    folder: bool,
    kind: String,
    info: gio::FileInfo,
}

impl Subject {
    fn new(file: &gio::File) -> Option<Subject> {
        let info = file
            .query_info(
                "standard::*,time::*,access::can-write",
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                gio::Cancellable::NONE,
            )
            .inspect_err(|e| log!("no properties of {}: {e}", file.uri()))
            .ok()?;
        let (name, icon, shortcut) = desktop::shown(file, &info);
        let folder = info.file_type() == gio::FileType::Directory;
        Some(Subject {
            path: file.path()?,
            kind: if folder {
                "File Folder".to_owned()
            } else if shortcut {
                "Shortcut".to_owned()
            } else {
                file_types::type_name(file)
            },
            file: file.clone(),
            name,
            icon,
            shortcut,
            folder,
            info,
        })
    }

    fn read_only(&self) -> bool {
        self.info.file_type() == gio::FileType::Regular && !self.info.boolean("access::can-write")
    }

    fn hidden(&self) -> bool {
        match (self.path.parent(), self.path.file_name()) {
            (Some(dir), Some(name)) => Hidden::of(dir).has(name),
            _ => false,
        }
    }

    fn date(&self, at: Option<glib::DateTime>) -> String {
        at.and_then(|utc| utc.to_local().ok())
            .map(|at| clock::long_date_and_time(&at))
            .unwrap_or_default()
    }
}

/// A check box for an attribute: set, not, or as each file has it (None).
struct Mark {
    check: gtk::CheckButton,
    state: Cell<Option<bool>>,
    applied: Cell<Option<bool>>,
    setting: Cell<bool>,
}

impl Mark {
    fn new(label: &str, state: Option<bool>) -> Rc<Mark> {
        let check = check_box(label);
        check.set_size_request(75, 16);
        let mark = Rc::new(Mark {
            check,
            state: Cell::new(state),
            applied: Cell::new(state),
            setting: Cell::new(false),
        });
        mark.set(state);
        let three = state.is_none();
        mark.check.connect_toggled({
            let mark = Rc::downgrade(&mark);
            move |_| {
                if let Some(mark) = mark.upgrade().filter(|mark| !mark.setting.get()) {
                    mark.set(next_state(mark.state.get(), three));
                }
            }
        });
        mark
    }

    /// XP counts the focus rectangle's dots from the control's corner on the screen, so on an odd
    /// row of the page they start a pixel later.
    fn put(&self, on: &gtk::Fixed, x: i32, y: i32) {
        if y % 2 == 1 {
            self.check.add_css_class("later-dots");
        }
        put(on, &self.check, x, y);
    }

    fn set(&self, state: Option<bool>) {
        self.state.set(state);
        self.setting.set(true);
        self.check.set_inconsistent(state.is_none());
        self.check.set_active(state == Some(true));
        self.setting.set(false);
    }

    /// What to change the attribute to, if it's to be changed.
    fn change(&self) -> Option<bool> {
        self.state
            .get()
            .filter(|_| self.state.get() != self.applied.get())
    }
}

/// The state a click takes a box to, as Win32's boxes with two or `three` states.
fn next_state(state: Option<bool>, three: bool) -> Option<bool> {
    match state {
        Some(false) => Some(true),
        Some(true) if three => None,
        _ => Some(false),
    }
}

/// The value the files share, or None.
fn common<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

/// A shortcut's other page.
enum LinkPage {
    Shortcut(Rc<ShortcutPage>),
    Web(Rc<WebPage>),
}

impl LinkPage {
    fn focus(&self) {
        match self {
            LinkPage::Shortcut(page) => page.focus(),
            LinkPage::Web(page) => page.focus(),
        }
    }

    /// Make the changes, and give the shortcut's file, which may be another; or say why not.
    async fn apply(&self) -> Option<gio::File> {
        match self {
            LinkPage::Shortcut(page) => page.apply(),
            LinkPage::Web(page) => page.apply().await,
        }
    }
}

struct Dialog {
    window: gtk::ApplicationWindow,
    files: RefCell<Vec<gio::File>>,
    folder: bool,
    /// A shortcut's other page, and the pages.
    shortcut: Option<LinkPage>,
    notebook: gtk::Notebook,
    /// The name's box, and the name it has. Several files have none.
    name: Option<(gtk::Entry, String)>,
    /// The program picked, and what its type is to be called.
    picked: RefCell<Option<(gio::AppInfo, String, gio::File)>>,
    read_only: Rc<Mark>,
    hidden: Rc<Mark>,
    apply: gtk::Button,
    /// Whether changes are being made.
    busy: Cell<bool>,
}

/// Open the Properties of `files`, the first the one whose name shows, or bring them forward if
/// they're open.
pub fn open(app: &gtk::Application, files: &[gio::File]) {
    let mut uris: Vec<String> = files.iter().map(|file| file.uri().into()).collect();
    uris.sort();
    let (there, others) = OPEN.with_borrow_mut(|open| {
        open.retain(|(_, window)| window.upgrade().is_some());
        let there = open.iter().find(|(files, _)| *files == uris);
        (there.and_then(|(_, window)| window.upgrade()), open.len())
    });
    if let Some(window) = there {
        window.present();
        return;
    }
    let subjects: Vec<Subject> = files.iter().filter_map(Subject::new).collect();
    let Some(first) = subjects.first() else {
        return;
    };
    let title = match subjects.len() {
        1 => format!("{} Properties", first.name),
        _ => format!("{}, ... Properties", first.name),
    };
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(title)
        .resizable(false)
        .build();
    window.add_css_class("file-properties");
    let keyboard = message_box::by_keyboard();
    let cues = [
        keep_access_keys(&window, keyboard),
        keep_focus(&window, keyboard),
    ];
    message_box::follow_input(&window);
    OPEN.with_borrow_mut(|open| open.push((uris, window.downgrade())));

    build(&window, &subjects, cues);
    window.present();
    // labwc places it by its ID (compositor/labwc/rc.xml), a step further for each one open.
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        let steps = "+".repeat(others % 5);
        toplevel.set_application_id(&format!("winxp-file-properties{steps}"));
    }
}

pub fn put(on: &gtk::Fixed, widget: &impl IsA<gtk::Widget>, x: i32, y: i32) {
    on.put(widget, x.into(), y.into());
}

pub fn label(on: &gtk::Fixed, text: &str, x: i32, y: i32) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .build();
    put(on, &label, x, y);
    label
}

/// A value, XP's read-only Edit without a border: the mouse can select in it, but Tab passes it
/// by, and what's too long is cut off.
fn value(on: &gtk::Fixed, text: &str, x: i32, y: i32, width: i32) -> gtk::Label {
    value_in(on, text, (x, y, width), EDIT_MARGIN)
}

pub fn value_in(
    on: &gtk::Fixed,
    text: &str,
    (x, y, width): (i32, i32, i32),
    margin: i32,
) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .selectable(true)
        .build();
    let clip = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::External)
        .can_focus(false)
        .child(&label)
        .build();
    // Only a press lets the focus in.
    let press = gtk::GestureClick::new();
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    press.connect_pressed({
        let clip = clip.downgrade();
        move |_, _, _, _| {
            if let Some(clip) = clip.upgrade() {
                clip.set_can_focus(true);
            }
        }
    });
    clip.add_controller(press);
    label.connect_has_focus_notify({
        let clip = clip.downgrade();
        move |label| {
            if let Some(clip) = clip.upgrade().filter(|_| !label.has_focus()) {
                clip.set_can_focus(false);
            }
        }
    });
    clip.set_size_request(width - margin, 23);
    put(on, &clip, x + margin, y);
    label
}

/// XP's etched line, 318px wide.
pub fn line(on: &gtk::Fixed, y: i32) {
    line_of(on, y, 318);
}

pub fn line_of(on: &gtk::Fixed, y: i32, width: i32) {
    let line = gtk::Box::builder().css_classes(["etched"]).build();
    line.set_size_request(width, 2);
    put(on, &line, 11, y);
}

pub fn button(on: &gtk::Fixed, text: &str, x: i32, y: i32, width: i32) -> gtk::Button {
    let button = gtk::Button::with_mnemonic(text);
    button.set_size_request(width, 23);
    put(on, &button, x, y);
    button
}

/// Fill the window in.
fn build(window: &gtk::ApplicationWindow, subjects: &[Subject], cues: [Rc<Cell<bool>>; 2]) {
    let first = &subjects[0];
    let several = subjects.len() > 1;
    let folder = subjects.iter().any(|s| s.folder);
    let height = if folder { 354 } else { 408 };
    let shown = if first.shortcut && !several {
        shortcut_fields::read(&first.file)
    } else {
        None
    };
    // XP's templates for one folder, and for a program's or an Internet shortcut, have the older
    // dialogs' font.
    let older = shown.as_ref().is_some_and(|s| s.program || s.web) || folder && !several;
    if older {
        window.add_css_class("folder");
    }

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(361, height + 69);
    let notebook = gtk::Notebook::new();
    notebook.set_size_request(349, height + 26);
    put(&fixed, &notebook, 6, 7);
    let ok = button(&fixed, "OK", 118, height + 39, 75);
    let cancel = button(&fixed, "Cancel", 199, height + 39, 75);
    let apply = button(&fixed, "_Apply", 280, height + 39, 75);
    apply.set_sensitive(false);

    let page = gtk::Fixed::new();
    page.set_size_request(341, height);
    add_page(&notebook, &page, "General", 30);
    let changed = {
        let apply = apply.downgrade();
        move || {
            if let Some(apply) = apply.upgrade() {
                apply.set_sensitive(true);
            }
        }
    };
    let shortcut = shown.as_ref().map(|shown| {
        let looks = (first.name.as_str(), &first.icon);
        if shown.web {
            let web = WebPage::new(window, &first.file, shown, looks, changed.clone());
            add_page(&notebook, &web.page, "Web Document", 68);
            return LinkPage::Web(web);
        }
        let shortcut = ShortcutPage::new(window, &first.file, shown, looks, changed.clone());
        add_page(&notebook, &shortcut.page, "Shortcut", 33);
        LinkPage::Shortcut(shortcut)
    });
    let compatibility = (shown.as_ref().filter(|shown| shown.program)).map(|_| {
        let (page, link) = shortcut_properties::compatibility();
        add_page(&notebook, &page, "Compatibility", 51);
        link
    });

    let icon = if several {
        dialogs::static_icon("winxp-several-files", true)
    } else {
        dialogs::static_gicon(&first.icon, first.shortcut, true)
    };
    put(&page, &icon, 11, 11);
    line(&page, 52);

    let parent = |s: &Subject| s.path.parent().map(Path::to_path_buf);
    let place = common(subjects.iter().map(parent)).flatten();
    let place = place.map(|dir| glib::filename_display_name(&dir).to_string());
    let read_only = Mark::new(
        "_Read-only",
        // A folder's alone is about what's in it.
        common(subjects.iter().map(Subject::read_only)).filter(|_| several || !folder),
    );
    let hidden = Mark::new("_Hidden", common(subjects.iter().map(Subject::hidden)));

    let mut name = None;
    let mut change = None;
    let (counted, size, disk);
    if several {
        counted = Some(label(&page, "", 84, 18));
        label(&page, "Type:", 11, 65);
        let kind = common(subjects.iter().map(|s| s.kind.as_str()));
        let kind = kind.map_or("Multiple Types".to_owned(), |k| format!("All of type {k}"));
        value(&page, &kind, 84, 65, VALUE);
        label(&page, "Location:", 11, 91);
        let place = place.map_or("Various Folders".to_owned(), |dir| format!("All in {dir}"));
        value(&page, &place, 84, 91, VALUE);
        label(&page, "Size:", 11, 117);
        size = value(&page, "", 84, 117, VALUE);
        label(&page, "Size on disk:", 11, 143);
        disk = value(&page, "", 84, 143, VALUE);
        line(&page, 169);
        // XP's label has no room for its colon.
        label(&page, "Attributes", 11, 182);
        read_only.put(&page, 84, 182);
        hidden.put(&page, 84, 205);
        button(&page, "A_dvanced...", 255, 179, 75).set_sensitive(false);
    } else {
        let entry = gtk::Entry::builder()
            .text(&first.name)
            .activates_default(true)
            .build();
        entry.set_size_request(VALUE, 23);
        put(&page, &entry, 84, 18);
        name = Some((entry, first.name.clone()));
        let place = place.unwrap_or_default();
        let created = first.date(first.info.creation_date_time());
        if folder {
            for (text, y) in [
                ("Type:", 65),
                ("Location:", 91),
                ("Size:", 117),
                ("Size on disk:", 143),
                ("Contains:", 169),
                ("Created:", 208),
                ("Attributes:", 247),
            ] {
                label(&page, text, 11, y);
            }
            let plain = |text: &str, y| value_in(&page, text, (84, y, VALUE), 0);
            plain(&first.kind, 65);
            plain(&place, 91);
            size = plain("", 117);
            disk = plain("", 143);
            counted = Some(label(&page, "", 84, 169));
            line(&page, 195);
            plain(&created, 208);
            line(&page, 234);
            read_only.put(&page, 84, 247);
            hidden.put(&page, 84, 270);
            button(&page, "A_dvanced...", 224, 244, 105).set_sensitive(false);
        } else {
            // A program's or a folder's shortcut opens with nothing.
            let opened = match (&shortcut, &shown) {
                (Some(LinkPage::Shortcut(page)), Some(shown)) if !shown.program && !shown.fixed => {
                    page.found()
                }
                (Some(_), _) => None,
                (None, _) => Some(first.file.clone()),
            };
            let opened = opened.filter(|file| {
                let kind =
                    file.query_file_type(gio::FileQueryInfoFlags::NONE, None::<&gio::Cancellable>);
                kind != gio::FileType::Directory
            });
            let second = if opened.is_some() {
                "Opens with:"
            } else {
                "Description:"
            };
            let value = |text: &str, y| {
                value_in(
                    &page,
                    text,
                    (84, y, VALUE),
                    if older { 0 } else { EDIT_MARGIN },
                )
            };
            for (text, y) in [
                ("Type of file:", 65),
                (second, 91),
                ("Location:", 130),
                ("Size:", 156),
                ("Size on disk:", 182),
                ("Created:", 221),
                ("Modified:", 247),
                ("Accessed:", 273),
                ("Attributes:", 312),
            ] {
                label(&page, text, 11, y);
            }
            value(
                match &shown {
                    Some(shown) if shown.web => &shown.kind,
                    _ => &first.kind,
                },
                65,
            );
            if let Some(file) = opened {
                let program = gtk::Fixed::new();
                put(&page, &program, 84, 91);
                show_program(&program, file_types::default_program(&file).as_ref());
                let button = button(&page, "_Change...", 224, 88, 105);
                change = Some((button, program, file));
            } else if let Some(shown) = &shown {
                value(shown.description.as_ref().unwrap_or(&first.name), 91);
            }
            for y in [117, 208, 299] {
                line(&page, y);
            }
            value(&place, 130);
            size = value("", 156);
            disk = value("", 182);
            counted = None;
            value(&created, 221);
            let modified = first.date(first.info.modification_date_time());
            value(&modified, 247);
            let accessed = first.date(first.info.access_date_time());
            value(&accessed, 273);
            read_only.put(&page, 84, 312);
            hidden.put(&page, 164, 312);
            button(&page, "A_dvanced...", 255, 309, 75).set_sensitive(false);
            // A link has no permissions of its own.
            let link = first.info.is_symlink();
            read_only.check.set_sensitive(!link);
        }
    }
    show_count(window, subjects, size, disk, counted);

    let dialog = Rc::new(Dialog {
        window: window.clone(),
        files: RefCell::new(subjects.iter().map(|s| s.file.clone()).collect()),
        folder,
        shortcut,
        notebook,
        name,
        picked: RefCell::default(),
        read_only,
        hidden,
        apply,
        busy: Cell::new(false),
    });
    dialog.connect(&ok, &cancel, change, changed);
    close_on_escape(window);
    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    focus_pages(&dialog, compatibility, cues);
    if dialog.shortcut.is_some() {
        dialog.notebook.set_current_page(Some(1));
    }
    dialog.focus_page(None);
}

fn add_page(notebook: &gtk::Notebook, page: &gtk::Fixed, title: &str, width: i32) {
    let tab = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .width_request(width)
        .build();
    notebook.append_page(page, Some(&tab));
}

/// As in XP, a click on a tab gives the keyboard to its page, and hides the access keys and the
/// focus until a key shows them again.
fn focus_pages(
    dialog: &Rc<Dialog>,
    compatibility: Option<gtk::Box>,
    [access_keys, focus]: [Rc<Cell<bool>>; 2],
) {
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let before = Rc::new(Cell::new(None));
    click.connect_pressed({
        let (dialog, before) = (Rc::downgrade(dialog), before.clone());
        move |_, _, _, _| {
            before.set(dialog.upgrade().and_then(|d| d.notebook.current_page()));
        }
    });
    click.connect_released({
        let dialog = Rc::downgrade(dialog);
        move |_, _, _, _| {
            if let Some(dialog) = dialog.upgrade()
                && dialog.notebook.current_page() != before.get()
            {
                access_keys.set(false);
                focus.set(false);
                dialog.window.set_mnemonics_visible(false);
                dialog.window.set_focus_visible(false);
                dialog.focus_page(compatibility.as_ref());
            }
        }
    });
    dialog.notebook.add_controller(click);
}

/// The program a file opens with: its icon and name, or that there's none.
fn show_program(on: &gtk::Fixed, app: Option<&gio::AppInfo>) {
    while let Some(child) = on.first_child() {
        on.remove(&child);
    }
    let Some(app) = app else {
        value(on, "Unknown application", 0, 0, 134);
        return;
    };
    let icon = app
        .icon()
        .unwrap_or_else(|| desktop::themed("application-x-executable"));
    let theme = gtk::IconTheme::for_display(&on.display());
    if let Some(icon) = desktop::pixbuf(&theme, &icon, 16) {
        let picture = gtk::Picture::for_paintable(&gdk::Texture::for_pixbuf(&icon));
        picture.set_can_shrink(false);
        put(on, &picture, 0, 0);
    }
    value(on, &app.name(), 23, 0, 111);
}

/// What's in the files and folders, counted on a thread of its own.
#[derive(Default)]
struct Count {
    size: AtomicU64,
    disk: AtomicU64,
    files: AtomicU64,
    folders: AtomicU64,
    done: AtomicBool,
    stop: AtomicBool,
}

impl Count {
    /// Count what's at `path`; a folder itself only if it isn't the one asked about (`alone`).
    fn add(&self, path: &Path, alone: bool) {
        if self.stop.load(Relaxed) {
            return;
        }
        let Ok(found) = fs::symlink_metadata(path) else {
            return;
        };
        if !found.is_dir() {
            self.files.fetch_add(1, Relaxed);
            self.size.fetch_add(found.len(), Relaxed);
            self.disk.fetch_add(found.blocks() * 512, Relaxed);
            return;
        }
        if !alone {
            self.folders.fetch_add(1, Relaxed);
        }
        for child in fs::read_dir(path).into_iter().flatten().flatten() {
            self.add(&child.path(), false);
        }
    }
}

/// A size in short, and to the byte.
fn both_sizes(bytes: u64) -> String {
    let all = message_box::thousands(bytes);
    format!("{} ({all} bytes)", file_ops::size_text(bytes))
}

fn show_count(
    window: &gtk::ApplicationWindow,
    subjects: &[Subject],
    size: gtk::Label,
    disk: gtk::Label,
    counted: Option<gtk::Label>,
) {
    let count = Arc::new(Count::default());
    let paths: Vec<PathBuf> = subjects.iter().map(|s| s.path.clone()).collect();
    let show = {
        let count = count.clone();
        move || {
            size.set_label(&both_sizes(count.size.load(Relaxed)));
            disk.set_label(&both_sizes(count.disk.load(Relaxed)));
            if let Some(counted) = &counted {
                let (files, folders) = (count.files.load(Relaxed), count.folders.load(Relaxed));
                let (files, folders) = (files as i64, folders as i64);
                counted.set_label(&format!("{files} Files, {folders} Folders"));
            }
        }
    };
    window.connect_unmap({
        let count = count.clone();
        move |_| count.stop.store(true, Relaxed)
    });
    let counting = gio::spawn_blocking({
        let count = count.clone();
        move || {
            let alone = paths.len() == 1;
            for path in &paths {
                count.add(path, alone);
            }
            count.done.store(true, Relaxed);
        }
    });
    show();
    glib::timeout_add_local(Duration::from_millis(250), {
        let show = show.clone();
        move || {
            if count.done.load(Relaxed) || count.stop.load(Relaxed) {
                return glib::ControlFlow::Break;
            }
            show();
            glib::ControlFlow::Continue
        }
    });
    glib::spawn_future_local(async move {
        let _ = counting.await;
        show();
    });
}

impl Dialog {
    fn connect(
        self: &Rc<Self>,
        ok: &gtk::Button,
        cancel: &gtk::Button,
        change: Option<(gtk::Button, gtk::Fixed, gio::File)>,
        changed: impl Fn() + Clone + 'static,
    ) {
        for mark in [&self.read_only, &self.hidden] {
            dialogs::enter_presses(&mark.check, ok);
            let changed = changed.clone();
            mark.check.connect_toggled(move |_| changed());
        }
        if let Some((entry, _)) = &self.name {
            let changed = changed.clone();
            entry.connect_changed(move |_| changed());
        }
        if let Some((button, program, file)) = change {
            let dialog = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                let Some(this) = dialog.upgrade() else {
                    return;
                };
                let file = file.clone();
                let (dialog, program, changed) = (dialog.clone(), program.clone(), changed.clone());
                let opened = file.clone();
                open_with::pick(this.window.upcast_ref(), file, move |app, description| {
                    if let Some(this) = dialog.upgrade() {
                        show_program(&program, Some(&app));
                        this.picked
                            .replace(Some((app, description, opened.clone())));
                        changed();
                    }
                });
            });
        }
        let run = |closes: bool| {
            let dialog = Rc::downgrade(self);
            move |_: &gtk::Button| {
                let Some(dialog) = dialog.upgrade().filter(|d| !d.busy.replace(true)) else {
                    return;
                };
                glib::spawn_future_local(async move {
                    let done = dialog.apply().await && (!closes || dialog.rename());
                    dialog.busy.set(false);
                    if done && closes {
                        dialog.window.close();
                    }
                });
            }
        };
        ok.connect_clicked(run(true));
        self.apply.connect_clicked(run(false));
        let window = self.window.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
        // The window holds the dialog until it closes, and its handlers don't, or neither would go.
        let dialog = Cell::new(Some(self.clone()));
        self.window.connect_unmap(move |_| drop(dialog.take()));
    }

    /// Give a page the keyboard, the one that shows.
    fn focus_page(&self, compatibility: Option<&gtk::Box>) {
        // GTK had given it to the name, and leaves that selected.
        if let Some((name, _)) = &self.name {
            name.select_region(0, 0);
        }
        match (self.notebook.current_page(), &self.shortcut, compatibility) {
            (Some(1), Some(shortcut), _) => shortcut.focus(),
            (Some(2), _, Some(link)) => {
                link.grab_focus();
            }
            // Grayed, as a link's, it can't have it.
            _ if self.read_only.check.is_sensitive() => {
                self.read_only.check.grab_focus();
            }
            _ => {
                self.hidden.check.grab_focus();
            }
        }
    }

    /// Make the changes but the name's. False if the user cancels, or they can't be made.
    async fn apply(&self) -> bool {
        if let Some(shortcut) = &self.shortcut {
            let Some(now) = shortcut.apply().await else {
                self.notebook.set_current_page(Some(1));
                return false;
            };
            let old = self.files.replace(vec![now.clone()]).remove(0);
            if !old.equal(&now) {
                desktop::replaced(&old, &now);
                if let (Some(old), Some(new)) = (old.path(), now.path())
                    && let Err(e) = stay_hidden(&old, &new)
                {
                    log!("cannot hide {}: {e}", new.display());
                }
            }
        }
        let (read_only, hidden) = (self.read_only.change(), self.hidden.change());
        let mut within = false;
        if self.folder && (read_only.is_some() || hidden.is_some()) {
            let several = self.files.borrow().len() > 1;
            match confirm(self.window.upcast_ref(), read_only, hidden, several).await {
                Some(all) => within = all,
                None => return false,
            }
        }
        let picked = self.picked.take();
        if let Some((app, description, file)) = picked
            && let Err(e) = file_types::set_default(&file, &app, description.trim()).await
        {
            log!("cannot keep {} for {}: {e}", app.name(), file.uri());
        }
        if read_only.is_some() || hidden.is_some() {
            let paths = self
                .files
                .borrow()
                .iter()
                .filter_map(|f| f.path())
                .collect();
            if !self.set_attributes(paths, read_only, hidden, within).await {
                return false;
            }
            for mark in [&self.read_only, &self.hidden] {
                mark.applied.set(mark.state.get());
            }
        }
        self.apply.set_sensitive(false);
        true
    }

    /// Give the file the name typed, or say why not.
    fn rename(&self) -> bool {
        let Some((entry, shown)) = &self.name else {
            return true;
        };
        let text = entry.text();
        if text.contains(desktop::REFUSED) {
            let why = desktop::CANNOT_CONTAIN;
            message_box::error(Some(self.window.upcast_ref()), "Rename", why, || {});
            return false;
        }
        let file = self.files.borrow()[0].clone();
        let entry =
            (file.basename()).is_some_and(|n| n.extension().is_some_and(|e| e == "desktop"));
        match desktop::rename(&file, shown, self.shortcut.is_some() && entry, &text) {
            Ok(None) => true,
            Ok(Some((new, _))) => {
                if let (Some(old), Some(new)) = (file.path(), new.path())
                    && let Err(e) = stay_hidden(&old, &new)
                {
                    log!("cannot hide {}: {e}", new.display());
                }
                true
            }
            Err((title, why)) => {
                message_box::error(Some(self.window.upcast_ref()), title, &why, || {});
                false
            }
        }
    }

    /// Set the attributes of the files, and with `within` of all in the folders. False if the
    /// user cancels at an error.
    async fn set_attributes(
        &self,
        paths: Vec<PathBuf>,
        read_only: Option<bool>,
        hidden: Option<bool>,
        within: bool,
    ) -> bool {
        let steps = gio::spawn_blocking(move || steps(&paths, read_only, hidden, within)).await;
        let mut ignored = false;
        for step in steps.unwrap_or_default() {
            let step = Arc::new(step);
            loop {
                let failed = gio::spawn_blocking({
                    let step = step.clone();
                    move || step.run().err()
                })
                .await
                .ok()
                .flatten();
                let Some(e) = failed else {
                    break;
                };
                let path = step.path();
                log!("cannot set attributes of {}: {e}", path.display());
                if ignored {
                    break;
                }
                let owner = self.window.upcast_ref();
                match message_box::ask_attribute_error(owner, &path, &why(&e)).await {
                    AttributeAnswer::Ignore => break,
                    AttributeAnswer::IgnoreAll => {
                        ignored = true;
                        break;
                    }
                    AttributeAnswer::Retry => {}
                    AttributeAnswer::Cancel => return false,
                }
            }
        }
        true
    }
}

fn why(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            "Access is denied.".to_owned()
        }
        _ => e.to_string(),
    }
}

/// One change to make.
#[derive(Debug, PartialEq)]
enum Step {
    ReadOnly(PathBuf, bool),
    /// Of names in a folder.
    Hide(PathBuf, Vec<OsString>, bool),
}

impl Step {
    fn run(&self) -> io::Result<()> {
        match self {
            Step::ReadOnly(path, on) => {
                let mode = fs::symlink_metadata(path)?.permissions().mode();
                // Written by all who could before isn't known any more: by its owner, then.
                let mode = if *on { mode & !0o222 } else { mode | 0o200 };
                fs::set_permissions(path, fs::Permissions::from_mode(mode))
            }
            Step::Hide(dir, names, on) => hide(dir, names, *on),
        }
    }

    /// What it changes, or the first of it.
    fn path(&self) -> PathBuf {
        match self {
            Step::ReadOnly(path, _) => path.clone(),
            Step::Hide(dir, names, _) => names.first().map_or(dir.clone(), |name| dir.join(name)),
        }
    }
}

/// The changes to `paths`, and `within` the folders among them.
fn steps(
    paths: &[PathBuf],
    read_only: Option<bool>,
    hidden: Option<bool>,
    within: bool,
) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut dirs: Vec<(PathBuf, Vec<OsString>)> = Vec::new();
    for path in paths {
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        match dirs.iter_mut().find(|(there, _)| there == dir) {
            Some((_, names)) => names.push(name.to_owned()),
            None => dirs.push((dir.to_owned(), vec![name.to_owned()])),
        }
    }
    while let Some((dir, names)) = dirs.pop() {
        for name in &names {
            let path = dir.join(name);
            // A link has no permissions of its own, and isn't followed.
            let Ok(kind) = fs::symlink_metadata(&path).map(|found| found.file_type()) else {
                continue;
            };
            if let (true, Some(on)) = (kind.is_file(), read_only) {
                steps.push(Step::ReadOnly(path, on));
            } else if kind.is_dir() && within {
                let mut inside: Vec<OsString> = (fs::read_dir(&path).into_iter().flatten())
                    .flatten()
                    .map(|child| child.file_name())
                    .filter(|name| name != ".hidden")
                    .collect();
                inside.sort();
                if !inside.is_empty() {
                    dirs.push((path, inside));
                }
            }
        }
        if let Some(on) = hidden {
            steps.push(Step::Hide(dir, names, on));
        }
    }
    steps
}

/// What a folder's `.hidden` hides, as it is now: GIO keeps what it read of it for some seconds.
pub struct Hidden(BTreeSet<OsString>);

impl Hidden {
    pub fn of(dir: &Path) -> Hidden {
        Hidden(hidden_list(dir).unwrap_or_default().into_iter().collect())
    }

    pub fn has(&self, name: &OsStr) -> bool {
        name.as_bytes().starts_with(b".") || self.0.contains(name)
    }
}

/// The names in the folder's `.hidden`.
fn hidden_list(dir: &Path) -> io::Result<Vec<OsString>> {
    let text = match fs::read(dir.join(".hidden")) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    Ok(text
        .split(|&b| b == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| OsString::from_vec(line.to_vec()))
        .collect())
}

/// Put `names` on the folder's `.hidden`, a name a line, or take them off. One that starts with a
/// dot is hidden without it.
fn hide(dir: &Path, names: &[OsString], on: bool) -> io::Result<()> {
    let list = dir.join(".hidden");
    let mut lines = hidden_list(dir)?;
    let before = lines.clone();
    if on {
        let there: BTreeSet<OsString> = lines.iter().cloned().collect();
        let new = names
            .iter()
            .filter(|name| !there.contains(*name) && !name.as_bytes().starts_with(b"."));
        lines.extend(new.cloned());
    } else {
        let names: BTreeSet<&OsString> = names.iter().collect();
        lines.retain(|line| !names.contains(line));
    }
    if lines == before {
        return Ok(());
    }
    if lines.is_empty() {
        return fs::remove_file(&list);
    }
    let mut text = Vec::new();
    for line in lines {
        text.extend(line.into_vec());
        text.push(b'\n');
    }
    fs::write(&list, text)
}

/// A file that was hidden, and is renamed to `new` in its folder, stays so.
fn stay_hidden(old: &Path, new: &Path) -> io::Result<()> {
    let (Some(dir), Some(old), Some(new)) = (old.parent(), old.file_name(), new.file_name()) else {
        return Ok(());
    };
    if hidden_list(dir)?.iter().any(|name| name == old) {
        hide(dir, &[new.to_owned()], true)?;
        hide(dir, &[old.to_owned()], false)?;
    }
    Ok(())
}

/// The attributes' changes in words.
fn changes(read_only: Option<bool>, hidden: Option<bool>) -> String {
    let read_only = read_only.map(|on| {
        if on {
            "set read-only"
        } else {
            "unset read-only"
        }
    });
    let hidden = hidden.map(|on| if on { "hide" } else { "unhide" });
    let changes: Vec<&str> = read_only.into_iter().chain(hidden).collect();
    changes.join(", ")
}

/// XP's Confirm Attribute Changes: whether they're for all that's in the folder too. None if the
/// user cancels.
async fn confirm(
    owner: &gtk::Window,
    read_only: Option<bool>,
    hidden: Option<bool>,
    several: bool,
) -> Option<bool> {
    let window = gtk::ApplicationWindow::builder()
        .title("Confirm Attribute Changes")
        .resizable(false)
        .build();
    window.add_css_class("confirm-attributes");
    let keyboard = message_box::by_keyboard();
    keep_access_keys(&window, keyboard);
    keep_focus(&window, keyboard);
    message_box::follow_input(&window);
    message_box::over(window.upcast_ref(), owner);

    let what = if several {
        "the selected items"
    } else {
        "this folder"
    };
    let fixed = gtk::Fixed::new();
    fixed.set_size_request(386, 215);
    let made = "You have chosen to make the following attribute changes:";
    label(&fixed, made, 11, 11);
    value(&fixed, &changes(read_only, hidden), 53, 37, 323);
    let question = label(&fixed, "", 11, 76);
    let text = format!(
        "Do you want to apply this change to {what} only, or do you want to apply it to all \
         subfolders and files as well?"
    );
    let (text, _) = message_box::wrap(&question.pango_context(), &text, 365);
    question.set_label(&text);
    let radio = |text: &str, y| {
        let radio = check_box(text);
        radio.set_size_request(315, 16);
        put(&fixed, &radio, 53, y);
        radio
    };
    let only = radio(&format!("Apply changes to {what} only"), 115);
    let all = radio(
        &format!("Apply changes to {what}, subfolders and files"),
        138,
    );
    all.set_group(Some(&only));
    all.set_active(true);
    let ok = button(&fixed, "OK", 219, 180, 75);
    let cancel = button(&fixed, "Cancel", 300, 180, 75);
    for radio in [&only, &all] {
        dialogs::enter_presses(radio, &ok);
    }

    let (answered, wait) = message_box::answer_later();
    let answered = RefCell::new(Some(answered));
    let agreed = Rc::new(Cell::new(None));
    ok.connect_clicked({
        let (window, all, agreed) = (window.downgrade(), all.downgrade(), agreed.clone());
        move |_| {
            agreed.set(all.upgrade().map(|all| all.is_active()));
            if let Some(window) = window.upgrade() {
                window.close();
            }
        }
    });
    cancel.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        }
    });
    window.connect_unmap(move |_| {
        if let Some(answered) = answered.take() {
            answered(agreed.get());
        }
    });
    close_on_escape(&window);
    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    all.grab_focus();
    window.present();
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-confirm-attributes");
    }
    let answer = wait.await;
    message_box::give_keyboard(owner);
    answer
}

/// `path` with folders before its last name left out for "...", as PathCompactPath does, to be
/// `most` px wide.
pub fn compact_path(context: &pango::Context, path: &str, most: i32) -> String {
    let layout = pango::Layout::new(context);
    let fits = |text: &str| {
        layout.set_text(text);
        layout.pixel_size().0 <= most
    };
    let Some(at) = path.rfind('/').filter(|_| !fits(path)) else {
        return path.to_owned();
    };
    let (dirs, name) = path.split_at(at);
    let starts = dirs.char_indices().map(|(i, _)| i).rev();
    starts
        .map(|i| format!("{}...{name}", &dirs[..i]))
        .find(|text| fits(text))
        .unwrap_or_else(|| format!("...{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_go_round() {
        assert_eq!(next_state(None, true), Some(false));
        assert_eq!(next_state(Some(false), true), Some(true));
        assert_eq!(next_state(Some(true), true), None);
        assert_eq!(next_state(Some(true), false), Some(false));
    }

    #[test]
    fn words() {
        assert_eq!(changes(Some(true), Some(true)), "set read-only, hide");
        assert_eq!(changes(Some(false), None), "unset read-only");
        assert_eq!(changes(None, Some(false)), "unhide");
        assert_eq!(both_sizes(7), "7 bytes (7 bytes)");
        assert_eq!(both_sizes(9522), "9.29 KB (9,522 bytes)");
    }

    #[test]
    fn attributes_within() {
        let top = glib::mkdtemp(std::env::temp_dir().join("winxp-attributes-XXXXXX")).unwrap();
        let path = |name: &str| top.join(name);
        fs::create_dir_all(path("f/g")).unwrap();
        for name in ["f/a", "f/g/b", "c"] {
            fs::write(path(name), "x").unwrap();
        }
        let set = |paths: &[&str], read_only, hidden, within| {
            let paths: Vec<PathBuf> = paths.iter().map(|name| path(name)).collect();
            for step in steps(&paths, read_only, hidden, within) {
                step.run().unwrap();
            }
        };
        let read_only = |name: &str| fs::metadata(path(name)).unwrap().permissions().readonly();
        let list = |name: &str| fs::read_to_string(path(name)).unwrap_or_default();

        // The folder alone: only its name is hidden, and nothing is read-only.
        set(&["f"], Some(true), Some(true), false);
        assert_eq!(list(".hidden"), "f\n");
        assert!(!read_only("f") && !read_only("f/a"));
        set(&["f", "c"], Some(true), Some(true), true);
        assert_eq!(list(".hidden"), "f\nc\n");
        assert_eq!(list("f/.hidden"), "a\ng\n");
        assert_eq!(list("f/g/.hidden"), "b\n");
        assert!(read_only("f/a") && read_only("f/g/b") && read_only("c") && !read_only("f/g"));
        stay_hidden(&path("c"), &path("d")).unwrap();
        assert_eq!(list(".hidden"), "f\nd\n");
        stay_hidden(&path("d"), &path("c")).unwrap();
        // And back, leaving no list behind.
        set(&["f", "c"], Some(false), Some(false), true);
        assert!(!read_only("f/g/b") && !path(".hidden").exists());
        assert!(!path("f/g/.hidden").exists());

        let count = Count::default();
        count.add(&path("f"), true);
        let counted = [&count.files, &count.folders, &count.size].map(|n| n.load(Relaxed));
        assert_eq!(counted, [2, 1, 2]);
        fs::remove_dir_all(top).unwrap();
    }
}
