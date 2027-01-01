//! XP's Desktop Items, the dialog of Display Properties' Customize Desktop (display_properties.rs):
//! which of XP's own icons the desktop shows (own_names.rs), and their pictures. OK changes the
//! pictures at once, but leaves the icons to Display Properties' OK. The Desktop Cleanup Wizard is still to come, so disabled, and so is the Web
//! tab: we have no web pages on the desktop.
//!
//! Laid out as XP's, each control at its place and size in the 371x423 client area (`xp.sh probe
//! windows`, scenes `desktop-items*`), in "MS Shell Dlg", which GDI gives as Microsoft Sans Serif.
//! The tab control is 359x380 at 6,7, its pages 351x354 at 10,29.
//!
//! The pictures are a list view, a row of the desktop's icons but 75px apart, black on white: as
//! the desktop's, each with its label's rectangle about its middle. Only with the keyboard does it
//! show the selected one, and it scrolls by half an icon.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};

use crate::browse::{COMMAND, WHITE, search, set_color};
use crate::desktop::{self, pixbuf};
use crate::desktop_icon::{CELL_WIDTH, Ground, ICON_SIZE, Label, Look, Placed, focus_rect};
use crate::dialogs::{check_box, close_on_escape, keep_access_keys};
use crate::group_box::GroupBox;
use crate::own_icons::{self, Picked};
use crate::own_names::{self, MY_COMPUTER, MY_DOCUMENTS, MY_NETWORK_PLACES};
use crate::{change_icon, message_box};

/// From one picture to the next, and how wide each is.
const PITCH: i32 = 75;
const WIDTH: i32 = 74;
/// The list's inside, above its scroll bar.
const VIEW: (i32, i32) = (325, 70);
/// What the scroll bar's arrows scroll by.
const STEP: f64 = 37.0;

thread_local! {
    /// The open dialog's list, for `tree_items`.
    static LIST: RefCell<Weak<Pictures>> = RefCell::default();
}

