//! XP's Create Shortcut wizard (appwiz.cpl's NewLinkHere), from the desktop menu's New: a page
//! for the location, then one for the name, whose title the window takes. Each control is at its
//! place and size in the 441x297 client area (`xp.sh probe windows`, scenes `shortcut-wizard*`).
//!
//! As in XP, the desktop shows a "New Shortcut" from the start, an empty file, which the shortcut
//! takes the place of; Cancel deletes it. The wizard holds up nothing else, and several can be
//! open. shortcut.rs knows what a location is and how its shortcut is made.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gdk4_wayland::prelude::*;
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::shortcut::{self, Source, Taken};
use crate::{dialogs, luna, message_box};

const LOCATION_TITLE: &str = "Create Shortcut";
const NAME_TITLE: &str = "Select a Title for the Program";

/// What Windows has no file names with.
const REFUSED: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
/// The longest name a file can have, less a desktop entry's extension.
const LONGEST: usize = 255 - ".desktop".len();

struct Wizard {
    window: gtk::ApplicationWindow,
    pages: [gtk::Fixed; 2],
    location: gtk::Entry,
    name: gtk::Entry,
    back: gtk::Button,
    next: gtk::Button,
    cancel: gtk::Button,
    /// Whether it's at the second page, the name's.
    naming: Cell<bool>,
    source: RefCell<Option<Source>>,
    placeholder: gio::File,
}

/// Open the wizard for the shortcut that takes the place of `placeholder`, in its folder. `made`
/// gets its file's name. The `desktop` gets the keyboard once it closes, whatever else is open.
pub fn open(desktop: &gtk::Window, placeholder: gio::File, made: impl Fn(&str) + 'static) {
    let window = gtk::ApplicationWindow::builder().resizable(false).build();
    window.set_application(desktop.application().as_ref());
    window.add_css_class("shortcut-wizard");
    dialogs::keep_access_keys(&window, message_box::by_keyboard());
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(441, 297);
    let pages = [gtk::Fixed::new(), gtk::Fixed::new()];
    let picture = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    picture.add_css_class("picture");
    picture.set_size_request(132, 250);
    if let Some(bitmap) = luna::shortcut_wizard() {
        picture.append(&gtk::Picture::for_paintable(&bitmap));
    }
    fixed.put(&picture, 0.0, 0.0);
    for page in &pages {
        page.set_size_request(441, 250);
        fixed.put(page, 0.0, 0.0);
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("etched");
    line.set_size_request(441, 2);
    fixed.put(&line, 0.0, 250.0);

    let [first, second] = &pages;
    // Broken where XP wraps it in its 281px.
    text(
        first,
        "This wizard helps you to create shortcuts to local or\n\
         network programs, files, folders, computers, or Internet\n\
         addresses.",
        11.0,
    );
    let location = entry(first, "_Type the location of the item:", 60.0, 76.0, 200);
    let browse = button(first, "B_rowse...", 356.0, 76.0);
    text(first, "Click Next to continue.", 125.0);
    let name = entry(second, "_Type a name for this shortcut:", 11.0, 28.0, 281);
    text(second, "Click Finish to create the shortcut.", 78.0);

    let wizard = Rc::new(Wizard {
        back: button(&fixed, "< _Back", 196.0, 264.0),
        next: button(&fixed, "_Next >", 271.0, 264.0),
        cancel: button(&fixed, "Cancel", 356.0, 264.0),
        window: window.clone(),
        pages,
        location,
        name,
        naming: Cell::new(false),
        source: RefCell::default(),
        placeholder,
    });
    // The window's handlers hold the wizard, until it closes.
    let on = |run: fn(&Rc<Wizard>)| {
        let wizard = Rc::downgrade(&wizard);
        move || {
            if let Some(wizard) = wizard.upgrade() {
                run(&wizard);
            }
        }
    };
    let changed = on(|w| w.update_buttons());
    wizard.location.connect_changed({
        let changed = changed.clone();
        move |_| changed()
    });
    wizard.name.connect_changed(move |_| changed());
    let clicked = on(|w| w.show_page(false));
    wizard.back.connect_clicked(move |_| clicked());
    let clicked = on(|w| w.window.close());
    wizard.cancel.connect_clicked(move |_| clicked());
    let clicked = on(Wizard::browse);
    browse.connect_clicked(move |_| clicked());
    let made = Rc::new(made);
    wizard.next.connect_clicked({
        let wizard = Rc::downgrade(&wizard);
        move |_| match wizard.upgrade() {
            Some(wizard) if wizard.naming.get() => wizard.finish(made.clone()),
            Some(wizard) => wizard.locate(),
            None => {}
        }
    });
    dialogs::close_on_escape(&window);
    window.connect_close_request({
        let wizard = wizard.clone();
        move |_| {
            // Gone already once there's a shortcut.
            if let Err(e) = wizard.placeholder.delete(gio::Cancellable::NONE)
                && !e.matches(gio::IOErrorEnum::NotFound)
            {
                log!("cannot delete {}: {e}", wizard.placeholder.uri());
            }
            glib::Propagation::Proceed
        }
    });

    window.connect_unmap({
        let desktop = desktop.downgrade();
        move |_| {
            if let Some(desktop) = desktop.upgrade() {
                message_box::give_keyboard(&desktop);
            }
        }
    });

    window.set_child(Some(&fixed));
    wizard.show_page(false);
    window.present();
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-shortcut-wizard");
    }
}

