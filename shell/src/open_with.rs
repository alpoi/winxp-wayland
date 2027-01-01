//! XP's Open With (shell32's OpenAs_RunDLL): the dialog to choose a program for a file, from Open
//! With in its menu, and what opening a file asks when nothing is known to open its type. Each
//! control is at its place and size in the 390x440 client area (`xp.sh probe windows`, scenes
//! `open-with*`).
//!
//! - A file whose extension no program opens gets "Windows cannot open this file" first, which
//!   leads to the web or to the dialog; one without an extension gets the dialog at once. For the
//!   system's own types XP warns before that (`file_types::guarded`).
//! - The programs known for the type are the recommended ones, by name, its default selected. With
//!   none, the list has no headings.
//! - Without "Always use the selected program", the program only joins the type's in Open With.
//! - An extension nobody knows becomes a type of its own when it's given a program, with the
//!   description typed for it, as XP's `xyz_auto_file`.

use std::cell::{Cell, RefCell};
use std::fmt::Write;
use std::rc::{Rc, Weak};
use std::time::Instant;

use gdk4_wayland::prelude::*;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};

use crate::browse::{COMMAND, FACE, HIGHLIGHT, SEARCH_TIME, WHITE, scrolled_to, search, set_color};
use crate::desktop::{self, themed};
use crate::desktop_icon::{Rect, focus_rect};
use crate::group_box::GroupBox;
use crate::message_box::{self, Unknown};
use crate::open_dialog::{self, Kind};
use crate::shortcut_start::Start;
use crate::{dialogs, file_types};

const TITLE: &str = "Open With";
/// Where a type's programs are looked up, by its extension: Microsoft's service for it is gone.
const WEB: &str = "https://fileinfo.com/extension/";

/// Where Browse... opens, as XP's in Program Files: the system's programs.
const PROGRAM_FILES: &str = "/run/current-system/sw/share/applications";

/// The list's rows, how much further in a heading's programs are, and in a row the icon, the label,
/// its text, and how much wider the label is than that.
const ROW: i32 = 18;
const INDENT: i32 = 19;
const ICON: (i32, i32) = (3, 1);
const LABEL_X: i32 = 22;
const TEXT: (i32, i32) = (2, 2);
const AROUND_TEXT: i32 = 7;

/// Open `uri` in its default program, or ask which. A dialog gives `owner`, the desktop, the
/// keyboard back.
pub fn open(owner: Option<&gtk::Window>, uri: &str) {
    open_as(owner, uri, Start::default());
}

/// Open `uri` as a shortcut to it says.
pub fn open_as(owner: Option<&gtk::Window>, uri: &str, start: Start) {
    let file = gio::File::for_uri(uri);
    if file.path().is_some_and(|path| path.is_file())
        && (file_types::guarded(&file).is_some()
            || gio::AppInfo::default_for_type(&file_types::kind(&file), false).is_none())
    {
        ask(owner, file);
    } else if let Err(e) = start.open(uri) {
        log!("cannot open {uri}: {e}");
    }
}

/// Ask what to open `file` with, which has no program.
pub fn ask(owner: Option<&gtk::Window>, file: gio::File) {
    let owner = owner.cloned();
    glib::spawn_future_local(async move {
        let owner = owner.as_ref();
        let give_back = || {
            if let Some(owner) = owner {
                message_box::give_keyboard(owner);
            }
        };
        if let Some(extension) = file_types::extension(&file) {
            if let Some(kind) = file_types::guarded(&file) {
                let icon = icon_of(&file);
                if !message_box::caution(&icon, &kind, &extension).await {
                    give_back();
                    return;
                }
            }
            match message_box::ask_unknown(&display_name(&file)).await {
                Unknown::Web => {
                    look_up(&extension);
                    return;
                }
                Unknown::List => {}
                Unknown::Cancel => {
                    give_back();
                    return;
                }
            }
        }
        choose(owner, vec![file]);
    });
}

