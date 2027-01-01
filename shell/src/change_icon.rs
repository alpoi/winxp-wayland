//! XP's Change Icon (shell32's PickIconDlg), which Desktop Items and a shortcut's Properties open:
//! a file, and a picture to pick of those in it.
//!
//! Laid out as XP's, each control at its place in the 290x325 client area (`xp.sh probe windows`,
//! scenes `change-icon*`). The list is a list box of columns of four, drawn here, and does as it
//! was seen to in XP:
//!
//! - A new file is read once the list gets the focus, or by OK or Enter, which then does no more.
//!   The one it opened with has its icon selected, any other its first.
//! - A file that's missing, and the first without icons, bring back shell32's; later ones without
//!   leave the list empty. So does a folder, silently.
//! - Editing the file's path leaves none selected.
//! - Typing a letter goes to the first icon.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};

use crate::browse::{COMMAND, HIGHLIGHT, WHITE, set_color};
use crate::desktop_icon::ICON_SIZE;
use crate::open_dialog::{self, Kind};
use crate::own_icons::{self, Picked};
use crate::{dialogs, icon_file, message_box};

const TITLE: &str = "Change Icon";
/// The list's inside, above its scroll bar, and an icon's place in it.
const VIEW: (i32, i32) = (264, 178);
const CELL: (i32, i32) = (36, 44);
/// Where the icon is in its place.
const ICON: (i32, i32) = (2, 6);
/// How many icons a column has, and how many whole columns show.
const ROWS: usize = 4;
const COLUMNS: usize = 7;

thread_local! {
    /// The open dialog, for `tree_items`.
    static OPEN: RefCell<Weak<ChangeIcon>> = RefCell::default();
}

struct ChangeIcon {
    window: gtk::ApplicationWindow,
    entry: gtk::Entry,
    area: gtk::DrawingArea,
    across: gtk::Adjustment,
    bar: gtk::Scrollbar,
    /// What it opened with.
    first: Picked,
    icons: RefCell<Vec<Option<Pixbuf>>>,
    /// The one selected, and whether it still is: not once the file's path is edited.
    selected: Cell<usize>,
    lit: Cell<bool>,
    /// The entry's text when its file was read.
    read: RefCell<String>,
    /// Whether a file has failed already.
    failed: Cell<bool>,
}

/// Open it for `owner`, at the icon `first`. `picked` gets what's picked.
pub fn open(owner: &gtk::Window, first: Picked, picked: impl Fn(Picked) + 'static) {
    let window = gtk::ApplicationWindow::builder()
        .title(TITLE)
        .resizable(false)
        .build();
    window.set_application(owner.application().as_ref());
    let keyboard = message_box::cues();
    dialogs::keep_access_keys(&window, keyboard);
    dialogs::keep_focus(&window, keyboard);
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(290, 325);
    let button = |label: &str, x: i32, y: i32| {
        let button = gtk::Button::with_mnemonic(label);
        button.set_size_request(75, 23);
        fixed.put(&button, x.into(), y.into());
        button
    };
    let entry = gtk::Entry::builder().activates_default(true).build();
    entry.set_size_request(185, 23);
    let area = gtk::DrawingArea::builder()
        .focusable(true)
        .content_width(VIEW.0)
        .content_height(VIEW.1)
        .build();
    let label = |text: &str, y: i32, of: &gtk::Widget| {
        let label = gtk::Label::with_mnemonic(text);
        label.set_mnemonic_widget(Some(of));
        fixed.put(&label, 11.0, y.into());
    };
    label("_Look for icons in this file:", 11, entry.upcast_ref());
    fixed.put(&entry, 11.0, 28.0);
    let browse = button("_Browse...", 203, 28);
    label(
        "_Select an icon from the list below:",
        59,
        area.upcast_ref(),
    );
    let across = gtk::Adjustment::new(0.0, 0.0, 0.0, CELL.0.into(), 0.0, 0.0);
    let bar = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&across));
    let view = gtk::Box::new(gtk::Orientation::Vertical, 0);
    view.add_css_class("icon-list");
    view.set_overflow(gtk::Overflow::Hidden);
    view.append(&area);
    view.append(&bar);
    fixed.put(&view, 11.0, 76.0);
    let ok = button("OK", 122, 291);
    let cancel = button("Cancel", 203, 291);

    let dialog = Rc::new(ChangeIcon {
        window: window.clone(),
        entry,
        area,
        across,
        bar,
        first,
        icons: RefCell::default(),
        selected: Cell::new(0),
        lit: Cell::new(true),
        read: RefCell::default(),
        failed: Cell::new(false),
    });
    OPEN.set(Rc::downgrade(&dialog));
    dialog.connect(&ok);
    let weak = Rc::downgrade(&dialog);
    browse.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.browse();
        }
    });
    let weak = Rc::downgrade(&dialog);
    ok.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade()
            && !dialog.read_new()
        {
            picked(dialog.picked());
            dialog.window.close();
        }
    });
    let weak = window.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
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
    dialog.go_to(&dialog.first.path.clone());
    dialog.entry.grab_focus();
    // The window holds it, until it closes.
    window.connect_close_request({
        let dialog = Cell::new(Some(dialog));
        move |_| {
            dialog.take();
            glib::Propagation::Proceed
        }
    });
    message_box::over(window.upcast_ref(), owner);
    window.present();
    // labwc centres it over its owner, and moves it from there by its ID, which says whose size
    // that goes by (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id(if owner.has_css_class("desktop-items") {
            "winxp-change-icon-from-items"
        } else {
            "winxp-change-icon"
        });
    }
}

