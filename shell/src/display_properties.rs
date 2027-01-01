//! XP's Display Properties (desk.cpl's), from the desktop's menu: its Themes tab, which it opens on
//! (display_themes.rs), its Desktop tab, which sets the background (background.rs) and opens
//! Desktop Items (desktop_items.rs), its Screen Saver tab (display_saver.rs), its Appearance tab
//! (display_appearance.rs) and its Settings tab (display_settings.rs).
//!
//! Laid out as XP's, each control at its place and size in the 398x423 client area (`xp.sh probe
//! windows`, scenes `display-desktop*`), in "MS Shell Dlg", which GDI gives as Microsoft Sans
//! Serif. The tab control is 386x380 at 6,7, its pages 378x354 at 10,29. The list is a list view
//! of one column, drawn here, and does as it was seen to in XP:
//!
//! - A picture chosen gets its own position (`Position::of`), whatever was chosen for another.
//!   Without one, the position is disabled, but stays.
//! - A click beside the names leaves none selected, and the background as it was.
//! - Choosing another enables Apply, even the one there already after that; the same again doesn't.
//! - Space selects the name with the focus, once none is; a double-click does no more than a click.
//! - A picture that can't be read leaves the last one on the monitor, and on the desktop.
//! - One from elsewhere, by Browse..., goes last, and is there again while it's the background.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Instant;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};

use crate::background::{self, Background, PREVIEW, Position};
use crate::browse::{COMMAND, FACE, HIGHLIGHT, SEARCH_TIME, WHITE, scrolled_to, search, set_color};
use crate::color_button::ColorButton;
use crate::desktop::{self, file_icon, pixbuf, themed};
use crate::desktop_icon::{Look, Rect, focus_rect, icon_surface};
use crate::display_appearance::AppearanceTab;
use crate::display_saver::SaverTab;
use crate::display_settings::Settings;
use crate::display_themes::{Calls, ThemesTab};
use crate::open_dialog::{self, Kind};
use crate::themes::{Pictures, Theme};
use crate::{desktop_items, dialogs, luna, message_box, notifications, own_icons};

/// The list's inside, beside its scroll bar.
const VIEW: (i32, i32) = (251, 110);
const ROW: i32 = 17;
const ICON_X: i32 = 4;
const LABEL_X: i32 = 20;
const TEXT: (i32, i32) = (2, 2);
const AROUND_TEXT: i32 = 8;
/// The monitor on the tabs' pages, and its screen in it.
const MONITOR: (i32, i32) = (96, 16);
pub const SCREEN: (i32, i32) = (16, 17);

thread_local! {
    /// The open dialog, which its window holds.
    static OPEN: RefCell<Weak<Dialog>> = RefCell::default();
}