fn display_name(file: &gio::File) -> String {
    let name = file.basename().unwrap_or_default();
    glib::filename_display_name(name).into()
}

fn icon_of(file: &gio::File) -> gio::Icon {
    desktop::file_icon(gio::content_type_get_icon(&file_types::kind(file)))
}

fn look_up(extension: &str) {
    let extension = glib::Uri::escape_string(extension, None, false);
    crate::launch_uri(&format!("{WEB}{extension}"));
}

/// A heading and its programs, or all of them without one.
struct Group {
    title: Option<&'static str>,
    open: bool,
    programs: Vec<gio::AppInfo>,
}

/// A row of the list: a group's heading, or one of its programs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct At {
    group: usize,
    program: Option<usize>,
}

/// The programs for the content type `kind`, and the row to begin at.
fn groups(kind: &str) -> (Vec<Group>, At) {
    let by_name = |programs: &mut Vec<gio::AppInfo>| {
        programs.sort_by_key(|app| app.name().to_lowercase());
    };
    let mut recommended = file_types::programs(kind);
    let default = recommended.first().cloned();
    by_name(&mut recommended);
    let mut others: Vec<_> = gio::AppInfo::all()
        .into_iter()
        .filter(|app| app.should_show() && (app.supports_files() || app.supports_uris()))
        .filter(|app| !recommended.iter().any(|r| r.equal(app)))
        .collect();
    by_name(&mut others);
    let group = |title, programs| Group {
        title,
        open: true,
        programs,
    };
    let Some(default) = default else {
        let at = At {
            group: 0,
            program: Some(0),
        };
        return (vec![group(None, others)], at);
    };
    let at = At {
        group: 0,
        program: recommended.iter().position(|app| app.equal(&default)),
    };
    let groups = vec![
        group(Some("Recommended Programs:"), recommended),
        group(Some("Other Programs:"), others),
    ];
    (groups, at)
}

/// The rows that show, in order.
fn rows(groups: &[Group]) -> Vec<At> {
    let mut rows = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        let heading = group.title.map(|_| None);
        let programs = (0..group.programs.len()).filter(|_| group.open).map(Some);
        rows.extend(
            heading
                .into_iter()
                .chain(programs)
                .map(|program| At { group: i, program }),
        );
    }
    rows
}

/// The list of programs, drawn as comctl32's tree view draws it without lines or buttons.
struct List {
    area: gtk::DrawingArea,
    /// In rows.
    vertical: gtk::Adjustment,
    groups: RefCell<Vec<Group>>,
    selected: Cell<At>,
    /// Whether the focus shows: XP shows it from the first key on.
    cues: Cell<bool>,
    search: RefCell<(String, Option<Instant>)>,
    /// Pressed on Enter or a double click, and grayed at a heading.
    ok: gtk::Button,
}

struct Dialog {
    window: gtk::ApplicationWindow,
    files: Vec<gio::File>,
    list: Rc<List>,
    /// For a type nobody knows.
    description: Option<gtk::Entry>,
    always: gtk::CheckButton,
    /// Who takes the program, instead of the files being opened in it.
    picked: Option<Picked>,
}

thread_local! {
    static OPEN: RefCell<Weak<List>> = const { RefCell::new(Weak::new()) };
}

/// Open the dialog for `files`, whose types are taken to be the first's. The `owner`, the desktop,
/// gets the keyboard once it closes.
pub fn choose(owner: Option<&gtk::Window>, files: Vec<gio::File>) {
    show(owner, files, None);
}

/// Have a program chosen to always open `file`'s type, from its Properties (`owner`), which keep
/// it: `picked` gets it (XP leaves out the link to the web here), and the description typed for a type nobody knows.
pub fn pick(owner: &gtk::Window, file: gio::File, picked: impl Fn(gio::AppInfo, String) + 'static) {
    show(Some(owner), vec![file], Some(Box::new(picked)));
}

