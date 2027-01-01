//! What a shortcut's Properties has besides General (file_properties.rs): the Shortcut page, where
//! it opens, and for a program's, Compatibility. What they show and change is the shortcut's file's
//! (shortcut_fields.rs).
//!
//! Laid out as XP's, each control at its place on the 341x408 page (`xp.sh probe windows`, scenes
//! `shortcut-properties*`).
//!
//! - Changes wait for OK or Apply. A target or a folder that isn't there is refused; an empty
//!   target stays what it was.
//! - After Apply, Target type and Target location stay as they were, as in XP.
//! - Compatibility is as XP shows it for its own programs, which can't have any.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::dialogs::{self, check_box};
use crate::file_properties::{button, label, line, line_of, put, value_in};
use crate::group_box::GroupBox;
use crate::hot_key::HotKeyBox;
use crate::own_icons::{self, Picked};
use crate::shortcut_fields::{self, Change, Refused, Shown};
use crate::shortcut_start::{Run, Start};
use crate::{change_icon, desktop, message_box, notifications};

pub const PROBLEM: &str = "Problem with Shortcut";

/// An edit, and the text last applied.
pub struct Field {
    pub entry: gtk::Entry,
    applied: RefCell<String>,
}

impl Field {
    pub fn new(
        on: &gtk::Fixed,
        text: &str,
        (x, y, width): (i32, i32, i32),
        caption: &gtk::Label,
    ) -> Field {
        let entry = gtk::Entry::builder()
            .text(text)
            .activates_default(true)
            .build();
        entry.set_size_request(width, 23);
        put(on, &entry, x, y);
        caption.set_mnemonic_widget(Some(&entry));
        Field {
            applied: RefCell::new(text.to_owned()),
            entry,
        }
    }

    /// Gray it, but not its caption's access key, whose line GTK hides with a grayed widget's.
    fn disable(&self) {
        self.entry.set_sensitive(false);
        for caption in self.entry.list_mnemonic_labels() {
            if let Some(caption) = caption.downcast_ref::<gtk::Label>() {
                caption.set_mnemonic_widget(gtk::Widget::NONE);
            }
        }
    }

    pub fn change(&self) -> Option<String> {
        let text = self.entry.text();
        (*self.applied.borrow() != text).then(|| text.into())
    }

    pub fn show(&self, text: &str) {
        self.applied.replace(text.to_owned());
        if self.entry.text() != text {
            self.entry.set_text(text);
        }
    }
}

/// A shortcut's icon on its page, and what Change Icon picks for it.
pub struct IconChoice {
    pub frame: gtk::Box,
    stretched: bool,
    /// Where the icon is from, and the one picked since.
    from: RefCell<Picked>,
    picked: RefCell<Option<Picked>>,
}

impl IconChoice {
    /// `stretched` has it a pixel taller, as most of XP's pages do.
    pub fn new(icon: &gio::Icon, from: &Picked, stretched: bool) -> Rc<IconChoice> {
        let frame = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        if stretched {
            frame.append(&dialogs::static_gicon(icon, true, true));
        } else {
            frame.append(&dialogs::with_arrow(&dialogs::static_gicon(
                icon, false, false,
            )));
        }
        Rc::new(IconChoice {
            frame,
            stretched,
            from: RefCell::new(from.clone()),
            picked: RefCell::default(),
        })
    }

