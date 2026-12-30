//! XP's Extraction Wizard (zipfldr.dll), from Extract All... in a ZIP file's menu: a welcome,
//! the folder to extract to, and what was extracted. Each control is at its place and size in
//! the 435x352 client area (`xp.sh probe windows`, scenes `extract*`).
//!
//! As in XP, there's no going back once it has begun to extract. If nothing came of it, by an
//! error or by the user's answers, it stays at the folder's page, else it goes on to the last.
//! Closing it stops it; what's already extracted stays.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gdk4_wayland::prelude::*;
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::browse::{self, Location};
use crate::message_box::{self, Answer, Password};
use crate::unzip::{Failure, Step, Unzip};
use crate::{dialogs, file_ops, file_progress, luna, shortcut};

const TITLE: &str = "Extraction Wizard";
const ERROR: &str = "Compressed (zipped) Folders Error";

/// The bar's length, and its blocks: every STEP px from its left.
const BAR: i32 = 246;
const BLOCKS: i32 = 30;
const STEP: i32 = 8;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Welcome,
    Folder,
    Done,
}

struct Wizard {
    window: gtk::ApplicationWindow,
    zip: PathBuf,
    page: Cell<Page>,
    pages: [(Page, gtk::Fixed); 3],
    folder: gtk::Entry,
    browse: gtk::Button,
    /// The button, which gives way to the box and its label.
    ask_password: gtk::Button,
    password_text: [gtk::Label; 2],
    password: gtk::Entry,
    blocks: Vec<gtk::Box>,
    /// Where the files went, on the last page.
    extracted: gtk::Label,
    show: gtk::CheckButton,
    back: gtk::Button,
    next: gtk::Button,
    cancel: gtk::Button,
    busy: Cell<bool>,
    /// Whether it has begun to extract, now or before.
    begun: Cell<bool>,
    stop: gio::Cancellable,
    to: RefCell<PathBuf>,
}

