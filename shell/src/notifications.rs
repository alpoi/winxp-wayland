//! XP's Customize Notifications dialog (explorer's): each tray icon's behaviour, Hide when
//! inactive, Always hide or Always show, for the icons in the tray now (Current Items) and those
//! seen before (Past Items). OK saves them (tray_icons.rs) and the tray follows at once.
//!
//! Laid out as XP's, each control at its place and size in the 348x390 client area
//! (`xp.sh probe windows`, scene `customize-notifications`), in "MS Shell Dlg", which GDI gives
//! as Microsoft Sans Serif. The list is XP's list view in report view with groups, measured
//! from its pixels: a 20px header, its columns 185 and 124px; a group's header 31px tall, its
//! name 5px down and a line 18px down; items every 18px, 17px tall, the icon at 4px and the name
//! 22px in, cut with "..." to 161px; 12px between groups, and 21px more to scroll after the last.
//! Selecting an item puts a drop-down list of the behaviours over its Behavior cell, 124x21.
//! While the list has the keyboard, the selected item's name is highlighted and its icon
//! blended half with the selection's colour, as XP's image list draws it (ILD_BLEND50).

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::dialogs::close_on_escape;
use crate::tray_icons::{self, Behaviour};
use crate::truncated::Truncated;
use crate::{effects, tray};

const BEHAVIOURS: [(&str, Behaviour); 3] = [
    ("Hide when inactive", Behaviour::Auto),
    ("Always hide", Behaviour::Hide),
    ("Always show", Behaviour::Show),
];

/// The list's columns, and the items' layout in it.
const NAME_WIDTH: i32 = 185;
const BEHAVIOUR_WIDTH: i32 = 124;
const GROUP_HEADER: i32 = 31;
const GROUP_GAP: i32 = 12;
const ITEM_PITCH: i32 = 18;
const ITEM_HEIGHT: i32 = 17;
/// Room to scroll past the last item.
const END: i32 = 21;
/// The list's inside, between its border and the scroll bar.
const VIEW_WIDTH: i32 = 309;
const VIEW_HEIGHT: i32 = 204;
const HEADER_HEIGHT: i32 = 20;

thread_local! {
    static OPEN: glib::WeakRef<gtk::ApplicationWindow> = glib::WeakRef::new();
}

/// The selection's colour, COLOR_HIGHLIGHT.
const HIGHLIGHT: [u8; 3] = [0x31, 0x6A, 0xC5];

struct Row {
    id: String,
    top: i32,
    image: gtk::Image,
    icon: Option<gdk::Paintable>,
    blended: Option<gdk::Paintable>,
    behaviour: Cell<Behaviour>,
    highlight: gtk::Box,
    name: Truncated,
    behaviour_label: gtk::Label,
}

struct Dialog {
    rows: Vec<Row>,
    items: gtk::Fixed,
    dropdown: gtk::DropDown,
    adjustment: gtk::Adjustment,
    selected: Cell<Option<usize>>,
    /// The drop-down is being set to the selected row's behaviour, not by the user.
    updating: Cell<bool>,
}

/// Open the dialog over Taskbar and Start Menu Properties (properties.rs), which it keeps from
/// the user until it closes, as XP's; or bring it forward if it's open.
pub fn customize(app: &gtk::Application, parent: &gtk::Window) {
    if let Some(window) = OPEN.with(|open| open.upgrade()) {
        window.present();
        return;
    }
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Customize Notifications")
        .resizable(false)
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .build();
    window.add_css_class("customize-notifications");
    window.set_mnemonics_visible(!effects::set().hide_keys);
    OPEN.with(|open| open.set(Some(&window)));

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(348, 390);
    // Broken where XP wraps it in its 330px: a wrapping label would make the layout as tall as
    // the label is at its narrowest.
    let label = |text: &str, x: f64, y: f64| {
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .yalign(0.0)
            .build();
        fixed.put(&label, x, y);
    };
    label(
        "Windows displays icons for active and urgent notifications, and hides\n\
         inactive ones. You can change this behavior for items in the list\n\
         below.",
        9.0,
        10.0,
    );
    label(
        "Select an item, then choose its notification behavior:",
        9.0,
        65.0,
    );

    let (list, dialog) = list();
    fixed.put(&list, 9.0, 81.0);

    let button = |label: &str, x: f64, y: f64, width: i32| {
        let button = gtk::Button::with_mnemonic(label);
        button.set_size_request(width, 23);
        fixed.put(&button, x, y);
        button
    };
    let restore = button("_Restore Defaults", 246.0, 306.0, 93);
    let ok = button("OK", 183.0, 358.0, 75);
    let cancel = button("Cancel", 264.0, 358.0, 75);

    restore.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.restore_defaults()
    });
    ok.connect_clicked({
        let (window, dialog) = (window.downgrade(), dialog.clone());
        move |_| {
            let behaviours: Vec<_> = dialog
                .rows
                .iter()
                .map(|row| (row.id.clone(), row.behaviour.get()))
                .collect();
            tray_icons::set_behaviours(&behaviours);
            tray::behaviours_changed();
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    });
    cancel.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    });
    close_on_escape(&window);

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    window.present();
    dialog.items.grab_focus();
}