    /// Have `button` open Change Icon, at the icon picked, or else at the one `instead` gives, or
    /// else at the shortcut's.
    pub fn connect(
        self: &Rc<Self>,
        button: &gtk::Button,
        window: &gtk::ApplicationWindow,
        instead: impl Fn() -> Option<Picked> + 'static,
        changed: impl Fn() + Clone + 'static,
    ) {
        let (weak, window) = (Rc::downgrade(self), window.downgrade());
        button.connect_clicked(move |_| {
            let Some((this, window)) = weak.upgrade().zip(window.upgrade()) else {
                return;
            };
            let first =
                (this.picked().or_else(&instead)).unwrap_or_else(|| this.from.borrow().clone());
            let (weak, changed) = (weak.clone(), changed.clone());
            change_icon::open(window.upcast_ref(), first, move |picked| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                if let Some(look) = own_icons::look(&picked, 32) {
                    while let Some(child) = this.frame.first_child() {
                        this.frame.remove(&child);
                    }
                    let look = gdk::Texture::for_pixbuf(&look);
                    this.frame.append(&if this.stretched {
                        dialogs::static_texture(&look, true)
                    } else {
                        let picture = gtk::Picture::for_paintable(&look);
                        picture.set_can_shrink(false);
                        dialogs::with_arrow(&picture)
                    });
                }
                this.picked.replace(Some(picked));
                changed();
            });
        });
    }

    pub fn picked(&self) -> Option<Picked> {
        self.picked.borrow().clone()
    }

    /// What was picked is the shortcut's now, whose icon is `from` there.
    pub fn applied(&self, from: Picked) {
        self.picked.replace(None);
        self.from.replace(from);
    }
}

pub struct ShortcutPage {
    pub page: gtk::Fixed,
    window: glib::WeakRef<gtk::ApplicationWindow>,
    file: RefCell<gio::File>,
    target: Field,
    start_in: Field,
    comment: Field,
    hot_key: Rc<HotKeyBox>,
    run: gtk::DropDown,
    /// Whether Advanced has it run with different credentials.
    run_as: Cell<bool>,
    /// How it starts, as last applied.
    start: Cell<Start>,
    icon: Rc<IconChoice>,
    found: RefCell<Option<PathBuf>>,
    /// Whether it leads to one of XP's own places.
    own: Cell<bool>,
    /// Whether the text is being set here.
    setting: Cell<bool>,
}

pub fn caption(on: &gtk::Fixed, text: &str, x: i32, y: i32) -> gtk::Label {
    let caption = label(on, text, x, y);
    caption.set_use_underline(true);
    caption
}