type Picked = Box<dyn Fn(gio::AppInfo, String)>;

fn show(owner: Option<&gtk::Window>, files: Vec<gio::File>, picked: Option<Picked>) {
    let Some(file) = files.first() else {
        return;
    };
    let extension = file_types::extension(file);
    let nameless = extension.is_none();
    let unknown = !nameless && file_types::named(file).is_none();

    let window = gtk::ApplicationWindow::builder()
        .title(TITLE)
        .resizable(false)
        .build();
    window.set_application(gio::Application::default().and_downcast_ref::<gtk::Application>());
    window.add_css_class("open-with");
    dialogs::keep_access_keys(&window, message_box::cues());
    dialogs::keep_focus(&window, message_box::cues());
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(390, 440);
    let label = |text: &str, x: i32, y: i32| {
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .yalign(0.0)
            .build();
        fixed.put(&label, x.into(), y.into());
        label
    };
    let button = |label: &str, x: i32, y: i32| {
        let button = gtk::Button::with_mnemonic(label);
        button.set_size_request(75, 23);
        fixed.put(&button, x.into(), y.into());
        button
    };
    // shell32's icon 134, which its question about a shortcut whose file is gone shows too.
    fixed.put(
        &dialogs::static_icon("winxp-shortcut-gone", true),
        11.0,
        11.0,
    );
    label(
        "Choose the program you want to use to open this file:",
        54,
        11,
    );
    label("File:", 54, 37);
    let name = message_box::first_line(&window.pango_context(), &display_name(file), 312);
    label(&name, 90, 37);

    let programs = GroupBox::on_dialog("_Programs");
    programs.set_size_request(368, 294);
    fixed.put(&programs, 9.0, 59.0);
    let ok = gtk::Button::with_mnemonic("OK");
    let (groups, at) = groups(&file_types::kind(file));
    let list = List::new(groups, at, ok.clone());
    let view = list.view();
    view.set_size_request(338, if unknown { 161 } else { 210 });
    fixed.put(&view, 24.0, 80.0);
    programs.label().set_mnemonic_widget(Some(&list.area));

    let description = unknown.then(|| {
        let text = label(
            "Type a _description that you want to use for this kind of file:",
            27,
            247,
        );
        let entry = gtk::Entry::builder().activates_default(true).build();
        entry.set_size_request(308, 23);
        text.set_use_underline(true);
        text.set_mnemonic_widget(Some(&entry));
        fixed.put(&entry, 27.0, 265.0);
        entry
    });
    let always = dialogs::check_box("_Always use the selected program to open this kind of file");
    always.set_size_request(303, 16);
    always.set_active(unknown || picked.is_some());
    always.set_sensitive(!nameless && picked.is_none());
    fixed.put(&always, 27.0, 297.0);
    let browse = button("_Browse...", 291, 319);
    if let Some(extension) = extension.filter(|_| picked.is_none()) {
        // Broken where XP wraps it in its 363px.
        let link = label("", 12, 361);
        link.set_markup(
            "If the program you want is not in the list or on your computer, you can \
             <a href=\"web\">look\nfor the appropriate program on the Web</a>.",
        );
        let window = window.downgrade();
        link.connect_activate_link(move |_, _| {
            look_up(&extension);
            if let Some(window) = window.upgrade() {
                window.close();
            }
            glib::Propagation::Stop
        });
    }
    ok.set_size_request(75, 23);
    fixed.put(&ok, 210.0, 408.0);
    let cancel = button("Cancel", 291, 408);

    let dialog = Rc::new(Dialog {
        window: window.clone(),
        files,
        list,
        description,
        always,
        picked,
    });
    // The window's handlers don't hold the dialog: the window does.
    let on = |run: fn(&Rc<Dialog>)| {
        let dialog = Rc::downgrade(&dialog);
        move |_: &gtk::Button| {
            if let Some(dialog) = dialog.upgrade() {
                run(&dialog);
            }
        }
    };
    ok.connect_clicked(on(Dialog::finish));
    cancel.connect_clicked(on(|d| d.window.close()));
    browse.connect_clicked(on(Dialog::browse));
    dialogs::close_on_escape(&window);
    OPEN.with(|open| open.replace(Rc::downgrade(&dialog.list)));
    let area = dialog.list.area.clone();
    window.connect_is_active_notify({
        let area = area.downgrade();
        move |_| {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        }
    });
    window.connect_close_request({
        let dialog = Cell::new(Some(dialog));
        move |_| {
            dialog.take();
            glib::Propagation::Proceed
        }
    });
    window.connect_unmap({
        let owner = owner.map(|owner| owner.downgrade());
        move |_| {
            if let Some(owner) = owner.as_ref().and_then(|owner| owner.upgrade()) {
                message_box::give_keyboard(&owner);
            }
        }
    });

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    window.present();
    area.grab_focus();
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-open-with");
    }
}