struct Dialog {
    window: gtk::ApplicationWindow,
    apply: gtk::Button,
    monitor: gtk::DrawingArea,
    list: Rc<List>,
    position: gtk::DropDown,
    position_label: gtk::Label,
    color: Rc<ColorButton>,
    /// What it shows, and its picture.
    shown: RefCell<Background>,
    picture: RefCell<Option<Pixbuf>>,
    /// How that's drawn, if it's the last one's, as what's shown can't be read.
    last: Cell<Option<Position>>,
    /// What Desktop Items' OK left for this one's: XP's own icons to show or not, by their keys.
    icons: RefCell<Vec<(&'static str, bool)>>,
    /// The pictures of a theme that was picked, for XP's own icons.
    pictures: RefCell<Option<Pictures>>,
    themes: Rc<ThemesTab>,
    saver: Rc<SaverTab>,
    appearance: Rc<AppearanceTab>,
    settings: Rc<Settings>,
    /// Whether the position is being set for a picture, not by the user.
    setting: Cell<bool>,
}

/// Open the dialog, or bring it forward if it's open.
pub fn open(app: &gtk::Application) {
    if let Some(dialog) = OPEN.with_borrow(Weak::upgrade) {
        dialog.window.present();
        return;
    }
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Display Properties")
        .resizable(false)
        .build();
    window.add_css_class("display-properties");
    let keyboard = message_box::cues();
    dialogs::keep_access_keys(&window, keyboard);
    dialogs::keep_focus(&window, keyboard);
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(398, 423);
    let notebook = gtk::Notebook::new();
    notebook.set_size_request(386, 380);
    fixed.put(&notebook, 6.0, 7.0);
    let ok = button(&fixed, "OK", 155, 393, 75);
    let cancel = button(&fixed, "Cancel", 236, 393, 75);
    let apply = button(&fixed, "_Apply", 317, 393, 75);
    apply.set_sensitive(false);

    let themes_page = page();
    let themes = ThemesTab::new(&themes_page);
    let settings_page = page();
    let settings = Settings::new(&settings_page, {
        let apply = apply.clone();
        move || apply.set_sensitive(true)
    });
    let saver_page = page();
    let saver = SaverTab::new(&saver_page, {
        let apply = apply.clone();
        move || apply.set_sensitive(true)
    });
    let appearance_page = page();
    let appearance = AppearanceTab::new(&appearance_page, {
        let (apply, themes) = (apply.clone(), Rc::downgrade(&themes));
        move || {
            apply.set_sensitive(true);
            if let Some(themes) = themes.upgrade() {
                themes.modified();
            }
        }
    });
    let desktop = page();
    let tabs = Tabs {
        themes,
        saver,
        appearance,
        settings,
    };
    let dialog = desktop_page(&desktop, window.clone(), apply, tabs);
    for (page, title, width) in [
        // XP's tabs are at least 42px wide, 6px of it before the title.
        (themes_page, "Themes", 30),
        (desktop, "Desktop", 30),
        (saver_page, "Screen Saver", 30),
        (appearance_page, "Appearance", 30),
        // XP's ends in a space.
        (settings_page, "Settings", 42),
    ] {
        let label = gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .width_request(width)
            .build();
        notebook.append_page(&page, Some(&label));
    }

    let weak = Rc::downgrade(&dialog);
    dialog.apply.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.apply(|| {});
        }
    });
    let weak = Rc::downgrade(&dialog);
    ok.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            let window = dialog.window.clone();
            dialog.apply(move || window.close());
        }
    });
    let weak = window.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
    dialogs::close_on_escape(&window);

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    dialogs::default_follows_focus(&window, &ok);
    dialog.themes.list.grab_focus();
    OPEN.set(Rc::downgrade(&dialog));
    window.connect_close_request({
        let dialog = Cell::new(Some(dialog));
        move |_| {
            dialog.take();
            glib::Propagation::Proceed
        }
    });
    window.present();
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-display-properties");
    }
}

/// A page's controls are placed on it as XP's are on its page, from the page's corner.
pub fn page() -> gtk::Fixed {
    let page = gtk::Fixed::new();
    page.set_size_request(378, 354);
    page
}

/// Put the monitor on a page, and on its screen what's drawn in the area this gives.
pub fn monitor(page: &gtk::Fixed) -> gtk::DrawingArea {
    if let Some(picture) = luna::display_monitor() {
        let picture = gtk::Picture::for_paintable(&picture);
        picture.set_can_shrink(false);
        // Keeping its shape, GTK would make it a pixel wider: it rounds the width up.
        picture.set_content_fit(gtk::ContentFit::Fill);
        page.put(&picture, MONITOR.0.into(), MONITOR.1.into());
    }
    let screen = gtk::DrawingArea::builder()
        .content_width(PREVIEW.0)
        .content_height(PREVIEW.1)
        .build();
    let (x, y) = (MONITOR.0 + SCREEN.0, MONITOR.1 + SCREEN.1);
    page.put(&screen, x.into(), y.into());
    screen
}

pub fn button(on: &gtk::Fixed, label: &str, x: i32, y: i32, width: i32) -> gtk::Button {
    let button = gtk::Button::with_mnemonic(label);
    button.set_size_request(width, 23);
    on.put(&button, x.into(), y.into());
    button
}