impl ShortcutPage {
    /// The page of a shortcut that shows as `name` with `icon`. `changed` is called at a change.
    pub fn new(
        window: &gtk::ApplicationWindow,
        file: &gio::File,
        shown: &Shown,
        (name, icon): (&str, &gio::Icon),
        changed: impl Fn() + Clone + 'static,
    ) -> Rc<ShortcutPage> {
        let page = gtk::Fixed::new();
        page.set_size_request(341, 408);
        // The older dialogs' font leaves nothing before an edit's text (file_properties.rs).
        let margin = if shown.program { 0 } else { 3 };
        let icon = IconChoice::new(icon, &shown.icon, true);
        put(&page, &icon.frame, 11, 11);
        value_in(&page, name, (74, 20, 258), margin);
        line(&page, 50);
        label(&page, "Target type:", 11, 63);
        label(&page, &shown.kind, 90, 63);
        label(&page, "Target location:", 11, 89);
        value_in(&page, &shown.location, (90, 89, 240), margin);
        let caption = |text: &str, x, y| caption(&page, text, x, y);
        let field = |text: &str, y, caption| Field::new(&page, text, (90, y, 240), &caption);
        let target = field(&shown.target, 112, caption("_Target:", 11, 115));
        if shown.fixed {
            target.disable();
        }
        line_of(&page, 143, 319);
        let start_in = field(&shown.start_in, 156, caption("_Start in:", 11, 159));
        // Only a program has a folder it starts in.
        if !shown.program {
            start_in.disable();
        }
        let hot_key = HotKeyBox::new(window, shown.start.hot_key, changed.clone());
        hot_key.entry.set_size_request(240, 23);
        put(&page, &hot_key.entry, 90, 187);
        caption("Shortcut _key:", 12, 190).set_mnemonic_widget(Some(&hot_key.entry));
        let run = gtk::DropDown::from_strings(&["Normal window", "Minimized", "Maximized"]);
        run.set_size_request(240, 21);
        notifications::without_scroll_bar(&run);
        dialogs::combo_keys(&run);
        let at = Run::ALL.iter().position(|run| *run == shown.start.run);
        run.set_selected(at.and_then(|at| at.try_into().ok()).unwrap_or(0));
        caption("_Run:", 11, 221).set_mnemonic_widget(Some(&run));
        put(&page, &run, 90, 218);
        let comment = field(&shown.comment, 247, caption("C_omment:", 11, 250));
        let find = button(&page, "_Find Target...", 48, 276, 90);
        find.set_sensitive(shown.own || shown.found.is_some());
        let change = button(&page, "_Change Icon...", 144, 276, 90);
        let advanced = button(&page, "A_dvanced...", 240, 276, 90);
        let program = shown.program;

        let this = Rc::new(ShortcutPage {
            page,
            window: window.downgrade(),
            file: RefCell::new(file.clone()),
            target,
            start_in,
            comment,
            hot_key,
            run,
            run_as: Cell::new(shown.start.run_as),
            start: Cell::new(shown.start),
            icon,
            found: RefCell::new(shown.found.clone()),
            own: Cell::new(shown.own),
            setting: Cell::new(false),
        });
        for field in [&this.target, &this.start_in, &this.comment] {
            let (this, changed) = (Rc::downgrade(&this), changed.clone());
            field.entry.connect_changed(move |_| {
                if this.upgrade().is_some_and(|this| !this.setting.get()) {
                    changed();
                }
            });
        }
        this.run.connect_selected_notify({
            let changed = changed.clone();
            move |_| changed()
        });
        advanced.connect_clicked({
            let (this, changed) = (Rc::downgrade(&this), changed.clone());
            move |_| {
                let Some((page, window)) = this
                    .upgrade()
                    .and_then(|page| Some((page.window.upgrade()?, page)))
                    .map(|(window, page)| (page, window))
                else {
                    return;
                };
                let run_as = program.then(|| page.run_as.get());
                let (this, changed) = (this.clone(), changed.clone());
                open_advanced(window.upcast_ref(), run_as, move |run_as| {
                    if let Some(page) = this.upgrade()
                        && page.run_as.replace(run_as) != run_as
                    {
                        changed();
                    }
                });
            }
        });
        let weak = Rc::downgrade(&this);
        find.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            if this.own.get() {
                // XP's Desktop folder shows its own places too, this one selected.
                ask_manager("ShowFolders", &desktop::desktop_dir());
            } else if let Some(found) = this.found() {
                ask_manager("ShowItems", &found);
            }
        });
        // XP begins at the target in the box, applied or not.
        let weak = Rc::downgrade(&this);
        let typed = move || {
            let this = weak.upgrade()?;
            let text = this.target.change()?;
            shortcut_fields::icon_led_to(&this.file.borrow(), &text)
        };
        this.icon.connect(&change, window, typed, changed);
        this
    }

    /// Give it the keyboard, as XP does when the page shows.
    pub fn focus(&self) {
        if self.target.entry.is_sensitive() {
            self.target.entry.grab_focus();
        } else {
            self.hot_key.entry.grab_focus();
        }
    }

    /// The file it opens, for General's Opens with.
    pub fn found(&self) -> Option<gio::File> {
        self.found.borrow().as_ref().map(gio::File::for_path)
    }

    /// Make the changes, and give the shortcut's file, which may be another; or say why not.
    pub fn apply(self: &Rc<Self>) -> Option<gio::File> {
        let was = self.start.get();
        let hot_key = self.hot_key.chosen();
        let run = (usize::try_from(self.run.selected()).ok())
            .and_then(|at| Run::ALL.get(at).copied())
            .unwrap_or_default();
        let run_as = self.run_as.get();
        let change = Change {
            hot_key: (hot_key != was.hot_key).then_some(hot_key),
            run: (run != was.run).then_some(run),
            run_as: (run_as != was.run_as).then_some(run_as),
            target: self.target.change(),
            start_in: self.start_in.change(),
            comment: self.comment.change(),
            icon: self.icon.picked(),
        };
        let file = self.file.borrow().clone();
        if change.is_empty() {
            return Some(file);
        }
        match shortcut_fields::save(&file, &change) {
            Ok(now) => {
                self.file.replace(now.clone());
                if let Some(shown) = shortcut_fields::read(&now) {
                    self.setting.set(true);
                    self.target.show(&shown.target);
                    self.start_in.show(&shown.start_in);
                    self.comment.show(&shown.comment);
                    self.setting.set(false);
                    self.start.set(shown.start);
                    self.icon.applied(shown.icon);
                    self.found.replace(shown.found);
                    self.own.set(shown.own);
                }
                Some(now)
            }
            Err(refused) => {
                self.refuse(&file, refused);
                None
            }
        }
    }

    fn refuse(self: &Rc<Self>, file: &gio::File, refused: Refused) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let (why, field) = match refused {
            Refused::Target(name) => (
                format!(
                    "The name '{name}' specified in the Target box is not valid. Make sure the \
                     path and file name are correct."
                ),
                &self.target,
            ),
            Refused::StartIn(name) => (
                format!(
                    "The folder '{name}' specified in the Start In box is not valid. Make sure \
                     that the folder exists and that the path is correct."
                ),
                &self.start_in,
            ),
            Refused::File(e) => return cannot_save(window.upcast_ref(), file, &e),
        };
        let entry = field.entry.downgrade();
        message_box::warning(window.upcast_ref(), PROBLEM, &why, move || {
            if let Some(entry) = entry.upgrade() {
                entry.grab_focus();
            }
        });
    }
}

