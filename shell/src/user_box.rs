//! Run As's combo box of users, comctl32's ComboBoxEx: an edit with the user's icon in it, and a
//! list of names with theirs. It has the GTK theme's combo box's look by its CSS names; GTK's own
//! has no icon in its edit, and a menu for a list.
//!
//! Measured on XP's (scenes `run-as-other`, `run-as-list`): the list is right below the edit, as
//! wide, its rows 16px high. The icon of the edit with the focus, or of the row selected, has a
//! quarter of the selection's colour in it.

use std::cell::Cell;
use std::rc::Rc;

use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::desktop;

/// credui.dll's icon, or the theme's.
const USER: [&str; 2] = ["winxp-user", "avatar-default"];
const HIGHLIGHT: [u8; 3] = [0x31, 0x6A, 0xC5];
const SIZE: i32 = 16;

struct Icons {
    normal: gdk::Texture,
    selected: gdk::Texture,
}

struct List {
    entry: gtk::Entry,
    popover: gtk::Popover,
    /// The user in the edit.
    icon: gtk::Image,
    icons: Option<Icons>,
    names: Vec<String>,
    rows: Vec<(gtk::Box, gtk::Image)>,
    selected: Cell<usize>,
}

/// A combo box `width` by `height`, with the first of `names` in it, and its edit.
pub fn new(names: &[String], (width, height): (i32, i32)) -> (gtk::Widget, gtk::Entry) {
    let entry = gtk::Entry::builder()
        .css_classes(["combo"])
        .hexpand(true)
        .width_chars(1)
        .text(names.first().map_or("", String::as_str))
        .build();
    let button = gtk::Button::builder()
        .css_classes(["combo"])
        .focusable(false)
        .build();
    let edit = gtk::Box::builder().css_name("combobox").build();
    edit.append(&entry);
    edit.append(&button);
    let icon = gtk::Image::builder()
        .pixel_size(SIZE)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .margin_start(3)
        .can_target(false)
        .build();
    let combo = gtk::Overlay::builder().child(&edit).build();
    combo.add_overlay(&icon);
    combo.set_size_request(width, height);

    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let rows = names.iter().map(|name| {
        let icon = gtk::Image::builder().pixel_size(SIZE).build();
        let label = gtk::Label::new(Some(name));
        let row = gtk::Box::builder().css_classes(["row"]).build();
        row.append(&icon);
        row.append(&label);
        column.append(&row);
        (row, icon)
    });
    let rows = rows.collect();
    column.set_size_request(width - 2, -1);
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .position(gtk::PositionType::Bottom)
        .css_classes(["users"])
        .child(&column)
        .build();
    popover.set_parent(&combo);
    combo.connect_destroy({
        let popover = popover.clone();
        move |_| popover.unparent()
    });

    let list = Rc::new(List {
        entry: entry.clone(),
        popover,
        icon,
        icons: icons(),
        names: names.to_vec(),
        rows,
        selected: Cell::new(0),
    });
    list.show();
    list.connect(&combo, &button);
    (combo.upcast(), entry)
}

/// The user's icon, and with a quarter of the selection's colour.
fn icons() -> Option<Icons> {
    let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
    let icon: gio::Icon = gio::ThemedIcon::from_names(&USER).upcast();
    let pixbuf = desktop::pixbuf(&theme, &icon, SIZE)?;
    let pixbuf = pixbuf.add_alpha(false, 0, 0, 0).ok()?;
    let (w, h, stride) = (pixbuf.width(), pixbuf.height(), pixbuf.rowstride());
    let mut bytes = pixbuf.read_pixel_bytes().to_vec();
    for row in bytes.chunks_mut(stride as usize) {
        for pixel in row.as_chunks_mut::<4>().0.iter_mut().take(w as usize) {
            for (channel, light) in pixel.iter_mut().zip(HIGHLIGHT) {
                *channel = ((u16::from(*channel) * 3 + u16::from(light)) / 4) as u8;
            }
        }
    }
    let bytes = glib::Bytes::from_owned(bytes);
    let tinted = Pixbuf::from_bytes(&bytes, Colorspace::Rgb, true, 8, w, h, stride);
    Some(Icons {
        normal: gdk::Texture::for_pixbuf(&pixbuf),
        selected: gdk::Texture::for_pixbuf(&tinted),
    })
}