pub fn label(
    on: &gtk::Fixed,
    text: &str,
    x: i32,
    y: i32,
    of: &impl IsA<gtk::Widget>,
) -> gtk::Label {
    let label = gtk::Label::with_mnemonic(text);
    label.set_mnemonic_widget(Some(of));
    on.put(&label, x.into(), y.into());
    label
}

/// The other tabs.
struct Tabs {
    themes: Rc<ThemesTab>,
    saver: Rc<SaverTab>,
    appearance: Rc<AppearanceTab>,
    settings: Rc<Settings>,
}

/// Lay the Desktop tab out on its page.
fn desktop_page(
    page: &gtk::Fixed,
    window: gtk::ApplicationWindow,
    apply: gtk::Button,
    tabs: Tabs,
) -> Rc<Dialog> {
    let shown = Background::kept();
    let monitor = monitor(page);

    let list = List::new(shown.picture.clone());
    label(page, "Bac_kground:", 11, 187, &list.area);
    page.put(&list.view(), 11.0, 206.0);
    let browse = button(page, "_Browse...", 293, 206, 75);
    let position = gtk::DropDown::from_strings(&Position::ALL.map(|(_, name)| name));
    position.set_size_request(75, 21);
    notifications::without_scroll_bar(&position);
    dialogs::combo_keys(&position);
    let position_label = label(page, "_Position:", 293, 241, &position);
    page.put(&position, 293.0, 257.0);
    let color = ColorButton::new(shown.color);
    label(page, "_Color:", 293, 288, &color.button);
    page.put(&color.button, 293.0, 304.0);
    let customize = button(page, "Customize _Desktop...", 11, 325, 135);

    let dialog = Rc::new(Dialog {
        window,
        apply,
        monitor,
        list,
        position,
        position_label,
        color,
        picture: RefCell::new(shown.load()),
        shown: RefCell::new(shown),
        last: Cell::new(None),
        icons: RefCell::default(),
        pictures: RefCell::default(),
        themes: tabs.themes,
        saver: tabs.saver,
        appearance: tabs.appearance,
        settings: tabs.settings,
        setting: Cell::new(false),
    });
    dialog.show_position();
    dialog.show();
    let (to, from) = (Rc::downgrade(&dialog), Rc::downgrade(&dialog));
    dialog.themes.connect(Calls {
        picked: Box::new(move |theme| {
            if let Some(dialog) = to.upgrade() {
                dialog.take(theme);
            }
        }),
        chosen: Box::new(move || from.upgrade().map(|dialog| dialog.theme())),
    });

    let weak = Rc::downgrade(&dialog);
    dialog.monitor.set_draw_func(move |area, cr, _, _| {
        if let Some(dialog) = weak.upgrade()
            && let Err(e) = dialog.draw_screen(area, cr)
        {
            log!("cannot draw the background's preview: {e}");
        }
    });
    let weak = Rc::downgrade(&dialog);
    dialog.list.connect(move |picture| {
        if let Some(dialog) = weak.upgrade() {
            dialog.choose(picture);
        }
    });
    let weak = Rc::downgrade(&dialog);
    dialog.position.connect_selected_notify(move |position| {
        let chosen = Position::ALL.get(position.selected() as usize);
        if let (Some(dialog), Some((position, _))) = (weak.upgrade(), chosen)
            && !dialog.setting.get()
        {
            dialog.shown.borrow_mut().position = *position;
            dialog.last.take();
            dialog.changed();
        }
    });
    let weak = Rc::downgrade(&dialog);
    dialog.color.connect_chosen(move |color| {
        if let Some(dialog) = weak.upgrade() {
            dialog.shown.borrow_mut().color = color;
            dialog.appearance.show_desktop(color);
            dialog.changed();
        }
    });
    let weak = Rc::downgrade(&dialog);
    browse.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.browse();
        }
    });
    let weak = Rc::downgrade(&dialog);
    customize.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.customize();
        }
    });
    dialog
}