/// The list, in its border: the header, the items, and the scroll bar beside both.
fn list() -> (gtk::Widget, Rc<Dialog>) {
    let current = tray::current();
    let past: Vec<_> = tray_icons::known()
        .into_iter()
        .rev()
        .filter(|known| !current.iter().any(|c| c.id == known.id))
        .collect();
    let behaviour_of = |id: &str| {
        tray_icons::known()
            .into_iter()
            .find(|known| known.id == id)
            .map_or(Behaviour::Auto, |known| known.behaviour)
    };

    let items = gtk::Fixed::builder()
        .css_classes(["items"])
        .focusable(true)
        .build();
    let mut rows = Vec::new();
    let mut top = 0;
    let mut group =
        |title: &str, entries: Vec<(String, String, Option<gdk::Paintable>, Behaviour)>| {
            if entries.is_empty() {
                return;
            }
            if top > 0 {
                top += GROUP_GAP;
            }
            let label = gtk::Label::builder()
                .label(title)
                .css_classes(["group"])
                .build();
            items.put(&label, 14.0, f64::from(top + 3));
            let line = gtk::Box::builder()
                .css_classes(["group-line"])
                .width_request(300)
                .height_request(1)
                .build();
            items.put(&line, 0.0, f64::from(top + 18));
            top += GROUP_HEADER;
            for (id, name, icon, behaviour) in entries {
                let highlight = gtk::Box::builder()
                    .css_classes(["highlight"])
                    .width_request(NAME_WIDTH - 20)
                    .height_request(ITEM_HEIGHT)
                    .visible(false)
                    .build();
                items.put(&highlight, 20.0, f64::from(top));
                let image = gtk::Image::builder().pixel_size(16).build();
                image.set_paintable(icon.as_ref());
                items.put(&image, 4.0, f64::from(top));
                let blended = icon.as_ref().and_then(blend);
                let name_label = Truncated::new();
                name_label.set_text(&name);
                name_label.set_size_request(161, ITEM_HEIGHT);
                items.put(&name_label, 22.0, f64::from(top + 2));
                let behaviour_label = gtk::Label::builder()
                    .label(text_of(behaviour))
                    .xalign(0.0)
                    .build();
                items.put(
                    &behaviour_label,
                    f64::from(NAME_WIDTH + 6),
                    f64::from(top + 2),
                );
                rows.push(Row {
                    id,
                    top,
                    image,
                    icon,
                    blended,
                    behaviour: Cell::new(behaviour),
                    highlight,
                    name: name_label,
                    behaviour_label,
                });
                top += ITEM_PITCH;
            }
        };
    group(
        "Current Items",
        current
            .into_iter()
            .map(|c| {
                let behaviour = behaviour_of(&c.id);
                (c.id, c.name, c.icon, behaviour)
            })
            .collect(),
    );
    group(
        "Past Items",
        past.into_iter()
            .map(|known| {
                let icon = gdk::Texture::from_filename(tray_icons::image_path(&known.id))
                    .ok()
                    .map(Cast::upcast);
                let name = known.name.unwrap_or_else(|| known.id.clone());
                (known.id, name, icon, known.behaviour)
            })
            .collect(),
    );
    items.set_size_request(VIEW_WIDTH, top + END);

    let names = BEHAVIOURS.map(|(text, _)| text);
    let dropdown = gtk::DropDown::from_strings(&names);
    dropdown.set_size_request(BEHAVIOUR_WIDTH, 21);
    dropdown.set_visible(false);
    without_scroll_bar(&dropdown);
    items.put(&dropdown, f64::from(NAME_WIDTH), 0.0);

    let scrolled = gtk::ScrolledWindow::builder()
        .child(&items)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::External)
        .width_request(VIEW_WIDTH)
        .height_request(VIEW_HEIGHT - HEADER_HEIGHT)
        .build();
    let adjustment = scrolled.vadjustment();
    let scrollbar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&adjustment));
    // As XP's, only when there's more than fits.
    adjustment.connect_changed({
        let scrollbar = scrollbar.downgrade();
        move |a| {
            if let Some(s) = scrollbar.upgrade() {
                s.set_visible(a.upper() > a.page_size());
            }
        }
    });

    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.append(&header());
    column.append(&scrolled);
    column.set_hexpand(true);
    let inside = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inside.append(&column);
    inside.append(&scrollbar);
    let frame = gtk::Box::builder()
        .css_classes(["notifications-list"])
        .width_request(330)
        .height_request(208)
        .overflow(gtk::Overflow::Hidden)
        .build();
    frame.append(&inside);

    let dialog = Rc::new(Dialog {
        rows,
        items,
        dropdown,
        adjustment,
        selected: Cell::new(None),
        updating: Cell::new(false),
    });
    dialog.connect();
    (frame.upcast(), dialog)
}