impl Dialog {
    /// Open the files in the program selected, and close.
    fn finish(self: &Rc<Self>) {
        let Some(app) = self.list.program() else {
            return;
        };
        let always = self.always.is_active();
        let description = self.description.as_ref().map(|entry| entry.text());
        if let Some(picked) = &self.picked {
            picked(app, description.unwrap_or_default().into());
            self.window.close();
            return;
        }
        let files = self.files.clone();
        self.window.close();
        glib::spawn_future_local(async move {
            if let Some(file) = files.first() {
                let description = description.unwrap_or_default();
                let kept = if always {
                    file_types::set_default(file, &app, description.trim()).await
                } else {
                    file_types::add_program(file, &app)
                };
                if let Err(e) = kept {
                    log!("cannot keep {} for {}: {e}", app.name(), file.uri());
                }
            }
            crate::usage::open_with(&app, &files);
        });
    }

    /// Have a program picked that isn't in the list: a desktop entry or an executable file.
    fn browse(self: &Rc<Self>) {
        let purpose = open_dialog::Purpose {
            title: "Open With...",
            kinds: &[("Programs", Kind::Programs), ("All Files", Kind::All)],
            folder: PROGRAM_FILES.into(),
            name: String::new(),
            from: "with",
            save: false,
        };
        let weak = Rc::downgrade(self);
        open_dialog::open(self.window.upcast_ref(), purpose, move |path| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            match file_types::program_at(path) {
                Some(app) => this.list.add(app),
                None => {
                    let path = path.to_string_lossy();
                    let why = format!("{path}\n\nAccess is denied.");
                    message_box::error(Some(this.window.upcast_ref()), &path, &why, || {});
                }
            }
        });
    }
}

impl List {
    fn new(groups: Vec<Group>, at: At, ok: gtk::Button) -> Rc<Self> {
        let list = Rc::new(List {
            area: gtk::DrawingArea::builder()
                .focusable(true)
                .hexpand(true)
                .vexpand(true)
                .build(),
            vertical: gtk::Adjustment::new(0.0, 0.0, 0.0, 1.0, 0.0, 0.0),
            groups: RefCell::new(groups),
            selected: Cell::new(at),
            cues: Cell::new(message_box::cues()),
            search: RefCell::default(),
            ok,
        });
        list.select(at);
        list.connect();
        list
    }

