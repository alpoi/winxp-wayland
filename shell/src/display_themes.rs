//! Display Properties' Themes tab: the themes (themes.rs), and a sample of what's chosen on it and
//! the other tabs.
//!
//! Laid out as XP's (`xp.sh probe windows`, scenes `display-themes*`), and does as it was seen to:
//!
//! - The list has My Documents' themes, My Current Theme, Windows XP, and the two that do
//!   something else, after which the theme chosen before is again. Those saved or browsed to go
//!   last but one, until the dialog's opened again.
//! - Changing the background, Desktop Items or Effects puts a theme on top that's called after the
//!   one that was set as the dialog opened, "(Modified)", or "Modified Theme" after one that was
//!   picked since. It goes once another is picked. The screen saver doesn't count.
//! - My Current Theme is written as the dialog opens, if what's set is a modified one.
//! - Save As doesn't make the theme the one that's set: Apply does, if there's anything to.
//! - Delete doesn't ask. It picks the first theme, and then is disabled until another is picked.
//! - A file that's no theme isn't picked: one from Browse... is asked for again.
//! - A theme picked has a window with a narrower frame in the sample than what's set has.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gio, glib};

use crate::background::{self, Background};
use crate::color_button::{DARK, LIGHT, SHADOW, edge};
use crate::display_appearance::{Frame, window};
use crate::display_properties::{button, label};
use crate::open_dialog::{self, Kind};
use crate::own_icons;
use crate::themes::{self, Pictures, SUFFIX, Set, Theme};
use crate::{browse, dialogs, message_box, notifications};

/// The sample, its edge 3px wide, and in that its window and the Recycle Bin.
const SAMPLE: (i32, i32) = (353, 225);
const EDGE: i32 = 3;
const WINDOW: (i32, i32, i32, i32) = (30, 32, 217, 127);
const BIN: (i32, i32) = (295, 179);
/// More themes online...'s, from XP's registry.
const ONLINE: &str = "http://go.microsoft.com/fwlink/?LinkId=488";
/// What errors are titled.
const LOADING: &str = "Error Loading Theme";
const KINDS: &[(&str, Kind)] = &[("Theme Files", Kind::Suffixes(&[SUFFIX]))];

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    /// What's been changed in a theme, by what it's called.
    Modified(String),
    File(PathBuf),
    WindowsXp,
    Online,
    Browse,
}

impl Entry {
    fn name(&self) -> String {
        match self {
            Entry::Modified(name) => name.clone(),
            Entry::File(path) => themes::name(path),
            Entry::WindowsXp => "Windows XP".to_owned(),
            Entry::Online => "More themes online...".to_owned(),
            Entry::Browse => "Browse...".to_owned(),
        }
    }

    fn of(file: Option<&PathBuf>) -> Self {
        file.map_or(Entry::WindowsXp, |path| Entry::File(path.clone()))
    }
}

/// What the dialog does for it.
pub struct Calls {
    /// Show a theme that was picked on the other tabs, for Apply to set.
    pub picked: Box<dyn Fn(Theme)>,
    /// What's chosen on them, for Save As.
    pub chosen: Box<dyn Fn() -> Option<Theme>>,
}

pub struct ThemesTab {
    pub list: gtk::DropDown,
    delete: gtk::Button,
    sample: gtk::DrawingArea,
    entries: RefCell<Vec<Entry>>,
    /// The entry chosen, and the theme it is or was made from.
    at: Cell<usize>,
    set: RefCell<Set>,
    /// Whether that was picked since the dialog opened.
    picked: Cell<bool>,
    /// Whether the list is being changed, not picked from.
    setting: Cell<bool>,
    background: RefCell<(Background, Option<Pixbuf>)>,
    bin: RefCell<Option<Pixbuf>>,
    calls: RefCell<Option<Calls>>,
}