/// GTK makes a drop-down's list at least as tall as its scroll bar can be, 42px with XP's
/// arrows, though the three behaviours fit in 39: so it has none.
pub fn without_scroll_bar(dropdown: &gtk::DropDown) {
    let mut widgets = vec![dropdown.clone().upcast::<gtk::Widget>()];
    while let Some(widget) = widgets.pop() {
        if let Some(scrolled) = widget.downcast_ref::<gtk::ScrolledWindow>() {
            scrolled.set_vscrollbar_policy(gtk::PolicyType::Never);
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            widgets.push(c);
        }
    }
}

/// The list's header: Name and Behavior, as Luna's header items, each with its divider at its
/// right edge.
fn header() -> gtk::Widget {
    let header = gtk::Fixed::builder()
        .css_classes(["header"])
        .width_request(VIEW_WIDTH)
        .height_request(HEADER_HEIGHT)
        .overflow(gtk::Overflow::Hidden)
        .build();
    let mut x = 0;
    for (title, width) in [("Name", NAME_WIDTH), ("Behavior", BEHAVIOUR_WIDTH)] {
        let label = gtk::Label::new(Some(title));
        header.put(&label, f64::from(x + 9), 3.0);
        let divider = gtk::Box::builder()
            .css_classes(["divider"])
            .width_request(2)
            .height_request(13)
            .build();
        header.put(&divider, f64::from(x + width - 2), 3.0);
        x += width;
    }
    header.upcast()
}

/// `icon` blended half with the selection's colour, as XP's selected icons measure: where its
/// mask is opaque (alpha over 128), each premultiplied channel becomes (c + h + 1) / 2, its
/// alpha kept, so it may come out brighter than its alpha allows; elsewhere it's as it was.
fn blend(icon: &gdk::Paintable) -> Option<gdk::Paintable> {
    let texture = tray::texture16(icon)?;
    let mut downloader = gdk::TextureDownloader::new(&texture);
    let format = gdk::MemoryFormat::R8g8b8a8Premultiplied;
    downloader.set_format(format);
    let (bytes, stride) = downloader.download_bytes();
    let mut pixels = bytes.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if pixel[3] <= 128 {
            continue;
        }
        for (c, h) in pixel.iter_mut().zip(HIGHLIGHT) {
            *c = (u16::from(*c) + u16::from(h)).div_ceil(2) as u8;
        }
    }
    let texture = gdk::MemoryTexture::new(
        texture.width(),
        texture.height(),
        format,
        &glib::Bytes::from_owned(pixels),
        stride,
    );
    Some(texture.upcast())
}