/// Say why a shortcut's file can't be changed.
pub fn cannot_save(window: &gtk::Window, file: &gio::File, e: &glib::Error) {
    log!("cannot change {}: {e}", file.uri());
    let why = match e.kind::<gio::IOErrorEnum>() {
        Some(gio::IOErrorEnum::PermissionDenied | gio::IOErrorEnum::ReadOnly) => {
            "Access is denied."
        }
        _ => e.message(),
    };
    let name = file.basename().unwrap_or_default();
    let name = name.to_string_lossy();
    let why = format!("Unable to save changes to '{name}'.\n\n{why}");
    message_box::warning(window, "Shortcut", &why, || {});
}

/// Advanced Properties, laid out as XP's (`xp.sh probe windows`, scene
/// `shortcut-properties-advanced`): whether the shortcut asks as whom to run it, `run_as`, which
/// only a program's can. `chosen` gets the answer if it's OK.
fn open_advanced(owner: &gtk::Window, run_as: Option<bool>, chosen: impl Fn(bool) + 'static) {
    let window = gtk::ApplicationWindow::builder()
        .title("Advanced Properties")
        .resizable(false)
        .build();
    window.set_application(owner.application().as_ref());
    window.add_css_class("advanced-properties");
    let keyboard = message_box::by_keyboard();
    dialogs::keep_access_keys(&window, keyboard);
    dialogs::keep_focus(&window, keyboard);
    message_box::follow_input(&window);
    message_box::over(window.upcast_ref(), owner);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(378, 262);
    let icon = dialogs::static_icon("winxp-advanced-properties", true);
    put(&fixed, &icon, 11, 11);
    let choose = "Choose the advanced properties you want for this shortcut.";
    label(&fixed, choose, 54, 21);
    let credentials = gtk::CheckButton::new();
    credentials.add_css_class("protect");
    // Broken where XP wraps it in its 312px.
    let about = gtk::Label::with_mnemonic(
        "_Run with different credentials\n\n\
         This option can allow you to run this shortcut as another\n\
         user, or continue as yourself while protecting your computer\n\
         and data from unauthorized program activity.",
    );
    about.set_xalign(0.0);
    about.set_mnemonic_widget(Some(&credentials));
    credentials.set_child(Some(&about));
    credentials.set_active(run_as == Some(true));
    credentials.set_sensitive(run_as.is_some());
    credentials.set_size_request(309, -1);
    about.set_hexpand(true);
    put(&fixed, &credentials, 21, 67);
    // For 16-bit programs.
    let memory = check_box("Run in separate _memory space");
    memory.set_size_request(-1, 16);
    memory.set_active(true);
    memory.set_sensitive(false);
    put(&fixed, &memory, 21, 151);
    let ok = button(&fixed, "OK", 213, 228, 75);
    let cancel = button(&fixed, "Cancel", 294, 228, 75);
    dialogs::enter_presses(&credentials, &ok);
    ok.connect_clicked({
        let (window, credentials) = (window.downgrade(), credentials.downgrade());
        move |_| {
            if let Some(credentials) = credentials.upgrade().filter(|c| c.is_sensitive()) {
                chosen(credentials.is_active());
            }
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
    dialogs::close_on_escape(&window);
    window.connect_unmap({
        let owner = owner.downgrade();
        move |_| {
            if let Some(owner) = owner.upgrade() {
                message_box::give_keyboard(&owner);
            }
        }
    });
    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    window.present();
    if run_as.is_some() {
        credentials.grab_focus();
    } else {
        ok.grab_focus();
    }
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-advanced-properties");
    }
}

/// Have the file manager open a folder (ShowFolders), or a file's with the file selected
/// (ShowItems).
fn ask_manager(method: &'static str, file: &gio::File) {
    const MANAGER: &str = "org.freedesktop.FileManager1";
    let uri = file.uri().to_string();
    gio::bus_get(gio::BusType::Session, gio::Cancellable::NONE, move |bus| {
        let bus = match bus {
            Ok(bus) => bus,
            Err(e) => return log!("no session bus: {e}"),
        };
        bus.call(
            Some(MANAGER),
            "/org/freedesktop/FileManager1",
            MANAGER,
            method,
            Some(&(vec![uri], "").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            -1,
            gio::Cancellable::NONE,
            |shown| {
                if let Err(e) = shown {
                    log!("cannot show the target: {e}");
                }
            },
        );
    });
}

/// Compatibility's page, and what has the keyboard on it.
pub fn compatibility() -> (gtk::Fixed, gtk::Box) {
    let page = gtk::Fixed::new();
    page.set_size_request(341, 408);
    // Broken where XP wraps it in its 315px.
    let why = "Compatibility modes cannot be set on this program because it is\n\
               part of Windows XP.";
    label(&page, why, 11, 11);
    for (title, y, height) in [
        ("Compatibility mode", 67, 80),
        ("Display settings", 161, 99),
        ("Input settings", 275, 47),
    ] {
        let group = GroupBox::new(title);
        group.set_size_request(315, height);
        put(&page, &group, 11, y);
    }
    for (text, y) in [
        ("Run this program in compatibility mode for:", 93),
        ("Run in 256 colors", 185),
        ("Run in 640 x 480 screen resolution", 210),
        ("Disable visual themes", 234),
        ("Turn off advanced text services for this program", 296),
    ] {
        let check = check_box(text);
        check.set_size_request(-1, 16);
        check.set_sensitive(false);
        put(&page, &check, 27, y);
    }
    let system = gtk::DropDown::from_strings(&["Windows 95"]);
    system.set_size_request(228, 21);
    system.set_sensitive(false);
    put(&page, &system, 27, 114);
    label(&page, "Learn more about ", 11, 336);
    // There's no Help and Support Center for it to open.
    let more = gtk::Box::builder()
        .css_classes(["help-link"])
        .focusable(true)
        .build();
    more.set_cursor_from_name(Some("pointer"));
    more.set_size_request(98, 13);
    more.append(&gtk::Label::new(Some("program compatibility")));
    put(&page, &more, 97, 336);
    label(&page, ".", 195, 336);
    (page, more)
}