impl ThemesTab {
    /// Lay the tab out on its page.
    pub fn new(page: &gtk::Fixed) -> Rc<Self> {
        let put = |text: &str, y: i32| {
            page.put(&gtk::Label::new(Some(text)), 11.0, y.into());
        };
        put(
            "A theme is a background plus a set of sounds, icons, and other elements\n\
             to help you personalize your computer with one click.",
            8,
        );
        let list = gtk::DropDown::from_strings(&[]);
        list.set_size_request(192, 21);
        notifications::without_scroll_bar(&list);
        dialogs::combo_keys(&list);
        label(page, "_Theme:", 11, 50, &list);
        // In a box whose middle is level with the buttons': GTK moves the focus by those, and the
        // list comes before them.
        list.set_valign(gtk::Align::End);
        let level = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        level.set_size_request(-1, 25);
        level.append(&list);
        page.put(&level, 11.0, 64.0);
        let save = button(page, "_Save As...", 210, 65, 75);
        let delete = button(page, "_Delete", 291, 65, 75);
        put("Sample:", 99);
        let sample = gtk::DrawingArea::builder()
            .content_width(SAMPLE.0)
            .content_height(SAMPLE.1)
            .build();
        page.put(&sample, 13.0, 116.0);

        let set = Set::kept();
        if set.modified.is_some() {
            write(&themes::current_file(), &set_now());
        }
        let current = themes::current_file();
        let mut entries: Vec<Entry> = themes::saved().into_iter().map(Entry::File).collect();
        if current.is_file() {
            entries.push(Entry::File(current));
        }
        entries.extend([Entry::WindowsXp, Entry::Online, Entry::Browse]);
        // One that's set may be from elsewhere, or gone.
        let of = Entry::of(set.file.as_ref());
        if !entries.contains(&of) {
            entries.insert(0, of.clone());
        }
        if let Some(name) = &set.modified {
            entries.insert(0, Entry::Modified(name.clone()));
        }
        let at = match set.modified {
            Some(_) => 0,
            None => entries.iter().position(|e| *e == of).unwrap_or(0),
        };
        let tab = Rc::new(Self {
            list,
            delete,
            sample,
            entries: RefCell::new(entries),
            at: Cell::new(at),
            set: RefCell::new(set),
            picked: Cell::new(false),
            setting: Cell::new(false),
            background: RefCell::new((Background::kept(), None)),
            bin: RefCell::new(bin(&own_icons::pictures())),
            calls: RefCell::default(),
        });
        tab.fill();
        tab.delete.set_sensitive(tab.can_delete());

        let weak = Rc::downgrade(&tab);
        tab.sample.set_draw_func(move |area, cr, _, _| {
            if let Some(tab) = weak.upgrade()
                && let Err(e) = tab.draw(area, cr)
            {
                log!("cannot draw the theme's sample: {e}");
            }
        });
        let weak = Rc::downgrade(&tab);
        tab.list.connect_selected_notify(move |list| {
            if weak.upgrade().is_none_or(|tab| tab.setting.get()) {
                return;
            }
            // Once GTK is done with the selection: it crashes if the list changes under it.
            let (weak, list) = (weak.clone(), list.clone());
            glib::idle_add_local_once(move || {
                if let Some(tab) = weak.upgrade() {
                    tab.pick(list.selected() as usize);
                }
            });
        });
        let weak = Rc::downgrade(&tab);
        save.connect_clicked(move |_| {
            if let Some(tab) = weak.upgrade() {
                tab.save_as();
            }
        });
        let weak = Rc::downgrade(&tab);
        tab.delete.connect_clicked(move |_| {
            if let Some(tab) = weak.upgrade() {
                tab.delete();
            }
        });
        tab
    }

    pub fn connect(&self, calls: Calls) {
        self.calls.replace(Some(calls));
    }

    /// Show a background in the sample.
    pub fn show(&self, background: Background, picture: Option<Pixbuf>) {
        self.background.replace((background, picture));
        self.sample.queue_draw();
    }

    /// Show the Recycle Bin's picture in the sample.
    pub fn show_pictures(&self, pictures: &Pictures) {
        self.bin.replace(bin(pictures));
        self.sample.queue_draw();
    }

    /// Something a theme counts was changed on another tab.
    pub fn modified(&self) {
        if self.set.borrow().modified.is_some() {
            return;
        }
        let name = if self.picked.get() {
            "Modified Theme".to_owned()
        } else {
            let name = Entry::of(self.set.borrow().file.as_ref()).name();
            format!("{name} (Modified)")
        };
        self.set.borrow_mut().modified = Some(name.clone());
        self.entries.borrow_mut().insert(0, Entry::Modified(name));
        self.at.set(0);
        self.fill();
        self.delete.set_sensitive(false);
    }