fn text_of(behaviour: Behaviour) -> &'static str {
    BEHAVIOURS
        .iter()
        .find(|(_, b)| *b == behaviour)
        .map_or("", |(text, _)| text)
}

impl Dialog {
    fn connect(self: &Rc<Self>) {
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |_, _, _, y| {
            if let Some(dialog) = weak.upgrade() {
                dialog.items.grab_focus();
                if let Some(index) = dialog.row_at(y as i32) {
                    dialog.select(index);
                }
            }
        });
        self.items.add_controller(click);

        // XP shows the selection only while the list has the keyboard: the list itself, not
        // the drop-down in it.
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_is_focus_notify(move |focus| {
            if let Some(dialog) = weak.upgrade() {
                if focus.is_focus() {
                    dialog.items.add_css_class("focused");
                } else {
                    dialog.items.remove_css_class("focused");
                }
                dialog.show_selection();
            }
        });
        self.items.add_controller(focus);

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(dialog) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let last = dialog.rows.len().saturating_sub(1);
            let index = match (key, dialog.selected.get()) {
                _ if dialog.rows.is_empty() => return glib::Propagation::Proceed,
                (gdk::Key::Up, Some(i)) => i.saturating_sub(1),
                (gdk::Key::Down, Some(i)) => (i + 1).min(last),
                (gdk::Key::Up | gdk::Key::Down | gdk::Key::Home, _) => 0,
                (gdk::Key::End, _) => last,
                _ => return glib::Propagation::Proceed,
            };
            dialog.select(index);
            glib::Propagation::Stop
        });
        self.items.add_controller(keys);

        let weak = Rc::downgrade(self);
        self.dropdown.connect_selected_notify(move |dropdown| {
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            if dialog.updating.get() {
                return;
            }
            let (Some(index), Some((_, behaviour))) = (
                dialog.selected.get(),
                BEHAVIOURS.get(dropdown.selected() as usize),
            ) else {
                return;
            };
            dialog.set_behaviour(&dialog.rows[index], *behaviour);
        });
    }

    fn row_at(&self, y: i32) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| (row.top..row.top + ITEM_HEIGHT).contains(&y))
    }

    /// Draw the selected row as selected, while the list has the keyboard.
    fn show_selection(&self) {
        let focused = self.items.has_css_class("focused");
        for (i, row) in self.rows.iter().enumerate() {
            let selected = self.selected.get() == Some(i);
            row.highlight.set_visible(selected);
            if selected {
                row.name.add_css_class("selected");
            } else {
                row.name.remove_css_class("selected");
            }
            let icon = if selected && focused {
                &row.blended
            } else {
                &row.icon
            };
            row.image.set_paintable(icon.as_ref());
        }
    }

    fn select(&self, index: usize) {
        self.selected.set(Some(index));
        self.show_selection();
        let row = &self.rows[index];
        self.updating.set(true);
        let position = BEHAVIOURS
            .iter()
            .position(|(_, b)| *b == row.behaviour.get())
            .unwrap_or(0);
        self.dropdown.set_selected(position as u32);
        self.updating.set(false);
        self.items
            .move_(&self.dropdown, f64::from(NAME_WIDTH), f64::from(row.top));
        self.dropdown.set_visible(true);
        // Scrolled into view, as XP's list does for the keyboard.
        let a = &self.adjustment;
        let (top, bottom) = (f64::from(row.top), f64::from(row.top + ITEM_HEIGHT));
        if top < a.value() {
            a.set_value(top);
        } else if bottom > a.value() + a.page_size() {
            a.set_value(bottom - a.page_size());
        }
    }

    fn set_behaviour(&self, row: &Row, behaviour: Behaviour) {
        row.behaviour.set(behaviour);
        row.behaviour_label.set_label(text_of(behaviour));
    }

    /// Restore Defaults: every icon hides when inactive, once OK is pressed.
    fn restore_defaults(&self) {
        for row in &self.rows {
            self.set_behaviour(row, Behaviour::Auto);
        }
        self.updating.set(true);
        self.dropdown.set_selected(0);
        self.updating.set(false);
    }
}
