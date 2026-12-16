//! A task group's menu: its windows, as XP lists them above a group's button when the task list
//! has grouped them.
//!
//! Measured against XP at 800x600 ([TaskBandGroupMenu::Toolbar], Tahoma 8, white): the menu's
//! bottom-left corner is the button's top-left, and the newest window is at the top. Items are
//! 26px tall and span the menu, frame included; the 16px icon sits at 10,4 and the text 35px
//! in. The menu is 35px plus the widest title plus 22px wide, at least 169px (a 160px button
//! and the toolbar's ContentMargins of 9) and at most 305px. A title too long for that is cut
//! with "..." to fit 30px short of the menu's right edge, so it runs over the frame.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::all_programs::Selection;
use crate::luna;
use crate::stretched::Stretched;
use crate::tiled::Tiled;
use crate::truncated::Truncated;

const ITEM_HEIGHT: i32 = 26;
const TEXT_X: i32 = 35;
const MIN_WIDTH: i32 = 169;
const MAX_WIDTH: i32 = 305;

pub struct Entry {
    pub icon: gio::Icon,
    pub title: String,
    pub action: Box<dyn Fn()>,
}

/// Open the menu of `entries`, top to bottom, above `button`. `on_closed` runs when it closes.
pub fn popup(button: &impl IsA<gtk::Widget>, entries: Vec<Entry>, on_closed: impl Fn() + 'static) {
    let frames = luna::group_menu_frames().map(Rc::new);
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .autohide(true)
        .position(gtk::PositionType::Top)
        .halign(gtk::Align::Start)
        .css_classes(["group-menu"])
        .build();
    if frames.is_some() {
        popover.add_css_class("luna");
    }
    popover.set_parent(button);
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(0, 0, 1, 1)));
    popover.connect_closed(move |p| {
        on_closed();
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });

    let widest = entries
        .iter()
        .map(|e| button.create_pango_layout(Some(&e.title)).pixel_size().0)
        .max()
        .unwrap_or(0);
    let width = (TEXT_X + widest + 22).clamp(MIN_WIDTH, MAX_WIDTH);
    let height = ITEM_HEIGHT * entries.len() as i32;

    let root = gtk::Overlay::new();
    let frame: gtk::Widget = match &frames {
        Some(f) => Tiled::new(f.menu.clone(), 3, 3, 3, 3).upcast(),
        None => gtk::Box::builder().css_classes(["frame"]).build().upcast(),
    };
    frame.set_size_request(width, height);
    root.set_child(Some(&frame));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_overlay(&list);

    let selection = Rc::new(Selection::default());
    for entry in entries {
        let item = item(&entry, width, frames.clone());
        let (action, weak) = (entry.action, popover.downgrade());
        item.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.popdown();
            }
            action();
        });
        selection.add(&item, &entry.title);
        list.append(&item);
    }
    popover.set_child(Some(&root));

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        match key {
            Key::Up | Key::KP_Up => selection.step(false),
            Key::Down | Key::KP_Down => selection.step(true),
            Key::Return | Key::KP_Enter | Key::space => {
                if let Some(i) = selection.selected() {
                    selection.activate(i);
                }
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    popover.add_controller(keys);
    popover.popup();
}

fn item(entry: &Entry, width: i32, frames: Option<Rc<luna::GroupMenuFrames>>) -> gtk::Button {
    let overlay = gtk::Overlay::new();
    overlay.set_size_request(width, ITEM_HEIGHT);
    let back = frames.map(|frames| {
        let back = Stretched::new(frames.hot.clone());
        back.set_slices(3, 3);
        back.set_visible(false);
        overlay.add_overlay(&back);
        (back, frames)
    });
    let icon = gtk::Image::builder()
        .gicon(&entry.icon)
        .pixel_size(16)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_start(10)
        .margin_top(4)
        .build();
    overlay.add_overlay(&icon);
    let label = Truncated::new();
    label.set_text(&entry.title);
    label.set_overhang(5);
    label.set_margin_start(TEXT_X);
    label.set_valign(gtk::Align::Start);
    overlay.add_overlay(&label);

    let button = gtk::Button::builder()
        .child(&overlay)
        .focusable(false)
        .css_classes(["item"])
        .build();
    // XP's menu bands take either mouse button.
    let right = gtk::GestureClick::builder().button(3).build();
    right.connect_released(|g, _, _, _| {
        if let Some(b) = g.widget().and_downcast::<gtk::Button>() {
            b.emit_clicked();
        }
    });
    button.add_controller(right);
    if let Some((back, frames)) = back {
        let show = move |button: &gtk::Button| {
            let pressed = button.state_flags().contains(gtk::StateFlags::ACTIVE);
            back.set_texture(if pressed {
                &frames.pressed
            } else {
                &frames.hot
            });
            back.set_visible(pressed || button.has_css_class("selected"));
        };
        let show = Rc::new(show);
        button.connect_state_flags_changed({
            let show = show.clone();
            move |b, _| show(b)
        });
        button.connect_notify_local(Some("css-classes"), move |b, _| show(b));
    }
    button
}