    /// Keep which theme is set.
    pub fn apply(&self) {
        self.set.borrow().keep();
    }

    /// Put the entries in the list, with the one chosen.
    fn fill(&self) {
        let names: Vec<String> = self.entries.borrow().iter().map(Entry::name).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.setting.set(true);
        self.list.set_model(Some(&gtk::StringList::new(&names)));
        self.list.set_selected(self.at.get() as u32);
        self.setting.set(false);
    }

    fn can_delete(&self) -> bool {
        matches!(
            self.entries.borrow().get(self.at.get()),
            Some(Entry::File(_))
        )
    }

    fn window(&self) -> Option<gtk::Window> {
        self.list.root().and_downcast()
    }

    /// Have the theme chosen from now on, and none modified.
    fn choose(&self, entry: &Entry) {
        let file = match entry {
            Entry::File(path) => Some(path.clone()),
            _ => None,
        };
        self.set.replace(Set {
            file,
            modified: None,
        });
        self.picked.set(true);
        let mut entries = self.entries.borrow_mut();
        entries.retain(|e| !matches!(e, Entry::Modified(_)));
        let at = entries.iter().position(|e| e == entry);
        let at = at.unwrap_or_else(|| {
            let last = entries.len() - 1;
            entries.insert(last, entry.clone());
            last
        });
        drop(entries);
        self.at.set(at);
        self.fill();
        self.delete.set_sensitive(self.can_delete());
    }

    /// An entry was picked from the list.
    fn pick(self: &Rc<Self>, at: usize) {
        let Some(entry) = self.entries.borrow().get(at).cloned() else {
            return;
        };
        match &entry {
            Entry::Modified(_) => {}
            Entry::File(_) | Entry::WindowsXp if at == self.at.get() => {}
            Entry::File(path) => self.load_listed(path, &entry),
            Entry::WindowsXp => self.take(Theme::windows_xp(), &entry),
            Entry::Online => {
                self.pick_again();
                // Without a browser, GIO asks the site itself what it is, which may take long.
                glib::spawn_future_local(async {
                    let context = None::<&gio::AppLaunchContext>;
                    let opened = gio::AppInfo::launch_default_for_uri_future(ONLINE, context);
                    if let Err(e) = opened.await {
                        log!("cannot open {ONLINE}: {e}");
                    }
                });
            }
            Entry::Browse => {
                self.pick_again();
                self.browse();
            }
        }
    }

    /// Have the list show the entry chosen before, after one that isn't a theme.
    fn pick_again(&self) {
        self.setting.set(true);
        self.list.set_selected(self.at.get() as u32);
        self.setting.set(false);
    }

    fn take(&self, theme: Theme, entry: &Entry) {
        self.choose(entry);
        self.show_pictures(&theme.pictures);
        if let Some(calls) = &*self.calls.borrow() {
            (calls.picked)(theme);
        }
    }

    fn load_listed(&self, path: &Path, entry: &Entry) {
        if let Some(theme) = Theme::read(path) {
            self.take(theme, entry);
            return;
        }
        self.pick_again();
        let text = format!(
            "The theme could not load because one of the needed theme files could not be found.  \
             This can happen with themes that are not installed or authored correctly.  You should \
             verify that the wallpaper, screensaver, icons, sounds, and other files are in the \
             correct location.\n\nTheme: {}",
            path.display()
        );
        self.error(LOADING, &text, || {});
    }

    fn load_browsed(self: &Rc<Self>, path: &Path) {
        if let Some(theme) = Theme::read(path) {
            self.take(theme, &Entry::File(path.to_owned()));
            return;
        }
        let text = format!("The file \"{}\" is not a valid theme.", path.display());
        let weak = Rc::downgrade(self);
        self.error(LOADING, &text, move || {
            if let Some(tab) = weak.upgrade() {
                tab.browse();
            }
        });
    }

    fn error(&self, title: &str, text: &str, closed: impl FnOnce() + 'static) {
        message_box::error(self.window().as_ref(), title, text, closed);
    }