impl Dialog {
    /// Show what's been chosen, for Apply to keep.
    fn changed(&self) {
        self.show();
        self.apply.set_sensitive(true);
        self.themes.modified();
    }

    fn show(&self) {
        self.monitor.queue_draw();
        (self.themes).show(self.drawn(), self.picture.borrow().clone());
    }

    /// What's shown, as it's drawn.
    fn drawn(&self) -> Background {
        let mut shown = self.shown.borrow().clone();
        shown.position = self.last.get().unwrap_or(shown.position);
        shown
    }

    /// Show a theme on the tabs.
    fn take(&self, theme: Theme) {
        let Theme {
            background,
            saver,
            pictures,
        } = theme;
        self.last.take();
        self.picture.replace(background.load());
        self.list.show(background.picture.clone());
        self.color.show(background.color);
        self.appearance.show_desktop(background.color);
        self.shown.replace(background);
        self.show_position();
        self.show();
        if let Some(saver) = saver {
            self.saver.choose(saver);
        }
        self.pictures.replace(Some(pictures));
        self.apply.set_sensitive(true);
    }

    /// What the tabs show, as a theme.
    fn theme(&self) -> Theme {
        Theme {
            background: self.shown.borrow().clone(),
            saver: self.saver.saver(),
            pictures: (self.pictures.borrow().clone()).unwrap_or_else(own_icons::pictures),
        }
    }

    /// A picture, or none, was chosen from the list.
    fn choose(&self, picture: Option<PathBuf>) {
        {
            let mut shown = self.shown.borrow_mut();
            if shown.picture == picture {
                return;
            }
            shown.picture = picture;
            let last = self.last.take().unwrap_or(shown.position);
            if shown.picture.is_none() {
                self.picture.take();
            } else if let Some(loaded) = shown.load() {
                shown.position = Position::of(&loaded);
                self.picture.replace(Some(loaded));
            } else {
                shown.position = Position::Stretch;
                self.last.set(Some(last));
            }
        }
        self.show_position();
        self.changed();
    }

    fn show_position(&self) {
        let shown = self.shown.borrow();
        let at = Position::ALL.iter().position(|(p, _)| *p == shown.position);
        self.setting.set(true);
        self.position.set_selected(at.unwrap_or(0) as u32);
        self.setting.set(false);
        let any = shown.picture.is_some();
        self.position.set_sensitive(any);
        self.position_label.set_sensitive(any);
    }

    /// Keep what's been chosen; `done` is called once that's settled, which a new resolution asks
    /// about.
    fn apply(self: &Rc<Self>, done: impl FnOnce() + 'static) {
        if !self.apply.is_sensitive() {
            return done();
        }
        self.shown.borrow().keep();
        desktop::show_background();
        let icons = self.icons.take();
        if !icons.is_empty() {
            desktop::show_own(&icons);
        }
        if let Some(pictures) = self.pictures.take()
            && pictures != own_icons::pictures()
        {
            own_icons::pick(&pictures);
            desktop::show_pictures();
        }
        self.themes.apply();
        self.saver.apply();
        self.appearance.apply();
        let apply = self.apply.clone();
        self.settings.apply(self.window.upcast_ref(), move || {
            apply.set_sensitive(false);
            done();
        });
    }

    fn draw_screen(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
    ) -> Result<(), cairo::Error> {
        let screen = background::screen(area).unwrap_or((800, 600));
        let picture = self.picture.borrow();
        let preview = (self.drawn()).preview(picture.as_ref(), PREVIEW, screen)?;
        cr.set_source_surface(&preview, 0.0, 0.0)?;
        cr.paint()
    }

