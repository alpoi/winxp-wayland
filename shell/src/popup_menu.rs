//! XP's flat popup menus, such as a task button's window menu.
//!
//! Measured against XP's window menu at 800x600 (Tahoma 8): a 1px border and 2px of padding
//! around the items. An item is 21px tall when it has a glyph (Windows sizes it from
//! SM_CYMENUSIZE, 19, plus 2), else 17px; a separator is 9px, its line 3px down and 1px in from
//! each side. Text starts 22px into an item when the menu has glyphs, 17px when not, and is
//! centred vertically as if 15px tall: its 13px line 1px up from the middle. Without
//! accelerators, 21px follow the widest label, the default item's in bold; with them, the
//! accelerators start 23px after it and 19px follow the widest, in the regular font: XP's menu
//! was 154px wide with Maximize in bold, 148px with Restore.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::all_programs::Selection;

/// The glyphs XP draws beside a window menu's items, from its Marlett font.
#[derive(Clone, Copy)]
pub enum Glyph {
    Restore,
    Minimize,
    Maximize,
    Close,
}

impl Glyph {
    /// The glyph's pixels as rectangles (x, y, width, height), from the item's top-left, as XP
    /// draws them in a 21px item.
    fn rects(self) -> &'static [(i32, i32, i32, i32)] {
        match self {
            Glyph::Restore => &[
                (4, 6, 8, 2),
                (4, 8, 1, 1),
                (11, 8, 1, 4),
                (10, 11, 1, 1),
                (2, 9, 8, 2),
                (2, 11, 1, 3),
                (9, 11, 1, 3),
                (2, 14, 8, 1),
            ],
            Glyph::Minimize => &[(3, 13, 7, 2)],
            Glyph::Maximize => &[(2, 5, 10, 2), (2, 7, 1, 7), (11, 7, 1, 7), (2, 14, 10, 1)],
            Glyph::Close => &[
                (3, 6, 2, 1),
                (10, 6, 2, 1),
                (3, 7, 3, 1),
                (9, 7, 3, 1),
                (4, 8, 3, 1),
                (8, 8, 3, 1),
                (5, 9, 5, 1),
                (6, 10, 3, 1),
                (5, 11, 5, 1),
                (4, 12, 3, 1),
                (8, 12, 3, 1),
                (3, 13, 3, 1),
                (9, 13, 3, 1),
                (3, 14, 2, 1),
                (10, 14, 2, 1),
            ],
        }
    }
}

pub struct Item {
    /// The label, its mnemonic after `_`.
    pub label: &'static str,
    pub accel: Option<&'static str>,
    pub glyph: Option<Glyph>,
    pub enabled: bool,
    /// Drawn in bold: what double-clicking would do.
    pub default: bool,
    pub action: Box<dyn Fn()>,
}

pub enum Entry {
    Item(Item),
    Separator,
}

/// Open a menu of `entries` with its bottom-left corner at `x`, `y` in `parent`, as XP opens
/// menus from the taskbar (above the pointer, when there's no room below it).
pub fn popup(parent: &impl IsA<gtk::Widget>, x: f64, y: f64, entries: Vec<Entry>) {
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .autohide(true)
        .position(gtk::PositionType::Top)
        .halign(gtk::Align::Start)
        .css_classes(["xp-menu"])
        .build();
    popover.set_parent(parent);
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });

    let glyphs = entries
        .iter()
        .any(|e| matches!(e, Entry::Item(Item { glyph: Some(_), .. })));
    let accels = entries
        .iter()
        .any(|e| matches!(e, Entry::Item(Item { accel: Some(_), .. })));
    let labels = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let selection = Rc::new(Selection::default());
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("items");
    for entry in entries {
        let item = match entry {
            Entry::Separator => {
                list.append(&gtk::Box::builder().css_classes(["separator"]).build());
                continue;
            }
            Entry::Item(item) => item,
        };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let gutter = gtk::DrawingArea::builder()
            .content_width(if glyphs { 22 } else { 17 })
            .build();
        if let Some(glyph) = item.glyph {
            gutter.set_draw_func(move |area, cr, _, _| {
                let c = area.color();
                cr.set_source_rgba(
                    c.red().into(),
                    c.green().into(),
                    c.blue().into(),
                    c.alpha().into(),
                );
                for &(x, y, w, h) in glyph.rects() {
                    cr.rectangle(x.into(), y.into(), w.into(), h.into());
                }
                let _ = cr.fill();
            });
        }
        row.append(&gutter);
        let label = gtk::Label::builder()
            .label(item.label.replace('_', ""))
            .xalign(0.0)
            .margin_end(if accels { 23 } else { 21 })
            .build();
        labels.add_widget(&label);
        row.append(&label);
        if accels {
            let accel = gtk::Label::builder()
                .label(item.accel.unwrap_or(""))
                .xalign(0.0)
                .margin_end(19)
                .build();
            row.append(&accel);
        }

        let mut classes = vec!["item"];
        if item.glyph.is_some() {
            classes.push("glyph");
        }
        if !item.enabled {
            classes.push("disabled");
        }
        if item.default {
            classes.push("default");
        }
        let button = gtk::Button::builder()
            .child(&row)
            .focusable(false)
            .css_classes(classes)
            .build();
        // XP's taskbar menus take either mouse button.
        let right = gtk::GestureClick::builder().button(3).build();
        right.connect_released(|g, _, _, _| {
            if let Some(b) = g.widget().and_downcast::<gtk::Button>() {
                b.emit_clicked();
            }
        });
        button.add_controller(right);
        let (enabled, action, weak) = (item.enabled, item.action, popover.downgrade());
        button.connect_clicked(move |_| {
            if enabled {
                if let Some(p) = weak.upgrade() {
                    p.popdown();
                }
                action();
            }
        });
        selection.add(&button, item.label);
        list.append(&button);
    }
    popover.set_child(Some(&list));

    // Disabled items can still be selected, as in XP; Enter on them does nothing.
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
            _ => match key.to_unicode().filter(|c| c.is_alphanumeric()) {
                Some(c) => {
                    if let Some(i) = selection.mnemonic(c) {
                        selection.activate(i);
                    }
                }
                None => return glib::Propagation::Proceed,
            },
        }
        glib::Propagation::Stop
    });
    popover.add_controller(keys);
    popover.popup();
}