    fn browse(self: &Rc<Self>) {
        let Some(window) = self.window() else {
            return;
        };
        let purpose = open_dialog::Purpose {
            title: "Open Theme",
            kinds: KINDS,
            folder: documents(),
            name: "*.Theme".to_owned(),
            from: "display",
            save: false,
        };
        let weak = Rc::downgrade(self);
        open_dialog::open(&window, purpose, move |path| {
            if let Some(tab) = weak.upgrade() {
                tab.load_browsed(path);
            }
        });
    }

    fn save_as(self: &Rc<Self>) {
        let Some(window) = self.window() else {
            return;
        };
        let purpose = open_dialog::Purpose {
            title: "Save As",
            kinds: KINDS,
            folder: documents(),
            name: "My Favorite Theme".to_owned(),
            from: "display",
            save: true,
        };
        let weak = Rc::downgrade(self);
        open_dialog::open(&window, purpose, move |path| {
            let Some(tab) = weak.upgrade() else {
                return;
            };
            let theme = tab
                .calls
                .borrow()
                .as_ref()
                .and_then(|calls| (calls.chosen)());
            if theme.is_some_and(|theme| write(path, &theme)) {
                tab.choose(&Entry::File(path.to_owned()));
            }
            tab.list.grab_focus();
        });
    }

    fn delete(&self) {
        let Some(entry) = self.entries.borrow().get(self.at.get()).cloned() else {
            return;
        };
        let Entry::File(path) = &entry else {
            return;
        };
        if let Err(e) = themes::delete(path)
            && path.exists()
        {
            log!("cannot delete {}: {e}", path.display());
            let why = if e.matches(gio::IOErrorEnum::PermissionDenied) {
                "Access is denied."
            } else {
                e.message()
            };
            let text = format!(
                "An error occurred deleting the theme.  {why}\n\nTheme: {}",
                entry.name()
            );
            self.error("Error Deleting Theme", &text, || {});
            return;
        }
        self.entries.borrow_mut().retain(|e| *e != entry);
        let first = self.entries.borrow()[0].clone();
        match &first {
            Entry::File(path) => self.load_listed(path, &first),
            _ => self.take(Theme::windows_xp(), &first),
        }
        // First, as GTK moves the focus on from a button that's disabled.
        self.list.grab_focus();
        self.delete.set_sensitive(false);
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &cairo::Context) -> Result<(), cairo::Error> {
        let (w, h) = SAMPLE;
        edge(cr, (1, 1, w - 2, h - 2), SHADOW, browse::WHITE);
        edge(cr, (2, 2, w - 4, h - 4), DARK, LIGHT);
        cr.rectangle(
            EDGE.into(),
            EDGE.into(),
            (w - 2 * EDGE).into(),
            (h - 2 * EDGE).into(),
        );
        cr.clip();
        cr.translate(EDGE.into(), EDGE.into());
        let (background, picture) = &*self.background.borrow();
        let screen = background::screen(area).unwrap_or((800, 600));
        let size = (w - 2 * EDGE, h - 2 * EDGE);
        cr.set_source_surface(
            background.preview(picture.as_ref(), size, screen)?,
            0.0,
            0.0,
        )?;
        cr.paint()?;
        let border = if self.picked.get() { 3 } else { 4 };
        window(area, cr, &Frame::new(WINDOW, border, "active"))?;
        if let Some(bin) = &*self.bin.borrow() {
            cr.set_source_pixbuf(bin, BIN.0.into(), BIN.1.into());
            cr.paint()?;
        }
        Ok(())
    }
}

/// What's set now.
fn set_now() -> Theme {
    Theme {
        background: Background::kept(),
        saver: crate::screen_saver::ScreenSaver::kept().saver,
        pictures: own_icons::pictures(),
    }
}

fn documents() -> PathBuf {
    let documents = crate::desktop::documents_dir();
    documents.path().unwrap_or_else(glib::home_dir)
}

/// Write a theme's file; whether it could be.
fn write(path: &Path, theme: &Theme) -> bool {
    theme
        .write(path)
        .inspect_err(|e| log!("cannot write {}: {e}", path.display()))
        .is_ok()
}

/// The sample's Recycle Bin, a full one.
fn bin(pictures: &Pictures) -> Option<Pixbuf> {
    let name = "user-trash-full";
    let picked = pictures.iter().find(|(n, _)| *n == name);
    own_icons::preview(name, picked.and_then(|(_, picked)| picked.as_ref()), 32)
}