    /// It in its edge, with its scroll bar when there's more than fits.
    fn view(&self) -> gtk::Box {
        let bar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&self.vertical));
        bar.set_visible(false);
        let view = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        view.add_css_class("programs");
        view.set_overflow(gtk::Overflow::Hidden);
        view.append(&self.area);
        view.append(&bar);
        self.vertical
            .connect_changed(move |a| bar.set_visible(a.upper() > a.page_size()));
        view
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |area, cr, _, height| {
            if let Some(list) = weak.upgrade()
                && let Err(e) = list.draw(area, cr, height)
            {
                log!("cannot draw the programs: {e}");
            }
        });
        let weak = Rc::downgrade(self);
        self.area.connect_resize(move |_, _, _| {
            if let Some(list) = weak.upgrade() {
                list.update_bar();
                list.bring_in();
            }
        });
        let weak = Rc::downgrade(self);
        self.vertical.connect_value_changed(move |adjustment| {
            let whole = adjustment.value().round();
            if whole != adjustment.value() {
                adjustment.set_value(whole);
            } else if let Some(list) = weak.upgrade() {
                list.area.queue_draw();
            }
        });
        self.area.connect_has_focus_notify(|area| area.queue_draw());
        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, presses, x, y| {
            if let Some(list) = weak.upgrade() {
                list.pressed(presses, x as i32, y as i32);
            }
        });
        self.area.add_controller(press);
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
            Some(list) if !mods.intersects(COMMAND) => list.key(key),
            _ => glib::Propagation::Proceed,
        });
        self.area.add_controller(keys);
    }

    fn rows(&self) -> Vec<At> {
        rows(&self.groups.borrow())
    }

    /// The program selected, if it isn't a heading.
    fn program(&self) -> Option<gio::AppInfo> {
        let at = self.selected.get();
        self.groups.borrow()[at.group]
            .programs
            .get(at.program?)
            .cloned()
    }

    fn select(&self, at: At) {
        self.selected.set(at);
        self.ok.set_sensitive(self.program().is_some());
        self.bring_in();
        self.area.queue_draw();
    }

    /// Put a program among the last group's, by name, selected, or select it if it's there.
    fn add(&self, app: gio::AppInfo) {
        let find = |groups: &[Group]| {
            groups.iter().enumerate().find_map(|(group, g)| {
                let program = Some(g.programs.iter().position(|p| p.equal(&app))?);
                Some(At { group, program })
            })
        };
        let at = {
            let mut groups = self.groups.borrow_mut();
            let at = find(&groups).unwrap_or_else(|| {
                let group = groups.len() - 1;
                let programs = &mut groups[group].programs;
                let name = app.name().to_lowercase();
                let place = programs.partition_point(|p| p.name().to_lowercase() < name);
                programs.insert(place, app.clone());
                At {
                    group,
                    program: Some(place),
                }
            });
            groups[at.group].open = true;
            at
        };
        self.update_bar();
        self.select(at);
    }

    /// Open or close a group. What's selected in one that closes no longer shows.
    fn set_open(&self, group: usize, open: bool) {
        {
            let group = &mut self.groups.borrow_mut()[group];
            if group.title.is_none() {
                return;
            }
            group.open = open;
        }
        self.update_bar();
        if !open && self.selected.get().group == group {
            self.select(At {
                group,
                program: None,
            });
        }
        self.area.queue_draw();
    }

    fn update_bar(&self) {
        let page = self.area.height() / ROW;
        // Before it has a size, there's nothing to fit.
        if page > 0 {
            let rows = self.rows().len() as i32;
            let most = f64::from((rows - page).max(0));
            let (upper, page) = (f64::from(rows), f64::from(page.min(rows)));
            let value = self.vertical.value().min(most);
            self.vertical.configure(value, 0.0, upper, 1.0, page, page);
        }
    }

    fn bring_in(&self) {
        let selected = self.selected.get();
        if let Some(row) = self.rows().iter().position(|&at| at == selected) {
            let (top, page) = (self.vertical.value(), self.vertical.page_size());
            let top = scrolled_to(top as i32, (page as i32).max(1), row as i32, row as i32);
            self.vertical.set_value(top.into());
        }
    }

    fn text(&self, at: At) -> String {
        let group = &self.groups.borrow()[at.group];
        match at.program {
            Some(i) => group.programs[i].name().into(),
            None => group.title.unwrap_or_default().to_owned(),
        }
    }

    /// Where a row's icon and label begin.
    fn left(&self, at: At) -> i32 {
        let under = at.program.is_some() && self.groups.borrow()[at.group].title.is_some();
        if under { INDENT } else { 0 }
    }

    fn label_width(&self, at: At) -> i32 {
        let layout = self.area.create_pango_layout(Some(&self.text(at)));
        layout.pixel_size().0 + AROUND_TEXT
    }

    /// The row whose icon or label is at a point.
    fn at(&self, x: i32, y: i32) -> Option<At> {
        let row = self.vertical.value() as usize + (y.max(0) / ROW) as usize;
        let at = *self.rows().get(row)?;
        let left = self.left(at);
        (left + ICON.0..left + LABEL_X + self.label_width(at))
            .contains(&x)
            .then_some(at)
    }

    fn pressed(&self, presses: i32, x: i32, y: i32) {
        self.area.grab_focus();
        let Some(at) = self.at(x, y) else {
            return;
        };
        self.select(at);
        if presses == 2 {
            if at.program.is_some() {
                self.ok.emit_clicked();
            } else {
                let open = self.groups.borrow()[at.group].open;
                self.set_open(at.group, !open);
            }
        }
    }

    fn key(&self, key: gdk::Key) -> glib::Propagation {
        use gdk::Key;
        self.cues.set(true);
        let rows = self.rows();
        let at = self.selected.get();
        let row = rows.iter().position(|&r| r == at).unwrap_or(0) as i32;
        let last = rows.len() as i32 - 1;
        let page = (self.vertical.page_size() as i32 - 1).max(1);
        let to = |row: i32| {
            if let Some(&at) = rows.get(row.clamp(0, last.max(0)) as usize) {
                self.select(at);
            }
        };
        let open = self.groups.borrow()[at.group].open;
        match key {
            Key::Up | Key::KP_Up => to(row - 1),
            Key::Down | Key::KP_Down => to(row + 1),
            Key::Page_Up | Key::KP_Page_Up => to(row - page),
            Key::Page_Down | Key::KP_Page_Down => to(row + page),
            Key::Home | Key::KP_Home => to(0),
            Key::End | Key::KP_End => to(last),
            Key::Left | Key::KP_Left if at.program.is_none() => self.set_open(at.group, false),
            Key::Left | Key::KP_Left | Key::BackSpace => {
                if self.groups.borrow()[at.group].title.is_some() {
                    self.select(At {
                        program: None,
                        ..at
                    });
                }
            }
            Key::Right | Key::KP_Right if at.program.is_none() && open => to(row + 1),
            Key::Right | Key::KP_Right | Key::KP_Add if at.program.is_none() => {
                self.set_open(at.group, true);
            }
            Key::KP_Subtract if at.program.is_none() => self.set_open(at.group, false),
            Key::Return | Key::KP_Enter => {
                self.ok.activate();
            }
            _ => match key.to_unicode().filter(|c| !c.is_control()) {
                Some(c) => self.type_ahead(c, &rows, row as usize),
                None => return glib::Propagation::Proceed,
            },
        }
        self.area.queue_draw();
        glib::Propagation::Stop
    }

    /// Select the next row that begins with what's typed.
    fn type_ahead(&self, c: char, rows: &[At], from: usize) {
        let mut search_for = self.search.borrow_mut();
        let (typed, when) = &mut *search_for;
        if when.is_none_or(|when| when.elapsed() > SEARCH_TIME) {
            typed.clear();
        }
        typed.push(c);
        *when = Some(Instant::now());
        let names: Vec<String> = rows.iter().map(|&at| self.text(at)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Some(row) = search(&names, from, typed) {
            self.select(rows[row]);
        }
    }

    fn icon(&self, at: At) -> Option<Pixbuf> {
        let icon = match at.program {
            Some(i) => self.groups.borrow()[at.group].programs[i]
                .icon()
                .unwrap_or_else(|| themed("application-x-executable")),
            None => themed("winxp-program-group"),
        };
        let theme = gtk::IconTheme::for_display(&self.area.display());
        desktop::pixbuf(&theme, &icon, 16)
    }

    fn draw(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
        height: i32,
    ) -> Result<(), cairo::Error> {
        set_color(cr, WHITE);
        cr.paint()?;
        let window = area.root().and_downcast::<gtk::Window>();
        let active = window.is_some_and(|w| w.is_active()) && area.has_focus();
        let top = self.vertical.value() as usize;
        let shown = (height / ROW + 1) as usize;
        for (row, &at) in self.rows().iter().skip(top).take(shown).enumerate() {
            let (x, y) = (self.left(at), row as i32 * ROW);
            if let Some(icon) = self.icon(at) {
                cr.set_source_pixbuf(&icon, (x + ICON.0).into(), (y + ICON.1).into());
                cr.paint()?;
            }
            let label = Rect {
                x: x + LABEL_X,
                y,
                width: self.label_width(at),
                height: ROW,
            };
            let selected = self.selected.get() == at;
            if selected {
                set_color(cr, if active { HIGHLIGHT } else { FACE });
                cr.rectangle(
                    label.x.into(),
                    y.into(),
                    label.width.into(),
                    label.height.into(),
                );
                cr.fill()?;
            }
            set_color(cr, if selected && active { WHITE } else { 0 });
            cr.move_to((label.x + TEXT.0).into(), (y + TEXT.1).into());
            let layout = area.create_pango_layout(Some(&self.text(at)));
            pangocairo::functions::show_layout(cr, &layout);
            if selected && active && self.cues.get() {
                focus_rect(cr, label)?;
            }
        }
        Ok(())
    }
}