/// Open the dialog for `owner`. `shown` are changes of its last OK not applied yet: which icons to
/// show, by their keys. `accepted` gets all three at its OK.
pub fn open(
    owner: &gtk::Window,
    shown: &[(&'static str, bool)],
    accepted: impl Fn(Vec<(&'static str, bool)>) + 'static,
) {
    let window = gtk::ApplicationWindow::builder()
        .title("Desktop Items")
        .resizable(false)
        .build();
    window.set_application(owner.application().as_ref());
    window.add_css_class("desktop-items");
    let keyboard = message_box::by_keyboard();
    keep_access_keys(&window, keyboard);
    window.set_focus_visible(keyboard);
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(371, 423);
    let notebook = gtk::Notebook::new();
    notebook.set_size_request(359, 380);
    fixed.put(&notebook, 6.0, 7.0);
    let (general, icons, pictures) = general_page(shown);
    for (page, title) in [(general, "General"), (web_page(), "Web")] {
        // XP's tabs are at least 42px wide, 6px of it before the title.
        let label = gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .width_request(30)
            .build();
        notebook.append_page(&page, Some(&label));
    }
    let ok = button(&fixed, "OK", 209, 393, (75, 23));
    let cancel = button(&fixed, "Cancel", 290, 393, (75, 23));

    let close = {
        let window = window.downgrade();
        move || {
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    };
    let first = icons[0].1.clone();
    ok.connect_clicked({
        let close = close.clone();
        move |_| {
            let changes = pictures.changes.take();
            if !changes.is_empty() {
                own_icons::pick(&changes);
                desktop::show_pictures();
            }
            accepted(icons.iter().map(|(k, c)| (*k, c.is_active())).collect());
            close();
        }
    });
    cancel.connect_clicked(move |_| close());
    close_on_escape(&window);

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    first.grab_focus();
    window.connect_unmap({
        let owner = owner.downgrade();
        move |_| {
            if let Some(owner) = owner.upgrade() {
                message_box::give_keyboard(&owner);
            }
        }
    });
    message_box::over(window.upcast_ref(), owner);
    window.present();
    // labwc centres it over its owner, and moves it from there by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-desktop-items");
    }
}

/// A page's controls are placed on it as XP's are on its page, from the page's corner.
fn page() -> gtk::Fixed {
    let page = gtk::Fixed::new();
    page.set_size_request(351, 354);
    page
}

fn button(on: &gtk::Fixed, label: &str, x: i32, y: i32, (w, h): (i32, i32)) -> gtk::Button {
    let button = gtk::Button::with_mnemonic(label);
    button.set_size_request(w, h);
    on.put(&button, x.into(), y.into());
    button
}

fn check(on: &gtk::Fixed, label: &str, x: i32, y: i32, (w, h): (i32, i32)) -> gtk::CheckButton {
    let check = check_box(label);
    check.set_size_request(w, h);
    on.put(&check, x.into(), y.into());
    check
}

fn text(on: &gtk::Fixed, text: &str, x: i32, y: i32) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .use_underline(true)
        .xalign(0.0)
        .yalign(0.0)
        .build();
    on.put(&label, x.into(), y.into());
    label
}

fn group_box(on: &gtk::Fixed, title: &str, y: i32, height: i32) {
    let group = GroupBox::new(title);
    group.set_size_request(329, height);
    on.put(&group, 11.0, y.into());
}

/// The boxes, by their icons' keys.
type Icons = [(&'static str, gtk::CheckButton); 3];

/// The General page, its boxes and its list.
fn general_page(shown: &[(&str, bool)]) -> (gtk::Fixed, Icons, Rc<Pictures>) {
    let page = page();
    group_box(&page, "Desktop icons", 8, 67);
    // XP names them so whatever the user calls them; the pictures below have the user's names.
    let icons = [
        (MY_DOCUMENTS, "My _Documents", 20, 28),
        (MY_COMPUTER, "_My Computer", 20, 50),
        (MY_NETWORK_PLACES, "My _Network Places", 180, 28),
    ]
    .map(|(key, label, x, y)| {
        let check = check(&page, label, x, y, (158, 16));
        let pending = shown.iter().find(|(k, _)| *k == key);
        check.set_active(pending.map_or_else(|| own_names::shown(key), |(_, on)| *on));
        (key, check)
    });

    let pictures = Pictures::new();
    page.put(&pictures.view(), 11.0, 102.0);
    LIST.set(Rc::downgrade(&pictures));
    let boxes = icons.each_ref().map(|(_, check)| check.clone());
    one_stop(&boxes, &pictures.area);
    let change = button(&page, "C_hange Icon...", 155, 198, (90, 24));
    let restore = button(&page, "Re_store Default", 251, 198, (90, 24));
    pictures.connect_buttons(&change, &restore);

    group_box(&page, "Desktop cleanup", 237, 99);
    let cleanup = "Desktop cleanup moves unused desktop items to a folder.";
    text(&page, cleanup, 20, 258);
    let every = "R_un Desktop Cleanup Wizard every 60 days";
    check(&page, every, 20, 281, (291, 16)).set_sensitive(false);
    button(&page, "_Clean Desktop Now", 210, 304, (120, 24)).set_sensitive(false);
    (page, icons, pictures)
}

/// The Web page, whose list is empty.
fn web_page() -> gtk::Fixed {
    let page = page();
    // Broken where XP wraps them in their 330px.
    text(
        &page,
        "To display a Web page on your desktop, select it from the following\n\
         list. To add a Web page to the list, click New.  To update Web page\n\
         content, click Synchronize.",
        11,
        16,
    );
    text(&page, "_Web pages:", 11, 62);
    let list = gtk::Box::builder().css_classes(["view"]).build();
    list.set_size_request(245, 111);
    page.put(&list, 11.0, 81.0);
    for (label, y) in [
        ("_New...", 81),
        ("_Delete", 111),
        ("_Properties", 140),
        ("_Synchronize", 169),
    ] {
        button(&page, label, 263, y, (75, 23)).set_sensitive(false);
    }
    text(
        &page,
        "To prevent moving or resizing of Web items on your desktop, select\n\
         the following check box.",
        11,
        200,
    );
    check(&page, "_Lock desktop items", 11, 239, (291, 21)).set_sensitive(false);
    page
}

/// Make the boxes one stop for Tab, the first, with the arrows going from one to the next, and
/// from the last to the list, as XP's.
fn one_stop(checks: &[gtk::CheckButton; 3], list: &gtk::DrawingArea) {
    let widgets: Vec<glib::WeakRef<gtk::Widget>> = (checks.iter())
        .map(|check| check.upcast_ref::<gtk::Widget>())
        .chain([list.upcast_ref()])
        .map(ObjectExt::downgrade)
        .collect();
    let go = move |to: usize| {
        if let Some(widget) = widgets[to].upgrade() {
            widget.set_can_focus(true);
            widget.grab_focus();
        }
    };
    for (i, check) in checks.iter().enumerate() {
        if i > 0 {
            check.set_can_focus(false);
            check.connect_has_focus_notify(|check| {
                // Once the focus is where it goes: GTK loses it otherwise.
                let check = check.clone();
                glib::idle_add_local_once(move || check.set_can_focus(check.has_focus()));
            });
        }
        // Clicked, or by its access key.
        let here = go.clone();
        check.connect_toggled(move |_| here(i));
        let keys = gtk::EventControllerKey::new();
        let go = go.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            use gdk::Key;
            match key {
                Key::Down | Key::KP_Down | Key::Right | Key::KP_Right => go(i + 1),
                Key::Up | Key::KP_Up | Key::Left | Key::KP_Left => go(i.saturating_sub(1)),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        check.add_controller(keys);
    }
}

/// Have `button` look like the default one until Tab is pressed or another button is, though
/// Enter still presses OK: XP forgets to take it back when a button gives the list the focus.
fn look_default(button: &gtk::Button, window: &gtk::Window) {
    const DEFAULT: &str = "default";
    let looks = |button: &gtk::Widget, on: bool| {
        if on {
            button.add_css_class(DEFAULT);
        } else {
            button.remove_css_class(DEFAULT);
        }
    };
    if let Some(row) = button.parent() {
        let mut child = row.first_child();
        while let Some(widget) = child {
            looks(&widget, widget == *button);
            child = widget.next_sibling();
        }
    }
    let Some(ok) = window.default_widget() else {
        return;
    };
    looks(&ok, false);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let button = button.downgrade();
    keys.connect_key_pressed(move |keys, key, _, _| {
        if matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab) {
            if let Some(button) = button.upgrade() {
                looks(button.upcast_ref(), false);
            }
            looks(&ok, true);
            if let Some(window) = keys.widget() {
                window.remove_controller(keys);
            }
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
}

struct Picture {
    name: String,
    /// The icon theme's name for it.
    own: &'static str,
    icon: RefCell<Option<Pixbuf>>,
    placed: Placed,
}

/// The list of pictures.
struct Pictures {
    area: gtk::DrawingArea,
    across: gtk::Adjustment,
    pictures: Vec<Picture>,
    /// The pictures picked since the dialog opened, or none for its own, by their names.
    changes: RefCell<Vec<(&'static str, Option<Picked>)>>,
    /// Change Icon and Restore Default, for a picture selected.
    buttons: RefCell<Vec<gtk::Button>>,
    /// The one with the focus, and whether it's selected: not once the list is clicked beside them.
    focused: Cell<usize>,
    selected: Cell<bool>,
    /// Whether the focus shows: from the first key pressed in the dialog on.
    cues: Cell<bool>,
    /// How far it was scrolled when the focus came to its picture: XP draws the focus' dots then,
    /// where the screen has them, and scrolls them with the picture.
    dotted_at: Cell<i32>,
}

impl Pictures {
    fn new() -> Rc<Self> {
        let area = gtk::DrawingArea::builder()
            .css_classes(["list"])
            .focusable(true)
            .content_width(VIEW.0)
            .content_height(VIEW.1)
            .build();
        let theme = gtk::IconTheme::for_display(&area.display());
        let icons = [
            (own_names::name(MY_COMPUTER), "computer"),
            (own_names::name(MY_DOCUMENTS), "folder-documents"),
            (own_names::name(MY_NETWORK_PLACES), "network-workgroup"),
            ("Recycle Bin (full)".into(), "user-trash-full"),
            ("Recycle Bin (empty)".into(), "user-trash"),
        ];
        // Its font is there only once it has its style, in its window.
        let layout = area.create_pango_layout(None);
        let font = gtk::pango::FontDescription::from_string("Microsoft Sans Serif 11px");
        layout.set_font_description(Some(&font));
        let pictures: Vec<Picture> = (0..)
            .zip(icons)
            .map(|(i, (name, icon))| Picture {
                own: icon,
                icon: RefCell::new(pixbuf(&theme, &own_icons::icon(icon), ICON_SIZE)),
                placed: Placed {
                    x: i * PITCH + (WIDTH - CELL_WIDTH) / 2,
                    y: 0,
                    label: Label::new(&layout, &name, false),
                    full: Label::new(&layout, &name, true),
                },
                name,
            })
            .collect();
        let wide = f64::from((pictures.len() as i32 - 1) * PITCH + WIDTH);
        let page = f64::from(VIEW.0);
        let list = Rc::new(Self {
            area,
            across: gtk::Adjustment::new(0.0, 0.0, wide, STEP, page, page),
            pictures,
            changes: RefCell::default(),
            buttons: RefCell::default(),
            focused: Cell::new(0),
            selected: Cell::new(true),
            cues: Cell::new(false),
            dotted_at: Cell::new(0),
        });
        list.connect();
        list
    }

    /// It in its edge, over its scroll bar.
    fn view(&self) -> gtk::Box {
        let view = gtk::Box::new(gtk::Orientation::Vertical, 0);
        view.add_css_class("view");
        view.set_overflow(gtk::Overflow::Hidden);
        view.append(&self.area);
        let bar = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&self.across));
        view.append(&bar);
        view
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |area, cr, _, _| {
            if let Some(list) = weak.upgrade()
                && let Err(e) = list.draw(area, cr)
            {
                log!("cannot draw the icons' list: {e}");
            }
        });
        self.area.connect_has_focus_notify(|area| area.queue_draw());
        let area = self.area.downgrade();
        self.across.connect_value_changed(move |across| {
            // Whole pixels, as XP scrolls.
            let whole = across.value().round();
            if whole != across.value() {
                across.set_value(whole);
            } else if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        });

        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, _, x, y| {
            if let Some(list) = weak.upgrade() {
                list.area.grab_focus();
                let x = x + list.across.value();
                match list.pictures.iter().position(|p| p.placed.hit(x, y, false)) {
                    Some(i) => list.select(i),
                    None => list.set_selected(false),
                }
                list.area.queue_draw();
            }
        });
        self.area.add_controller(press);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let across = self.across.clone();
        scroll.connect_scroll(move |_, _, notches| {
            across.set_value(across.value() + notches * 3.0 * STEP);
            glib::Propagation::Stop
        });
        self.area.add_controller(scroll);

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| match weak.upgrade() {
            Some(list) if !mods.intersects(COMMAND) && list.key(key) => glib::Propagation::Stop,
            _ => glib::Propagation::Proceed,
        });
        self.area.add_controller(keys);
    }

    /// Whether a key did something.
    fn key(&self, key: gdk::Key) -> bool {
        let (at, last) = (self.focused.get(), self.pictures.len() - 1);
        let to = match key {
            gdk::Key::Left | gdk::Key::KP_Left => at.saturating_sub(1),
            gdk::Key::Right | gdk::Key::KP_Right => (at + 1).min(last),
            gdk::Key::Home | gdk::Key::KP_Home => 0,
            gdk::Key::End | gdk::Key::KP_End => last,
            // The row has no other.
            gdk::Key::Up | gdk::Key::KP_Up | gdk::Key::Down | gdk::Key::KP_Down => at,
            _ => {
                let names: Vec<&str> = self.pictures.iter().map(|p| p.name.as_str()).collect();
                let typed = key.to_unicode().filter(|c| c.is_alphanumeric());
                let Some(i) = typed.and_then(|c| search(&names, at + 1, &c.to_string())) else {
                    return false;
                };
                i
            }
        };
        self.select(to);
        true
    }

    /// Select a picture, and scroll as little as shows it all.
    fn select(&self, i: usize) {
        self.focused.set(i);
        self.set_selected(true);
        self.dotted_at.set(self.across.value() as i32);
        let left = f64::from(i as i32 * PITCH);
        self.across.clamp_page(left, left + f64::from(WIDTH));
        self.area.queue_draw();
    }

    fn set_selected(&self, selected: bool) {
        self.selected.set(selected);
        for button in self.buttons.borrow().iter() {
            button.set_sensitive(selected);
        }
    }

    fn connect_buttons(self: &Rc<Self>, change: &gtk::Button, restore: &gtk::Button) {
        self.buttons.replace(vec![change.clone(), restore.clone()]);
        let weak = Rc::downgrade(self);
        change.connect_clicked(move |button| {
            let (Some(list), Some(window)) = (
                weak.upgrade(),
                button.root().and_downcast::<gtk::ApplicationWindow>(),
            ) else {
                return;
            };
            // As XP, from the picture the desktop has, not one picked since.
            let i = list.focused.get();
            let first = own_icons::source(list.pictures[i].own);
            let weak = weak.clone();
            change_icon::open(window.upcast_ref(), first, move |picked| {
                if let Some(list) = weak.upgrade() {
                    list.change(i, Some(picked));
                }
            });
            // The list has the focus once it closes.
            list.area.grab_focus();
            look_default(button, window.upcast_ref());
        });
        let weak = Rc::downgrade(self);
        restore.connect_clicked(move |button| {
            if let Some(list) = weak.upgrade() {
                list.change(list.focused.get(), None);
                list.area.grab_focus();
                if let Some(window) = button.root().and_downcast::<gtk::Window>() {
                    look_default(button, &window);
                }
            }
        });
    }

    /// Show another picture, which OK keeps.
    fn change(&self, i: usize, picked: Option<Picked>) {
        let picture = &self.pictures[i];
        let icon = own_icons::preview(picture.own, picked.as_ref(), ICON_SIZE);
        picture.icon.replace(icon);
        let mut changes = self.changes.borrow_mut();
        changes.retain(|(own, _)| *own != picture.own);
        changes.push((picture.own, picked));
        self.area.queue_draw();
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &cairo::Context) -> Result<(), cairo::Error> {
        // GTK hides the focus again at a click, XP doesn't.
        let window = area.root().and_downcast::<gtk::Window>();
        if window.is_some_and(|w| w.gets_focus_visible()) {
            self.cues.set(true);
        }
        // Its own white, for the focus to invert.
        set_color(cr, WHITE);
        cr.paint()?;
        let layout = area.create_pango_layout(None);
        let left = self.across.value() as i32;
        cr.translate((-left).into(), 0.0);
        let active = area.has_focus();
        for (i, picture) in self.pictures.iter().enumerate() {
            let focused = active && i == self.focused.get();
            let look = if focused && self.selected.get() {
                Look::SELECTED
            } else {
                Look::NORMAL
            };
            let look = Look {
                ground: Ground::Light,
                ..look
            };
            let icon = picture.icon.borrow();
            (picture.placed).draw(cr, &layout, (icon.as_ref(), None), look)?;
            if focused && self.cues.get() {
                let mut rect = picture.placed.label_rect(look.full);
                rect.x -= self.dotted_at.get();
                cr.save()?;
                cr.translate(self.dotted_at.get().into(), 0.0);
                focus_rect(cr, rect)?;
                cr.restore()?;
            }
        }
        Ok(())
    }
}

/// For `winxp-shell --tree`: the list's pictures, if `widget` is it, as `xp.sh probe items` gives
/// them.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    let list = LIST.with_borrow(Weak::upgrade);
    let Some(list) = list.filter(|l| l.area.upcast_ref::<gtk::Widget>() == widget) else {
        return Vec::new();
    };
    let (dx, dy) = (
        origin.0 as i32 - list.across.value() as i32,
        origin.1 as i32,
    );
    (0..)
        .zip(&list.pictures)
        .map(|(i, p)| {
            let label = p.placed.label_rect(true);
            let selected = list.selected.get() && list.focused.get() == i;
            format!(
                "{i} {},{dy} {WIDTH}x{} label {},{} {}x{}{} \"{}\"",
                dx + i as i32 * PITCH,
                label.y + label.height,
                dx + label.x,
                dy + label.y,
                label.width,
                label.height,
                if selected { " selected" } else { "" },
                p.name
            )
        })
        .collect()
}