/// Open the wizard for `zip`. The `desktop` gets the keyboard once it closes.
pub fn open(desktop: &gtk::Window, zip: PathBuf) {
    let window = gtk::ApplicationWindow::builder()
        .title(TITLE)
        .resizable(false)
        .build();
    window.set_application(desktop.application().as_ref());
    window.add_css_class("extraction-wizard");
    dialogs::keep_access_keys(&window, message_box::by_keyboard());
    dialogs::keep_focus(&window, message_box::by_keyboard());
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(435, 352);
    let welcome = page(&fixed);
    let folder_page = page(&fixed);
    let done = page(&fixed);

    let white = panel(&welcome, "white", (0, 0, 435, 305));
    white.append(&picture(luna::zip_wizard("side"), 164, 305));
    let heading = label(
        &welcome,
        "Welcome to the\nCompressed (zipped)\nFolders Extraction\nWizard",
        173,
        11,
    );
    heading.add_css_class("heading");
    // Broken where XP wraps it in its 203px.
    label(
        &welcome,
        "The extraction wizard helps you copy files\nfrom inside a ZIP archive.",
        173,
        114,
    );
    label(&welcome, "To continue, click Next.", 173, 257);

    header(
        &folder_page,
        "Select a Destination",
        "Files inside the ZIP archive will be extracted to the location you\nchoose.",
    );
    label(
        &folder_page,
        "Select a folder to extract files to.",
        148,
        77,
    );
    let folder = gtk::Entry::new();
    folder.set_size_request(246, 20);
    let text = label(
        &folder_page,
        "Files will be extracted to this _directory:",
        148,
        98,
    );
    text.set_use_underline(true);
    text.set_mnemonic_widget(Some(&folder));
    folder_page.put(&folder, 148.0, 116.0);
    let browse = button(&folder_page, "B_rowse...", 319, 142);
    let ask_password = button(&folder_page, "_Password...", 319, 186);
    let password = gtk::Entry::builder()
        .visibility(false)
        .visible(false)
        .build();
    password.set_size_request(245, 20);
    // XP's first line lacks its last word, "password", for which its control is too narrow.
    let password_text = [
        label(
            &folder_page,
            "If this Compressed (zipped) Folder contains any",
            148,
            183,
        ),
        label(
            &folder_page,
            "protected files, please provide the pass_word:",
            148,
            199,
        ),
    ];
    password_text[1].set_use_underline(true);
    password_text[1].set_mnemonic_widget(Some(&password));
    for line in &password_text {
        line.set_visible(false);
    }
    folder_page.put(&password, 148.0, 215.0);
    for entry in [&folder, &password] {
        entry.set_activates_default(true);
    }
    label(&folder_page, "Extracting...", 148, 245);
    let blocks = bar(&folder_page, 148, 261);

    header(
        &done,
        "Extraction Complete",
        "Files have been successfully extracted from the ZIP archive.",
    );
    label(
        &done,
        "Files have been successfully extracted to the following",
        145,
        76,
    );
    label(&done, "directory:", 145, 93);
    let extracted = label(&done, "", 143, 118);
    // As long a one as fits is shown.
    extracted.set_size_request(257, -1);
    extracted.set_max_width_chars(0);
    extracted.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label(
        &done,
        "To see your extracted files, check the box below:",
        145,
        147,
    );
    let show = gtk::CheckButton::with_mnemonic("S_how extracted files");
    show.set_size_request(200, 16);
    show.set_active(true);
    done.put(&show, 145.0, 171.0);
    label(&done, "Press finish to continue.", 145, 199);

    panel(&fixed, "etched", (0, 305, 435, 2));
    let wizard = Rc::new(Wizard {
        back: button(&fixed, "< _Back", 190, 319),
        next: button(&fixed, "_Next >", 265, 319),
        cancel: button(&fixed, "Cancel", 350, 319),
        window: window.clone(),
        page: Cell::new(Page::Welcome),
        pages: [
            (Page::Welcome, welcome),
            (Page::Folder, folder_page),
            (Page::Done, done),
        ],
        folder,
        browse,
        ask_password,
        password_text,
        password,
        blocks,
        extracted,
        show,
        busy: Cell::new(false),
        begun: Cell::new(false),
        stop: gio::Cancellable::new(),
        to: RefCell::default(),
        zip,
    });
    wizard.connect();
    dialogs::close_on_escape(&window);
    // The window holds the wizard, until it closes.
    window.connect_close_request({
        let wizard = Cell::new(Some(wizard.clone()));
        move |_| {
            if let Some(wizard) = wizard.take() {
                wizard.stop.cancel();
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

    // A folder named as it, beside it.
    let to = wizard.zip.with_extension("");
    wizard.folder.set_text(&to.to_string_lossy());
    window.set_child(Some(&fixed));
    wizard.show_page(Page::Welcome);
    window.present();
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-extraction-wizard");
    }
}

fn page(fixed: &gtk::Fixed) -> gtk::Fixed {
    let page = gtk::Fixed::new();
    page.set_size_request(435, 305);
    fixed.put(&page, 0.0, 0.0);
    page
}

/// A box drawn by the style sheet, at X, Y, WIDTH, HEIGHT.
fn panel(page: &gtk::Fixed, class: &str, (x, y, width, height): (i32, i32, i32, i32)) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    panel.add_css_class(class);
    panel.set_size_request(width, height);
    page.put(&panel, x.into(), y.into());
    panel
}

/// One of zipfldr's pictures, or what stands for it.
fn picture(bitmap: Option<gtk::gdk::Texture>, width: i32, height: i32) -> gtk::Box {
    let picture = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    picture.add_css_class("picture");
    picture.set_size_request(width, height);
    if let Some(bitmap) = bitmap {
        picture.append(&gtk::Picture::for_paintable(&bitmap));
    }
    picture
}

fn label(page: &gtk::Fixed, text: &str, x: i32, y: i32) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.0)
        .build();
    page.put(&label, x.into(), y.into());
    label
}

fn button(page: &gtk::Fixed, label: &str, x: i32, y: i32) -> gtk::Button {
    let button = gtk::Button::with_mnemonic(label);
    button.set_size_request(75, 23);
    page.put(&button, x.into(), y.into());
    button
}