/// For `winxp-shell --tree`: the rows in `widget`, if it is the list's, as `xp.sh probe items`
/// gives them: each its label's rect, or "-" out of view.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    let Some(list) = OPEN.with(|open| open.borrow().upgrade()) else {
        return Vec::new();
    };
    if list.area.upcast_ref::<gtk::Widget>() != widget {
        return Vec::new();
    }
    let top = list.vertical.value() as i32;
    list.rows()
        .iter()
        .enumerate()
        .map(|(row, &at)| {
            let (left, y) = (list.left(at), (row as i32 - top) * ROW);
            let mut line = if left > 0 { "  " } else { "" }.to_owned();
            if (0..list.area.height()).contains(&y) {
                let (x, y) = (origin.0 as i32 + LABEL_X + left, origin.1 as i32 + y);
                let _ = write!(line, "{x},{y} {}x{ROW}", list.label_width(at));
            } else {
                line.push('-');
            }
            if at.program.is_none() {
                line.push_str(if list.groups.borrow()[at.group].open {
                    " expanded"
                } else {
                    " collapsed"
                });
            }
            if list.selected.get() == at {
                line.push_str(" selected");
            }
            let _ = write!(line, " {:?}", list.text(at));
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> gio::AppInfo {
        gio::AppInfo::create_from_commandline("true", Some(name), gio::AppInfoCreateFlags::NONE)
            .expect("a command line")
    }

    #[test]
    fn closed_groups_keep_their_heading() {
        let group = |title, open, names: &[&str]| Group {
            title,
            open,
            programs: names.iter().map(|name| app(name)).collect(),
        };
        let at = |group, program| At { group, program };
        let groups = [
            group(
                Some("Recommended Programs:"),
                false,
                &["Notepad", "WordPad"],
            ),
            group(Some("Other Programs:"), true, &["Paint"]),
        ];
        assert_eq!(rows(&groups), [at(0, None), at(1, None), at(1, Some(0))]);
        let flat = [group(None, true, &["Notepad", "Paint"])];
        assert_eq!(rows(&flat), [at(0, Some(0)), at(0, Some(1))]);
    }
}