/// Text at a page's margin.
fn text(page: &gtk::Fixed, text: &str, y: f64) {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .build();
    page.put(&label, 150.0, y);
}

/// An entry at a page's margin, and its label above.
fn entry(page: &gtk::Fixed, label: &str, label_y: f64, y: f64, width: i32) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_size_request(width, 23);
    entry.set_activates_default(true);
    let label = gtk::Label::with_mnemonic(label);
    label.set_mnemonic_widget(Some(&entry));
    page.put(&label, 150.0, label_y);
    page.put(&entry, 150.0, y);
    entry
}

fn button(fixed: &gtk::Fixed, label: &str, x: f64, y: f64) -> gtk::Button {
    let button = gtk::Button::with_mnemonic(label);
    button.set_size_request(75, 23);
    fixed.put(&button, x, y);
    button
}

impl Wizard {
    /// Go to the name's page, or back to the location's, its text selected.
    fn show_page(&self, naming: bool) {
        self.naming.set(naming);
        self.window
            .set_title(Some(if naming { NAME_TITLE } else { LOCATION_TITLE }));
        for (page, shown) in self.pages.iter().zip([!naming, naming]) {
            page.set_visible(shown);
        }
        self.update_buttons();
        self.select();
    }

    fn entry(&self) -> &gtk::Entry {
        if self.naming.get() {
            &self.name
        } else {
            &self.location
        }
    }

    fn select(&self) {
        self.entry().grab_focus();
        self.entry().select_region(0, -1);
    }

    /// Without a location or a name there's no going on: Enter cancels then, or goes back. Finish
    /// is Next's button, and shows only where it can be pressed.
    fn update_buttons(&self) {
        let (naming, filled) = (self.naming.get(), !self.entry().text().is_empty());
        self.next.set_label(if naming && filled {
            "Finish"
        } else {
            "_Next >"
        });
        self.back.set_sensitive(naming);
        self.next.set_sensitive(filled);
        self.window.set_default_widget(Some(match (naming, filled) {
            (_, true) => &self.next,
            (true, false) => &self.back,
            (false, false) => &self.cancel,
        }));
    }

    fn folder(&self) -> gio::File {
        self.placeholder.parent().expect("a file in a folder")
    }

    /// On to the name's page, if the location is one.
    fn locate(self: &Rc<Self>) {
        let text = self.location.text();
        // XP drops blanks around it, and does no more when there's nothing else.
        if text.trim().is_empty() {
            self.location.set_text("");
            return;
        }
        match shortcut::locate(&text) {
            Ok((source, name)) => {
                self.source.replace(Some(source));
                self.name
                    .set_text(&shortcut::offered_name(&self.folder(), &name));
                self.show_page(true);
            }
            Err(missing) => self.warn(&format!("The file {missing} cannot be found.")),
        }
    }

    /// Make the shortcut, if its name is one, and close.
    fn finish(self: &Rc<Self>, made: Rc<impl Fn(&str) + 'static>) {
        let name = self.name.text();
        // A dot at its start would hide the file.
        if name.contains(REFUSED) || name.starts_with('.') || name.len() > LONGEST {
            let why = "The shortcut name you entered either contained characters that are invalid \
                       for file names or was too long.";
            let this = self.clone();
            message_box::warning(self.window.upcast_ref(), NAME_TITLE, why, move || {
                let left = name.replace(REFUSED, "");
                this.name.set_text(left.trim_start_matches('.'));
                this.select();
            });
            return;
        }
        match shortcut::taken(&self.folder(), &name, &self.placeholder) {
            Taken::No => self.make(&name, &*made),
            Taken::Shortcut => {
                let question = format!(
                    "A shortcut named {name} already exists in this folder. Do you want to \
                     replace it?"
                );
                let this = self.clone();
                message_box::ask_despite(
                    self.window.upcast_ref(),
                    NAME_TITLE,
                    &question,
                    move |yes| {
                        if yes {
                            this.make(&name, &*made);
                        } else {
                            this.select();
                        }
                    },
                );
            }
            Taken::File => self.warn(
                "A file with the name you specified already exists. Specify a different file name.",
            ),
        }
    }

    fn make(self: &Rc<Self>, name: &str, made: &impl Fn(&str)) {
        let source = self.source.borrow();
        let source = source.as_ref().expect("located on the first page");
        match shortcut::create_as(source, &self.folder(), name, &self.placeholder) {
            Ok(key) => {
                made(&key);
                self.window.close();
            }
            Err(e) => {
                log!("cannot make a shortcut in {}: {e}", self.folder().uri());
                self.warn("Unable to create shortcut.");
            }
        }
    }

    /// Say what's wrong, then select what was typed.
    fn warn(self: &Rc<Self>, why: &str) {
        let title = self.window.title().unwrap_or_default();
        let this = self.clone();
        message_box::warning(self.window.upcast_ref(), &title, why, move || this.select());
    }

    /// GTK's dialog, until there's XP's Browse For Folder.
    fn browse(self: &Rc<Self>) {
        let dialog = gtk::FileDialog::builder()
            .title("Browse For Folder")
            .accept_label("OK")
            .build();
        let this = self.clone();
        dialog.open(Some(&self.window), gio::Cancellable::NONE, move |file| {
            if let Some(path) = file.ok().and_then(|file| file.path()) {
                this.location.set_text(&path.to_string_lossy());
                this.select();
            }
        });
    }
}