/// The top of a page after the first, and the picture at its left.
fn header(page: &gtk::Fixed, title: &str, subtitle: &str) {
    panel(page, "white", (0, 0, 435, 58));
    label(page, title, 22, 10).add_css_class("title");
    label(page, subtitle, 44, 25);
    page.put(&picture(luna::zip_wizard("header"), 49, 49), 381.0, 5.0);
    panel(page, "etched", (0, 58, 435, 2));
    page.put(&picture(luna::zip_wizard("folder"), 117, 224), 11.0, 69.0);
}

/// The progress bar, and its blocks.
fn bar(page: &gtk::Fixed, x: i32, y: i32) -> Vec<gtk::Box> {
    panel(page, "track", (x, y, BAR, 15));
    (0..BLOCKS)
        .map(|i| {
            let left = 4 + i * STEP;
            // The last is cut short.
            let width = (BAR - 4 - left).min(6);
            let block = panel(page, "block", (x + left, y + 3, width, 9));
            block.set_visible(false);
            block
        })
        .collect()
}

impl Wizard {
    fn connect(self: &Rc<Self>) {
        // The window's handlers don't hold the wizard: the window does.
        let on = |run: fn(&Rc<Wizard>)| {
            let wizard = Rc::downgrade(self);
            move |_: &gtk::Button| {
                if let Some(wizard) = wizard.upgrade() {
                    run(&wizard);
                }
            }
        };
        self.back
            .connect_clicked(on(|w| w.show_page(Page::Welcome)));
        self.next.connect_clicked(on(Wizard::go_on));
        self.cancel.connect_clicked(on(|w| w.window.close()));
        self.browse.connect_clicked(on(Wizard::browse));
        self.ask_password.connect_clicked(on(|w| {
            w.ask_password.set_visible(false);
            for line in &w.password_text {
                line.set_visible(true);
            }
            w.password.set_visible(true);
            w.password.grab_focus();
        }));
    }

    fn show_page(&self, page: Page) {
        self.page.set(page);
        for (of, fixed) in &self.pages {
            fixed.set_visible(*of == page);
        }
        self.next.set_label(if page == Page::Done {
            "Finish"
        } else {
            "_Next >"
        });
        self.update_buttons();
        self.window.set_default_widget(Some(&self.next));
        match page {
            Page::Welcome => {
                self.next.grab_focus();
            }
            Page::Folder => self.select(),
            Page::Done => {
                self.show.grab_focus();
            }
        }
    }

    fn select(&self) {
        self.folder.grab_focus();
        self.folder.select_region(0, -1);
    }

    /// While it's extracting, only Cancel does anything, though Next looks as if it did.
    fn update_buttons(&self) {
        let idle = !self.busy.get();
        self.back
            .set_sensitive(self.page.get() == Page::Folder && !self.begun.get());
        let used: [&gtk::Widget; 4] = [
            self.folder.upcast_ref(),
            self.browse.upcast_ref(),
            self.ask_password.upcast_ref(),
            self.password.upcast_ref(),
        ];
        for widget in used {
            widget.set_sensitive(idle);
        }
    }

    fn go_on(self: &Rc<Self>) {
        match self.page.get() {
            Page::Welcome => self.show_page(Page::Folder),
            Page::Folder if self.busy.get() => {}
            Page::Folder => {
                let this = self.clone();
                glib::spawn_future_local(async move { this.run().await });
            }
            Page::Done => {
                if self.show.is_active() {
                    crate::launch_uri(&gio::File::for_path(&*self.to.borrow()).uri());
                }
                self.window.close();
            }
        }
    }

    async fn run(self: &Rc<Self>) {
        self.begun.set(true);
        self.busy.set(true);
        self.update_buttons();
        let done = self.extract().await;
        self.busy.set(false);
        if self.stop.is_cancelled() {
            return;
        }
        self.fill(0, 1);
        if done {
            let to = self.to.borrow().to_string_lossy().into_owned();
            self.extracted.set_text(&to);
            self.show_page(Page::Done);
        } else {
            self.update_buttons();
            self.folder.grab_focus_without_selecting();
        }
    }