impl List {
    /// Show what is selected, in the edit or the list, whichever has the focus.
    fn show(&self) {
        let open = self.popover.is_visible();
        let set = |image: &gtk::Image, selected: bool| {
            let icon = self.icons.as_ref().map(|icons| {
                if selected {
                    &icons.selected
                } else {
                    &icons.normal
                }
            });
            image.set_paintable(icon);
        };
        let focused = self.entry.delegate().is_some_and(|text| text.has_focus());
        set(&self.icon, focused && !open);
        for (i, (row, icon)) in self.rows.iter().enumerate() {
            let selected = i == self.selected.get();
            set(icon, selected);
            if selected {
                row.add_css_class("selected");
            } else {
                row.remove_css_class("selected");
            }
        }
    }

    fn open(&self) {
        let text = self.entry.text();
        if let Some(i) = self.names.iter().position(|name| *name == text) {
            self.selected.set(i);
        }
        self.entry.select_region(0, 0);
        self.popover.popup();
    }

    /// Put user `i` in the edit, selected.
    fn choose(&self, i: usize) {
        if let Some(name) = self.names.get(i) {
            self.selected.set(i);
            self.entry.set_text(name);
            self.entry.select_region(0, -1);
            self.show();
        }
    }

    /// F4 and Alt with Up or Down open and close the list; Up and Down choose the next user.
    fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        use gdk::Key;
        let open = self.popover.is_visible();
        let alt = state.contains(gdk::ModifierType::ALT_MASK);
        let i = self.selected.get();
        match key {
            Key::F4 | Key::Up | Key::Down if alt == (key != Key::F4) => {
                if open {
                    self.popover.popdown();
                } else {
                    self.open();
                }
            }
            Key::Up if !alt => self.choose(i.saturating_sub(1)),
            Key::Down if !alt => self.choose((i + 1).min(self.names.len().saturating_sub(1))),
            Key::Return | Key::KP_Enter | Key::Escape if open => self.popover.popdown(),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    fn connect(self: &Rc<Self>, combo: &gtk::Overlay, button: &gtk::Button) {
        // The combo box owns the list, by this handler alone.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed({
            let list = self.clone();
            move |_, key, _, state| list.key(key, state)
        });
        combo.add_controller(keys);
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(list) = weak.upgrade() {
                list.entry.grab_focus();
                list.open();
            }
        });
        let weak = Rc::downgrade(self);
        self.popover.connect_visible_notify(move |popover| {
            if let Some(list) = weak.upgrade() {
                if !popover.is_visible() {
                    list.entry.select_region(0, -1);
                }
                list.show();
            }
        });
        if let Some(text) = self.entry.delegate() {
            let weak = Rc::downgrade(self);
            text.connect_has_focus_notify(move |_| {
                if let Some(list) = weak.upgrade() {
                    list.show();
                }
            });
        }
        for (i, (row, _)) in self.rows.iter().enumerate() {
            let motion = gtk::EventControllerMotion::new();
            let weak = Rc::downgrade(self);
            motion.connect_motion(move |_, _, _| {
                if let Some(list) = weak.upgrade()
                    && list.selected.replace(i) != i
                {
                    list.show();
                }
            });
            row.add_controller(motion);
            let click = gtk::GestureClick::new();
            let weak = Rc::downgrade(self);
            click.connect_released(move |_, _, _, _| {
                if let Some(list) = weak.upgrade() {
                    list.choose(i);
                    list.popover.popdown();
                }
            });
            row.add_controller(click);
        }
    }
}