    /// Have the picture chosen in a dialog, and put it in the list.
    fn browse(self: &Rc<Self>) {
        let purpose = open_dialog::Purpose {
            title: "Browse",
            kinds: &[
                ("Background Files", Kind::Suffixes(&background::SUFFIXES)),
                (
                    "All Picture Files (*.bmp;*.gif;*.jpg;*.jpeg;*.dib;*.png)",
                    Kind::Suffixes(&background::SUFFIXES),
                ),
            ],
            folder: glib::user_special_dir(glib::UserDirectory::Pictures)
                .unwrap_or_else(glib::home_dir),
            name: String::new(),
            from: "display",
            save: false,
        };
        let weak = Rc::downgrade(self);
        open_dialog::open(self.window.upcast_ref(), purpose, move |path| {
            if let Some(dialog) = weak.upgrade() {
                dialog.list.add(path.to_owned());
            }
        });
    }

    fn customize(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let icons = self.icons.borrow().clone();
        let before = own_icons::pictures();
        desktop_items::open(self.window.upcast_ref(), &icons, move |icons| {
            if let Some(dialog) = weak.upgrade() {
                dialog.icons.replace(icons);
                dialog.keep_picked(&before);
                dialog.apply.set_sensitive(true);
                dialog.themes.modified();
            }
        });
    }

    /// Desktop Items set pictures, which were `before`: a theme picked doesn't undo those.
    fn keep_picked(&self, before: &Pictures) {
        if let Some(pictures) = &mut *self.pictures.borrow_mut() {
            for (now, _) in (own_icons::pictures().into_iter().zip(before)).filter(|(n, b)| n != *b)
            {
                if let Some(at) = pictures.iter_mut().find(|(name, _)| *name == now.0) {
                    *at = now;
                }
            }
        }
        let pictures = self.theme().pictures;
        self.themes.show_pictures(&pictures);
    }
}

struct Listed {
    /// None for no picture.
    picture: Option<PathBuf>,
    name: String,
    icon: Option<Pixbuf>,
}

impl Listed {
    fn new(theme: &gtk::IconTheme, picture: Option<PathBuf>) -> Self {
        let (name, icon) = match &picture {
            Some(path) => {
                let (kind, _) = gio::content_type_guess(Some(path), None::<&[u8]>);
                let icon = file_icon(gio::content_type_get_icon(&kind));
                (background::name(path), icon)
            }
            None => ("(None)".to_owned(), themed("winxp-no-picture")),
        };
        Self {
            icon: pixbuf(theme, &icon, 16),
            picture,
            name,
        }
    }
}

type Chosen = Box<dyn Fn(Option<PathBuf>)>;

/// The list of backgrounds.
struct List {
    area: gtk::DrawingArea,
    /// In rows.
    down: gtk::Adjustment,
    rows: RefCell<Vec<Listed>>,
    /// The row with the focus, and whether it's selected.
    focused: Cell<usize>,
    selected: Cell<bool>,
    /// What was typed to search, and when.
    typed: RefCell<(String, Option<Instant>)>,
    chosen: RefCell<Option<Chosen>>,
}

impl List {
    /// The list, `picture` selected in it.
    fn new(picture: Option<PathBuf>) -> Rc<Self> {
        let area = gtk::DrawingArea::builder()
            .css_classes(["list"])
            .focusable(true)
            .content_width(VIEW.0)
            .content_height(VIEW.1)
            .build();
        let theme = gtk::IconTheme::for_display(&area.display());
        let mut pictures = background::pictures();
        if let Some(picture) = &picture
            && !pictures.contains(picture)
        {
            pictures.push(picture.clone());
        }
        let rows: Vec<Listed> = std::iter::once(None)
            .chain(pictures.into_iter().map(Some))
            .map(|picture| Listed::new(&theme, picture))
            .collect();
        let focused = rows.iter().position(|row| row.picture == picture);
        let list = Rc::new(Self {
            area,
            down: gtk::Adjustment::default(),
            rows: RefCell::new(rows),
            focused: Cell::new(focused.unwrap_or(0)),
            selected: Cell::new(true),
            typed: RefCell::default(),
            chosen: RefCell::default(),
        });
        list.fit();
        list.bring_in();
        list
    }