/// The file the user means: XP looks for one without a folder among its own.
fn resolve(text: &str) -> PathBuf {
    let text = text.trim().trim_matches('"');
    if let Some(rest) = text.strip_prefix('~') {
        return glib::home_dir().join(rest.trim_start_matches('/'));
    }
    let path = PathBuf::from(text);
    if path.is_relative()
        && let Some(own) = own_icons::program(text)
    {
        return own;
    }
    path
}

impl ChangeIcon {
    fn connect(self: &Rc<Self>, ok: &gtk::Button) {
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |_, cr, _, _| {
            if let Some(dialog) = weak.upgrade()
                && let Err(e) = dialog.draw(cr)
            {
                log!("cannot draw the icons: {e}");
            }
        });
        let weak = Rc::downgrade(self);
        self.area.connect_has_focus_notify(move |area| {
            if let Some(dialog) = weak.upgrade().filter(|_| area.has_focus()) {
                dialog.read_new();
            }
            area.queue_draw();
        });
        let area = self.area.downgrade();
        self.window.connect_focus_visible_notify(move |_| {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        });
        let weak = Rc::downgrade(self);
        self.entry.connect_changed(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.lit.set(false);
                dialog.area.queue_draw();
            }
        });
        let area = self.area.downgrade();
        self.across.connect_value_changed(move |across| {
            // By whole columns, as XP scrolls.
            let width = f64::from(CELL.0);
            let whole = (across.value() / width).round() * width;
            if whole != across.value() {
                across.set_value(whole);
            } else if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        });

        // Where the pointer was last: a view scrolled under a still one selects no more.
        let last = Rc::new(Cell::new((0.0, 0.0)));
        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        let ok = ok.downgrade();
        let pressed = last.clone();
        press.connect_pressed(move |_, presses, x, y| {
            pressed.set((x, y));
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            dialog.area.grab_focus();
            if let Some(i) = dialog.at(x, y) {
                dialog.select(i);
                if presses == 2
                    && let Some(ok) = ok.upgrade()
                {
                    ok.emit_clicked();
                }
            }
        });
        self.area.add_controller(press);

        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_motion(move |motion, x, y| {
            let held = (motion.current_event_state()).contains(gdk::ModifierType::BUTTON1_MASK);
            let moved = last.replace((x, y)) != (x, y);
            if let Some(dialog) = weak.upgrade().filter(|_| held && moved)
                && let Some(i) = dialog.at(x, y)
            {
                dialog.select(i);
            }
        });
        self.area.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let across = self.across.clone();
        scroll.connect_scroll(move |_, _, notches| {
            across.set_value(across.value() + notches * 3.0 * f64::from(CELL.0));
            glib::Propagation::Stop
        });
        self.area.add_controller(scroll);

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| match weak.upgrade() {
            Some(dialog) if !mods.intersects(COMMAND) && dialog.key(key) => glib::Propagation::Stop,
            _ => glib::Propagation::Proceed,
        });
        self.area.add_controller(keys);
    }

    /// Whether a key did something.
    fn key(&self, key: gdk::Key) -> bool {
        use gdk::Key;
        const PAGE: usize = ROWS * COLUMNS - 1;
        let (at, count) = (self.selected.get(), self.icons.borrow().len());
        let Some(last) = count.checked_sub(1) else {
            return false;
        };
        let to = match key {
            Key::Up | Key::KP_Up => at.saturating_sub(1),
            Key::Down | Key::KP_Down => (at + 1).min(last),
            Key::Left | Key::KP_Left => at.checked_sub(ROWS).unwrap_or(at),
            Key::Right | Key::KP_Right if at + ROWS <= last => at + ROWS,
            Key::Right | Key::KP_Right => at,
            Key::Page_Up | Key::KP_Page_Up => at.saturating_sub(PAGE),
            Key::Page_Down | Key::KP_Page_Down => (at + PAGE).min(last),
            Key::Home | Key::KP_Home => 0,
            Key::End | Key::KP_End => last,
            _ if key.to_unicode().is_some_and(|c| !c.is_control()) => 0,
            _ => return false,
        };
        // The focus shows from the first key on.
        self.window.set_focus_visible(true);
        self.select(to);
        true
    }

    /// The icon at a place in the view.
    fn at(&self, x: f64, y: f64) -> Option<usize> {
        let (width, height) = (f64::from(VIEW.0), f64::from(VIEW.1));
        let rows = f64::from(CELL.1) * ROWS as f64;
        if !(0.0..width).contains(&x) || !(0.0..height.min(rows)).contains(&y) {
            return None;
        }
        let column = (x + self.across.value()) as usize / CELL.0 as usize;
        let i = column * ROWS + y as usize / CELL.1 as usize;
        (i < self.icons.borrow().len()).then_some(i)
    }

    /// Select an icon, and scroll as little as shows it all.
    fn select(&self, i: usize) {
        self.selected.set(i);
        self.lit.set(true);
        let left = f64::from((i / ROWS) as i32 * CELL.0);
        self.across.clamp_page(left, left + f64::from(CELL.0));
        self.area.queue_draw();
    }

    fn picked(&self) -> Picked {
        Picked {
            path: resolve(&self.read.borrow()),
            index: self.selected.get(),
        }
    }

    /// Show a file's path and its icons.
    fn go_to(&self, path: &Path) {
        self.entry.set_text(&path.to_string_lossy());
        self.read.replace(self.entry.text().into());
        self.show(path);
    }

    /// Show a file's icons. Whether it has any.
    fn show(&self, path: &Path) -> bool {
        let icons: Vec<_> = (icon_file::read(path).iter())
            .map(|icon| icon.at(ICON_SIZE))
            .collect();
        let count = icons.len();
        self.icons.replace(icons);
        let columns = count.div_ceil(ROWS).max(COLUMNS) as i32;
        let page = f64::from(COLUMNS as i32 * CELL.0);
        let wide = f64::from(columns * CELL.0);
        self.across
            .configure(0.0, 0.0, wide, CELL.0.into(), page, page);
        self.bar.set_sensitive(wide > page);
        let first = own_icons::same_file(path, &self.first.path);
        let index = if first { self.first.index } else { 0 };
        self.select(if index < count { index } else { 0 });
        count > 0
    }

    /// Read the file typed, if it's a new one: whether it is.
    fn read_new(self: &Rc<Self>) -> bool {
        let text = self.entry.text();
        if *self.read.borrow() == text {
            return false;
        }
        self.read.replace(text.to_string());
        let path = resolve(&text);
        let exists = path.exists();
        if self.show(&path) || path.is_dir() {
            return true;
        }
        let back = !exists || !self.failed.replace(true);
        let why = if !exists {
            self.failed.set(true);
            format!("Windows cannot find the file {text}.")
        } else if back {
            format!(
                "The file {text} contains no icons.\n\n\
                 Choose an icon from the list or specify a different file."
            )
        } else {
            format!("The file {text} contains no icons.")
        };
        let weak = Rc::downgrade(self);
        // Not in the middle of a change of focus.
        let window = self.window.clone();
        glib::idle_add_local_once(move || {
            message_box::warning(window.upcast_ref(), TITLE, &why, move || {
                let Some(dialog) = weak.upgrade() else {
                    return;
                };
                if back {
                    let own = own_icons::program("shell32.dll");
                    dialog.go_to(&own.unwrap_or_else(|| dialog.first.path.clone()));
                }
            });
        });
        true
    }

    /// Have the file chosen in a dialog.
    fn browse(self: &Rc<Self>) {
        // XP opens it where the file is, and names it.
        let file = resolve(&self.entry.text());
        let at = file.parent().map(Path::to_owned);
        let name = file.file_name().unwrap_or_default();
        let owner = self.window.transient_for();
        let from_items = owner.is_some_and(|owner| owner.has_css_class("desktop-items"));
        let purpose = open_dialog::Purpose {
            save: false,
            title: TITLE,
            kinds: &[
                (
                    "Icon Files",
                    Kind::Suffixes(&["ico", "icl", "exe", "dll", "png", "svg"]),
                ),
                ("Programs", Kind::Suffixes(&["exe"])),
                ("Libraries", Kind::Suffixes(&["dll"])),
                ("Icons", Kind::Suffixes(&["ico"])),
                ("All Files", Kind::All),
            ],
            folder: at.unwrap_or_else(glib::home_dir),
            name: name.to_string_lossy().into_owned(),
            from: if from_items {
                "icon-from-items"
            } else {
                "icon"
            },
        };
        let weak = Rc::downgrade(self);
        open_dialog::open(self.window.upcast_ref(), purpose, move |path| {
            if let Some(dialog) = weak.upgrade() {
                dialog.entry.set_text(&path.to_string_lossy());
                dialog.read_new();
            }
        });
    }

    fn draw(&self, cr: &cairo::Context) -> Result<(), cairo::Error> {
        set_color(cr, WHITE);
        cr.paint()?;
        let left = self.across.value() as i32;
        let icons = self.icons.borrow();
        for (i, icon) in icons.iter().enumerate() {
            let x = (i / ROWS) as i32 * CELL.0 - left;
            let y = (i % ROWS) as i32 * CELL.1;
            if x + CELL.0 <= 0 || x >= VIEW.0 {
                continue;
            }
            let selected = self.lit.get() && i == self.selected.get();
            if selected {
                set_color(cr, HIGHLIGHT);
                cr.rectangle(x.into(), y.into(), CELL.0.into(), CELL.1.into());
                cr.fill()?;
            }
            if let Some(icon) = icon {
                cr.set_source_pixbuf(icon, (x + ICON.0).into(), (y + ICON.1).into());
                cr.paint()?;
            }
            if selected && self.area.has_focus() && self.window.gets_focus_visible() {
                // Black: XP inverts with the highlight's colours.
                set_color(cr, 0);
                let (right, bottom) = (x + CELL.0 - 1, y + CELL.1 - 1);
                let across = (x..=right).flat_map(|x| [(x, y), (x, bottom)]);
                let down = (y..=bottom).flat_map(|y| [(x, y), (right, y)]);
                for (x, y) in across.chain(down).filter(|(x, y)| (x + y) % 2 != 0) {
                    cr.rectangle(x.into(), y.into(), 1.0, 1.0);
                }
                cr.fill()?;
            }
        }
        Ok(())
    }
}

/// For `winxp-shell --tree`: the list's icons that show, if `widget` is it, as `xp.sh probe items`
/// gives them.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    let dialog = OPEN.with_borrow(Weak::upgrade);
    let Some(dialog) = dialog.filter(|d| d.area.upcast_ref::<gtk::Widget>() == widget) else {
        return Vec::new();
    };
    let left = dialog.across.value() as i32;
    (0..dialog.icons.borrow().len())
        .map(|i| (i, (i / ROWS) as i32 * CELL.0 - left))
        .filter(|(_, x)| x + CELL.0 > 0 && *x < VIEW.0)
        .map(|(i, x)| {
            format!(
                "{i} {},{} {}x{}{}",
                origin.0 as i32 + x,
                origin.1 as i32 + (i % ROWS) as i32 * CELL.1,
                CELL.0,
                CELL.1,
                if dialog.lit.get() && i == dialog.selected.get() {
                    " selected"
                } else {
                    ""
                },
            )
        })
        .collect()
}