    /// Whether anything was extracted.
    async fn extract(&self) -> bool {
        let Some(to) = self.make_folder().await else {
            return false;
        };
        self.to.replace(to.clone());
        let zip = self.zip.clone();
        let unzip = gio::spawn_blocking(move || Unzip::open(&zip, &to)).await;
        let Ok(Some(mut unzip)) = unzip else {
            self.tell(ERROR, "No files to extract.", "dialog-information")
                .await;
            return false;
        };
        unzip.password = self.password.text().into();
        let (mut any, mut all) = (false, false);
        let count = unzip.len();
        let mut i = 0;
        // Of the file it's at: whether to replace one, and whether a password was typed for it.
        let (mut replace, mut typed) = (false, false);
        while i < count {
            let (stop, may) = (self.stop.clone(), replace || all);
            let taken = gio::spawn_blocking(move || {
                let step = unzip.step(i, may, &stop);
                (unzip, step)
            });
            let Ok((back, step)) = taken.await else {
                return any;
            };
            unzip = back;
            if self.stop.is_cancelled() {
                return any;
            }
            // Again, or on to the next.
            let again = match step {
                Step::Written => {
                    any = true;
                    // XP's Next doesn't show as the default from here on.
                    self.window.set_default_widget(None::<&gtk::Widget>);
                    false
                }
                Step::LeftOut => false,
                Step::There(name) => {
                    match message_box::ask_extract_replace(self.window.upcast_ref(), &name).await {
                        Answer::Yes => replace = true,
                        Answer::YesToAll => all = true,
                        Answer::No => {}
                        Answer::Cancel => break,
                    }
                    replace || all
                }
                Step::Locked(name) => {
                    if typed {
                        let why = "The password that you typed is not correct.  Try typing it \
                                   again.";
                        self.tell(ERROR, why, "dialog-warning").await;
                    }
                    match message_box::ask_password(self.window.upcast_ref(), &name).await {
                        Password::Given(password) => {
                            unzip.password = password;
                            typed = true;
                            true
                        }
                        Password::Skip => false,
                        Password::Cancel => break,
                    }
                }
                Step::Failed(failure) => {
                    self.tell(ERROR, failure.message(), "dialog-warning").await;
                    if failure == Failure::NoSpace {
                        break;
                    }
                    false
                }
                Step::Cancelled => break,
            };
            if !again {
                (replace, typed) = (false, false);
                i += 1;
                self.fill(i, count);
            }
        }
        let _ = gio::spawn_blocking(move || unzip.finish()).await;
        any
    }

    /// The folder that's typed, made if it isn't there.
    async fn make_folder(&self) -> Option<PathBuf> {
        let text = self.folder.text();
        let path = shortcut::from_home(text.trim());
        if !path.is_absolute() {
            let why = "Compressed (zipped) Folders was unable to create the specified directory.  \
                       Ensure that\nthe directory does not already exist, and that the path \
                       entered is valid. ";
            self.tell(ERROR, why, "dialog-warning").await;
            return None;
        }
        if path.is_dir() {
            return Some(path);
        }
        let file = gio::File::for_path(&path);
        let made = file.make_directory_with_parents(gio::Cancellable::NONE);
        if let Err(e) = made {
            let why = format!(
                "Unable to create the folder '{}'\n\n{}",
                name_of(&path),
                file_ops::why(&e)
            );
            self.tell("", &why, "dialog-warning").await;
            return None;
        }
        Some(path)
    }

    async fn tell(&self, title: &str, text: &str, icon: &'static str) {
        message_box::told(self.window.upcast_ref(), title, text, icon).await;
    }

    fn fill(&self, done: usize, of: usize) {
        let lit = file_progress::blocks(BAR as u64, done as u64, of as u64);
        for (i, block) in self.blocks.iter().enumerate() {
            block.set_visible((i as u64) < lit);
        }
    }

    fn browse(self: &Rc<Self>) {
        let this = self.clone();
        browse::open(
            self.window.upcast_ref(),
            &browse::DESTINATION,
            Location::Documents,
            move |path| {
                this.folder.set_text(&path.to_string_lossy());
                this.select();
            },
        );
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