    /// It in its edge, with its scroll bar.
    fn view(&self) -> gtk::Box {
        let view = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        view.add_css_class("view");
        view.set_overflow(gtk::Overflow::Hidden);
        view.append(&self.area);
        let bar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&self.down));
        view.append(&bar);
        view
    }

    fn fit(&self) {
        let (rows, page) = (self.rows.borrow().len() as i32, VIEW.1 / ROW);
        let (upper, page) = (f64::from(rows), f64::from(page.min(rows)));
        (self.down).configure(self.down.value(), 0.0, upper, 1.0, page, page);
    }

    fn bring_in(&self) {
        let (top, page) = (self.down.value() as i32, self.down.page_size() as i32);
        let row = self.focused.get() as i32;
        self.down
            .set_value(scrolled_to(top, page.max(1), row, row).into());
    }

    /// Put a picture in the list, if it isn't there, and choose it.
    fn add(&self, picture: PathBuf) {
        self.select(self.row(Some(picture)));
    }

    /// Have a picture, or none, selected that wasn't chosen here.
    fn show(&self, picture: Option<PathBuf>) {
        self.mark(self.row(picture));
    }

    /// A picture's row, the last if it wasn't there.
    fn row(&self, picture: Option<PathBuf>) -> usize {
        let at = {
            let mut rows = self.rows.borrow_mut();
            let there = rows.iter().position(|row| row.picture == picture);
            there.unwrap_or_else(|| {
                let theme = gtk::IconTheme::for_display(&self.area.display());
                rows.push(Listed::new(&theme, picture));
                rows.len() - 1
            })
        };
        self.fit();
        at
    }

    fn mark(&self, row: usize) {
        self.focused.set(row);
        self.selected.set(true);
        self.bring_in();
        self.area.queue_draw();
    }

    fn select(&self, row: usize) {
        self.mark(row);
        let picture = self.rows.borrow()[row].picture.clone();
        if let Some(chosen) = &*self.chosen.borrow() {
            chosen(picture);
        }
    }

    fn connect(self: &Rc<Self>, chosen: impl Fn(Option<PathBuf>) + 'static) {
        self.chosen.replace(Some(Box::new(chosen)));
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |area, cr, _, _| {
            if let Some(list) = weak.upgrade()
                && let Err(e) = list.draw(area, cr)
            {
                log!("cannot draw the backgrounds: {e}");
            }
        });
        self.area.connect_has_focus_notify(|area| area.queue_draw());
        let area = self.area.downgrade();
        self.down.connect_value_changed(move |down| {
            let whole = down.value().round();
            if whole != down.value() {
                down.set_value(whole);
            } else if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        });

        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, _, x, y| {
            if let Some(list) = weak.upgrade() {
                list.area.grab_focus();
                match list.at(x as i32, y as i32) {
                    Some(row) if list.selected.get() && row == list.focused.get() => {}
                    Some(row) => list.select(row),
                    None => list.selected.set(false),
                }
                list.area.queue_draw();
            }
        });
        self.area.add_controller(press);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let down = self.down.clone();
        scroll.connect_scroll(move |_, _, notches| {
            down.set_value(down.value() + (notches * 3.0).round());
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

    fn key(&self, key: gdk::Key) -> glib::Propagation {
        use gdk::Key;
        let (at, last) = (self.focused.get(), self.rows.borrow().len() - 1);
        let (top, page) = (self.down.value() as usize, self.down.page_size() as usize);
        let to = match key {
            Key::Up | Key::KP_Up => at.saturating_sub(1),
            Key::Down | Key::KP_Down => at + 1,
            // To the view's end first, then by a view.
            Key::Page_Up | Key::KP_Page_Up if at > top => top,
            Key::Page_Up | Key::KP_Page_Up => at.saturating_sub(page - 1),
            Key::Page_Down | Key::KP_Page_Down if at < top + page - 1 => top + page - 1,
            Key::Page_Down | Key::KP_Page_Down => at + page - 1,
            Key::Home | Key::KP_Home => 0,
            Key::End | Key::KP_End => last,
            Key::space | Key::KP_Space if !self.searching() => at,
            _ => match key.to_unicode().filter(|c| !c.is_control()) {
                Some(c) => match self.search(c) {
                    Some(row) => row,
                    None => return glib::Propagation::Stop,
                },
                None => return glib::Propagation::Proceed,
            },
        };
        let to = to.min(last);
        if to != at || !self.selected.get() {
            self.select(to);
        }
        glib::Propagation::Stop
    }

    /// Whether a name is still being typed, which a space can be in.
    fn searching(&self) -> bool {
        let (text, when) = &*self.typed.borrow();
        !text.is_empty() && when.is_some_and(|when| when.elapsed() <= SEARCH_TIME)
    }

    /// The row whose name begins with what's typed: the next one, or with more of its name typed,
    /// perhaps the same.
    fn search(&self, c: char) -> Option<usize> {
        let mut typed = self.typed.borrow_mut();
        let (text, when) = &mut *typed;
        if when.is_none_or(|when| when.elapsed() > SEARCH_TIME) {
            text.clear();
        }
        let from = self.focused.get() + usize::from(text.is_empty());
        text.push(c);
        *when = Some(Instant::now());
        let rows = self.rows.borrow();
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        search(&names, from.min(names.len()), text)
    }

    /// A row's label, where it is in the list.
    fn label(&self, row: usize) -> Rect {
        let rows = self.rows.borrow();
        let layout = self.area.create_pango_layout(Some(&rows[row].name));
        Rect {
            x: LABEL_X,
            y: (row as i32 - self.down.value() as i32) * ROW,
            width: layout.pixel_size().0 + AROUND_TEXT,
            height: ROW,
        }
    }

    /// The row whose icon or label is at a point.
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let row = self.down.value() as usize + (y.max(0) / ROW) as usize;
        if row >= self.rows.borrow().len() {
            return None;
        }
        let label = self.label(row);
        (ICON_X..label.x + label.width).contains(&x).then_some(row)
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &cairo::Context) -> Result<(), cairo::Error> {
        set_color(cr, WHITE);
        cr.paint()?;
        let window = area.root().and_downcast::<gtk::Window>();
        let active = area.has_focus() && window.as_ref().is_some_and(|w| w.is_active());
        let cues = window.is_some_and(|w| w.gets_focus_visible());
        let rows = self.rows.borrow();
        let shown = (VIEW.1 / ROW + 1) as usize;
        for (i, row) in rows
            .iter()
            .enumerate()
            .skip(self.down.value() as usize)
            .take(shown)
        {
            let label = self.label(i);
            let selected = self.selected.get() && i == self.focused.get();
            if let Some(icon) = &row.icon {
                let look = if selected {
                    Look::SELECTED
                } else {
                    Look::NORMAL
                };
                let icon = icon_surface(icon, look)?;
                cr.set_source_surface(&icon, ICON_X.into(), label.y.into())?;
                cr.paint()?;
            }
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
            cr.move_to((label.x + TEXT.0).into(), (label.y + TEXT.1).into());
            let layout = area.create_pango_layout(Some(&row.name));
            pangocairo::functions::show_layout(cr, &layout);
            if active && cues && i == self.focused.get() {
                focus_rect(cr, label)?;
            }
        }
        Ok(())
    }
}

/// For `winxp-shell --tree`: the backgrounds, if `widget` is their list, as `xp.sh probe items`
/// gives them.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    let dialog = OPEN.with_borrow(Weak::upgrade);
    let Some(list) = dialog.map(|d| d.list.clone()) else {
        return Vec::new();
    };
    if list.area.upcast_ref::<gtk::Widget>() != widget {
        return Vec::new();
    }
    let rows = list.rows.borrow();
    (0..rows.len())
        .map(|i| {
            let label = list.label(i);
            let selected = list.selected.get() && i == list.focused.get();
            format!(
                "{i} label {},{} {}x{}{} \"{}\"",
                origin.0 as i32 + label.x,
                origin.1 as i32 + label.y,
                label.width,
                label.height,
                if selected { " selected" } else { "" },
                rows[i].name
            )
        })
        .collect()
}
