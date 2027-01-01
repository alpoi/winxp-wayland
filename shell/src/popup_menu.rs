//! XP's flat popup menus, such as a task button's window menu.
//!
//! Measured against XP's window menu at 800x600 (Tahoma 8): a 1px border and 2px of padding
//! around the items. An item is 21px tall when it has a glyph (Windows sizes it from
//! SM_CYMENUSIZE, 19, plus 2), else 17px; a separator is 9px, its line 3px down and 1px in from
//! each side. Text starts 22px into an item when the menu has glyphs, 17px when not, and is
//! centred vertically as if 15px tall: its 13px line 1px up from the middle. Without
//! accelerators, 21px follow the widest label, the default item's in bold; with them, the
//! accelerators start 23px after it and 19px follow the widest, in the regular font (a default
//! item's too, though drawn in bold, running into those 19px): XP's menu was 154px wide with
//! Maximize in bold, 148px with Restore, 146px with Close. In a menu without glyphs they start
//! only 8px after it: the desktop's with Undo is 158px wide.
//!
//! Context menus (`popup_at`) open at a point as XP's do, and their submenus beside their
//! items, measured against XP's desktop menu (`xp.sh probe items`): a submenu's arrow is a 4x7
//! triangle 6px from the item's right edge, within the 21px after the labels, so it adds no
//! width; a checked item's mark sits in the 17px before the label.
//!
//! Items with icons are drawn as Explorer owner-draws its New submenu's (`xp.sh probe items`):
//! 19px tall, the 16px icon 6px in and 1px down, the text 28px in, centred vertically, and 31px
//! after the widest label; their mnemonics are always underlined, and a selected item's text
//! stays black.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::all_programs::{SHOW_DELAY, Selection};
use crate::tall_menu::{self, Scroller};
use crate::{effects, message_box};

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

/// XP's check mark beside a checked item, as rectangles from a 17px item's top-left.
const CHECK: &[(i32, i32, i32, i32)] = &[
    (10, 6, 1, 1),
    (9, 7, 2, 1),
    (4, 8, 1, 1),
    (8, 8, 3, 1),
    (4, 9, 2, 1),
    (7, 9, 3, 1),
    (4, 10, 5, 1),
    (5, 11, 3, 1),
    (6, 12, 1, 1),
];

/// XP's bullet beside the chosen item of a group, in place of the check mark.
const BULLET: &[(i32, i32, i32, i32)] = &[(6, 5, 4, 1), (5, 6, 6, 4), (6, 10, 4, 1)];

/// XP's submenu arrow, a 4x7 triangle, as rectangles from the start of the 21px that follow
/// the labels, in a 17px item: 6px from the item's right edge.
const ARROW: &[(i32, i32, i32, i32)] =
    &[(11, 4, 1, 7), (12, 5, 1, 5), (13, 6, 1, 3), (14, 7, 1, 1)];

/// Fill `rects`, `dy` lower, in the area's text colour.
pub fn fill(
    area: &gtk::DrawingArea,
    cr: &gtk::cairo::Context,
    rects: &[(i32, i32, i32, i32)],
    dy: i32,
) {
    let c = area.color();
    cr.set_source_rgba(
        c.red().into(),
        c.green().into(),
        c.blue().into(),
        c.alpha().into(),
    );
    for &(x, y, w, h) in rects {
        cr.rectangle(x.into(), (y + dy).into(), w.into(), h.into());
    }
    let _ = cr.fill();
}

pub struct Item {
    /// The label, its mnemonic after `_`; `__` is a `_` itself.
    pub label: String,
    pub accel: Option<&'static str>,
    pub glyph: Option<Glyph>,
    /// A 16px icon before the label, as in Explorer's owner-drawn items.
    pub icon: Option<gio::Icon>,
    /// The room after the label of an item with an icon: 31px in New, 15 in Open With, 25 in Send
    /// To.
    pub icon_room: i32,
    /// Whether it's 22px tall, its icon 3px down, as Send To's, with an icon or room for one.
    pub tall: bool,
    pub enabled: bool,
    /// Drawn in bold: what double-clicking would do.
    pub default: bool,
    /// Drawn with XP's check mark.
    pub checked: bool,
    /// Drawn with XP's bullet, as the chosen one of a group.
    pub bullet: bool,
    /// That bullet 1px further left and up, as in the Open dialog's View Menu.
    pub raised: bool,
    /// The submenu the item opens, with an arrow, instead of doing anything itself.
    pub submenu: Option<Vec<Entry>>,
    pub action: Box<dyn Fn()>,
}

impl Item {
    /// A plain item: no accelerator, glyph or submenu.
    pub fn new(label: impl Into<String>, enabled: bool, action: impl Fn() + 'static) -> Self {
        Item {
            label: label.into(),
            accel: None,
            glyph: None,
            icon: None,
            icon_room: 31,
            tall: false,
            enabled,
            default: false,
            checked: false,
            bullet: false,
            raised: false,
            submenu: None,
            action: Box::new(action),
        }
    }

    /// An item that opens a submenu of `entries`.
    pub fn submenu(label: impl Into<String>, enabled: bool, entries: Vec<Entry>) -> Self {
        Item {
            submenu: Some(entries),
            ..Item::new(label, enabled, || {})
        }
    }
}

pub enum Entry {
    Item(Item),
    Separator,
}

/// A label as it shows, without its `_` markers, and the byte range of its mnemonic.
pub fn parse_label(label: &str) -> (String, Option<(usize, usize)>) {
    let mut text = String::with_capacity(label.len());
    let mut mnemonic = None;
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '_' {
            text.push(c);
        } else if chars.peek() == Some(&'_') {
            text.push(chars.next().unwrap_or('_'));
        } else if let Some(&m) = chars.peek().filter(|_| mnemonic.is_none()) {
            mnemonic = Some((text.len(), text.len() + m.len_utf8()));
        }
    }
    (text, mnemonic)
}

/// Open a menu of `entries` with its bottom-left corner at `x`, `y` in `parent`, as XP opens
/// menus from the taskbar (above the pointer, when there's no room below it).
pub fn popup(parent: &impl IsA<gtk::Widget>, x: f64, y: f64, entries: Vec<Entry>) {
    let menu = build(entries, None, Weak::new(), false);
    menu.popover.set_position(gtk::PositionType::Top);
    menu.popover
        .set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    show(parent.upcast_ref(), menu);
}

/// Open a menu of `entries` at `x`, `y` in `parent` as XP opens a context menu there
/// (TrackPopupMenu): its top-left corner at the point, or its right edge or its bottom there
/// when it would go off the screen. `origin` is `parent`'s top-left corner on the screen. Its
/// submenus open beside their items as XP's do. Opened from the keyboard, it and its submenus
/// underline their mnemonics, as XP's. Returns its popover, which says when it closes.
pub fn popup_at(
    parent: &impl IsA<gtk::Widget>,
    origin: (i32, i32),
    x: f64,
    y: f64,
    entries: Vec<Entry>,
    keyboard: bool,
) -> gtk::Popover {
    let menu = open_at(parent.upcast_ref(), origin, x, y, entries, keyboard);
    menu.popover.clone()
}

/// Open a menu as [popup_at] does from the keyboard, with its first item selected, enabled or
/// not, as XP opens a window's menu from Alt+Space.
pub fn popup_at_selected(
    parent: &impl IsA<gtk::Widget>,
    origin: (i32, i32),
    x: f64,
    y: f64,
    entries: Vec<Entry>,
) {
    let menu = open_at(parent.upcast_ref(), origin, x, y, entries, true);
    menu.selection.select(Some(0));
}

fn open_at(
    parent: &gtk::Widget,
    origin: (i32, i32),
    x: f64,
    y: f64,
    entries: Vec<Entry>,
    keyboard: bool,
) -> Rc<Menu> {
    let menu = build(entries, None, Weak::new(), keyboard);
    menu.popover.set_parent(parent);
    let screen = parent
        .native()
        .and_then(|n| n.surface())
        .and_then(|s| parent.display().monitor_at_surface(&s))
        .map_or((i32::MAX, i32::MAX), |m| {
            let g = m.geometry();
            (g.width(), g.height())
        });
    menu.fit(screen.1);
    let (w, h) = menu.size();
    let (x, y) = (origin.0 + x as i32, origin.1 + y as i32);
    let left = if x + w > screen.0 { x - w } else { x }.max(0);
    let top = top(y, y - h, h, screen.1);
    menu.placed.set(Some((left, top, w, h)));
    menu.screen.set(screen);
    // A rect outside the surface would be clamped into it, so the menu hangs from one inside:
    // below a pixel, moved up onto it, or above its bottom row when it's above the surface.
    let (px, py) = (left - origin.0, top - origin.1);
    if py < 0 {
        menu.popover.set_position(gtk::PositionType::Top);
        menu.popover
            .set_pointing_to(Some(&gdk::Rectangle::new(px, py + h, 1, 1)));
    } else {
        menu.popover
            .set_pointing_to(Some(&gdk::Rectangle::new(px, py, 1, 1)));
        menu.popover.set_offset(0, -1);
    }
    menu.popover.unparent();
    show(parent, menu.clone());
    menu
}

/// The top of a menu `h` tall on a screen `screen` tall: `down` if it fits there, else `up`, else
/// it ends at the screen's bottom.
fn top(down: i32, up: i32, h: i32, screen: i32) -> i32 {
    if down + h <= screen {
        down
    } else if up >= 0 {
        up
    } else {
        (screen - h).max(0)
    }
}

fn show(parent: &gtk::Widget, menu: Rc<Menu>) {
    let popover = menu.popover.clone();
    popover.set_parent(parent);
    // Keeps the menu, and its submenus, until it closes.
    let kept = RefCell::new(Some(menu.clone()));
    popover.connect_closed(move |p| {
        kept.take();
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });

    // Submenus take no grab, so the keyboard stays here: pass keys to the menu it's in.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(&menu);
    keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
        Some(menu) => menu.deepest().key(key),
        None => glib::Propagation::Proceed,
    });
    popover.add_controller(keys);
    // A menu's keys and buttons don't reach its window, which follows them for message boxes.
    // Added last, this sees the keys before the menu takes them.
    message_box::follow_input(&popover);
    popover.popup();
}

/// An item's button, and its submenu.
struct Row {
    button: gtk::Button,
    enabled: bool,
    submenu: Option<Rc<Menu>>,
}

/// What a menu taller than the screen becomes.
enum Tall {
    Columns(Vec<Vec<gtk::Widget>>),
    Scrolls(Rc<Scroller>),
}

/// A menu, open or not, with its submenus' menus.
struct Menu {
    popover: gtk::Popover,
    list: gtk::Box,
    selection: Rc<Selection>,
    rows: Vec<Row>,
    /// The menu it's a submenu of.
    parent: Weak<Menu>,
    /// The row whose submenu is open.
    open: Cell<Option<usize>>,
    /// Opens or closes a submenu once the pointer has rested on an item.
    timer: RefCell<Option<glib::SourceId>>,
    /// Where it is on the screen (x, y, width, height), when `popup_at` placed it.
    placed: Cell<Option<(i32, i32, i32, i32)>>,
    screen: Cell<(i32, i32)>,
    /// Whether it breaks into columns when it's taller than the screen, as Send To, or scrolls.
    breaks: bool,
    tall: RefCell<Option<Tall>>,
}

/// Build a menu of `entries`, and its submenus' menus, parented to their items. `root` is the
/// popover of the menu they open from, which their items close. `underline` underlines every
/// item's mnemonic.
fn build(
    entries: Vec<Entry>,
    root: Option<&glib::WeakRef<gtk::Popover>>,
    parent: Weak<Menu>,
    underline: bool,
) -> Rc<Menu> {
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        // A submenu takes no grab: the keyboard stays with the menu it opens from.
        .autohide(root.is_none())
        .position(gtk::PositionType::Bottom)
        .halign(gtk::Align::Start)
        .css_classes(["xp-menu"])
        .build();
    let root = root.cloned().unwrap_or_else(|| popover.downgrade());

    let glyphs = entries
        .iter()
        .any(|e| matches!(e, Entry::Item(Item { glyph: Some(_), .. })));
    let accels = entries
        .iter()
        .any(|e| matches!(e, Entry::Item(Item { accel: Some(_), .. })));
    let breaks = entries
        .iter()
        .any(|e| matches!(e, Entry::Item(Item { tall: true, .. })));
    let labels = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let selection = Rc::new(Selection::default());
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("items");
    Rc::new_cyclic(|me: &Weak<Menu>| {
        let mut rows = Vec::new();
        for entry in entries {
            let item = match entry {
                Entry::Separator => {
                    list.append(&gtk::Box::builder().css_classes(["separator"]).build());
                    continue;
                }
                Entry::Item(item) => item,
            };
            let index = rows.len();
            // Check marks and arrows sit 2px lower in the taller items with glyphs.
            let dy = if item.glyph.is_some() { 2 } else { 0 };
            // Explorer draws the items with icons itself; others beside them are plain.
            let icons = item.icon.is_some() || item.tall;
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            if icons {
                let image = gtk::Image::builder()
                    .pixel_size(16)
                    .width_request(16)
                    .height_request(16)
                    .margin_start(6)
                    .margin_end(6)
                    .margin_top(if item.tall { 3 } else { 1 })
                    .valign(gtk::Align::Start)
                    .build();
                if let Some(icon) = &item.icon {
                    image.set_from_gicon(icon);
                }
                row.append(&image);
            }
            let gutter = gtk::DrawingArea::builder()
                .content_width(if icons {
                    0
                } else if glyphs {
                    22
                } else {
                    17
                })
                .build();
            let (glyph, checked, bullet) = (item.glyph, item.checked, item.bullet);
            let raised = if item.raised { -1.0 } else { 0.0 };
            if glyph.is_some() || checked || bullet {
                gutter.set_draw_func(move |area, cr, _, _| {
                    if let Some(glyph) = glyph {
                        fill(area, cr, glyph.rects(), 0);
                    }
                    if checked {
                        fill(area, cr, CHECK, dy);
                    }
                    if bullet {
                        cr.translate(raised, raised);
                        fill(area, cr, BULLET, dy);
                    }
                });
            }
            row.append(&gutter);
            let (text, mnemonic) = parse_label(&item.label);
            let label = gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .hexpand(true)
                .build();
            if let Some((start, end)) =
                mnemonic.filter(|_| icons || underline || !effects::set().hide_keys)
            {
                let attrs = pango::AttrList::new();
                let mut underline = pango::AttrInt::new_underline(pango::Underline::Low);
                underline.set_start_index(start as u32);
                underline.set_end_index(end as u32);
                attrs.insert(underline);
                label.set_attributes(Some(&attrs));
            }
            if !icons {
                labels.add_widget(&label);
            }
            row.append(&label);
            if accels {
                // On every label, as the size group counts it.
                label.set_margin_end(if glyphs { 23 } else { 8 });
            }
            if accels && item.submenu.is_none() {
                // XP draws a default item's accelerator in bold too, but leaves it out of the
                // menu's width: the bold one runs into the 19px after the regular one, by the
                // 1px a glyph its simulated bold adds (the stylesheet's letter spacing).
                let text = item.accel.unwrap_or("");
                let bold = if item.default {
                    text.chars().count() as i32
                } else {
                    0
                };
                let accel = gtk::Label::builder()
                    .label(text)
                    .xalign(0.0)
                    .margin_end((19 - bold).max(0))
                    .build();
                row.append(&accel);
            } else {
                let end = gtk::DrawingArea::builder()
                    .content_width(if icons { item.icon_room } else { 21 })
                    .build();
                if item.submenu.is_some() {
                    end.add_css_class("arrow");
                    let dy = if item.tall { 2 } else { dy };
                    // As far from the end in the wider room of an item with an icon.
                    end.set_draw_func(move |area, cr, width, _| {
                        cr.translate(f64::from(width - 21), 0.0);
                        fill(area, cr, ARROW, dy);
                    });
                }
                row.append(&end);
            }

            let mut classes = vec!["item"];
            if item.glyph.is_some() {
                classes.push("glyph");
            }
            if icons {
                classes.push("icon");
            }
            if item.tall {
                classes.push("tall");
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
            // XP's menus take either mouse button.
            let right = gtk::GestureClick::builder().button(3).build();
            right.connect_released(|g, _, _, _| {
                if let Some(b) = g.widget().and_downcast::<gtk::Button>() {
                    b.emit_clicked();
                }
            });
            button.add_controller(right);
            let motion = gtk::EventControllerMotion::new();
            let weak = me.clone();
            motion.connect_enter(move |_, _, _| {
                if let Some(me) = weak.upgrade() {
                    me.hover(index);
                }
            });
            button.add_controller(motion);

            let submenu = item.submenu.map(|entries| {
                let submenu = build(entries, Some(&root), me.clone(), underline);
                submenu.popover.set_parent(&button);
                message_box::follow_input(&submenu.popover);
                let weak = me.clone();
                submenu.popover.connect_closed(move |_| {
                    if let Some(me) = weak.upgrade()
                        && me.open.get() == Some(index)
                    {
                        me.close_submenu();
                    }
                });
                submenu
            });
            let (enabled, opens, action) = (item.enabled, submenu.is_some(), item.action);
            let (weak, root) = (me.clone(), root.clone());
            button.connect_clicked(move |_| {
                if !enabled {
                } else if opens {
                    if let Some(me) = weak.upgrade() {
                        me.open_submenu(index, false);
                    }
                } else {
                    if let Some(p) = root.upgrade() {
                        p.popdown();
                    }
                    action();
                }
            });
            selection.add(&button, &item.label);
            list.append(&button);
            rows.push(Row {
                button,
                enabled,
                submenu,
            });
        }
        popover.set_child(Some(&list));
        Menu {
            popover,
            list,
            selection,
            rows,
            parent,
            open: Cell::new(None),
            timer: RefCell::new(None),
            placed: Cell::new(None),
            screen: Cell::new((i32::MAX, i32::MAX)),
            breaks,
            tall: RefCell::new(None),
        }
    })
}

impl Menu {
    /// What's within its padding: the items, or a scrolling menu's arrows too.
    fn inside(&self) -> gtk::Widget {
        self.popover.child().unwrap_or(self.list.clone().upcast())
    }

    /// Its size on the screen: what's inside, its padding and the border.
    fn size(&self) -> (i32, i32) {
        let inside = self.inside();
        let (_, w, _, _) = inside.measure(gtk::Orientation::Horizontal, -1);
        let (_, h, _, _) = inside.measure(gtk::Orientation::Vertical, w);
        (w + 6, h + 6)
    }

    /// Make it fit a screen `height` tall.
    fn fit(&self, height: i32) {
        if let Some(Tall::Scrolls(scroller)) = &*self.tall.borrow() {
            scroller.show(0);
        }
        if self.tall.borrow().is_some() || self.size().1 <= height {
            return;
        }
        let room = height - 6;
        self.tall.replace(Some(if self.breaks {
            Tall::Columns(tall_menu::columns(&self.list, room))
        } else {
            let scroller = Scroller::new(&self.popover, &self.list, &self.selection, room);
            Tall::Scrolls(scroller)
        }));
    }

    /// Scroll to the selected item.
    fn reveal(&self) {
        if let (Some(Tall::Scrolls(scroller)), Some(i)) =
            (&*self.tall.borrow(), self.selection.selected())
        {
            scroller.reveal(self.rows[i].button.upcast_ref());
        }
    }

    /// The item beside item `i` in the next column, or the one before.
    fn beside(&self, i: usize, right: bool) -> Option<usize> {
        let tall = self.tall.borrow();
        let Some(Tall::Columns(columns)) = &*tall else {
            return None;
        };
        let at = |button: &gtk::Button| {
            columns
                .iter()
                .enumerate()
                .find_map(|(c, items)| Some((c, items.iter().position(|w| w == button)?)))
        };
        let (column, row) = at(&self.rows[i].button)?;
        let column = columns.get(if right {
            column + 1
        } else {
            column.checked_sub(1)?
        })?;
        let to = column.get(row).or(column.last())?;
        self.rows.iter().position(|r| to == &r.button)
    }

    /// The menu the keyboard is in: the deepest open submenu, also when the pointer opened it.
    fn deepest(self: &Rc<Self>) -> Rc<Menu> {
        let child = self.open.get().and_then(|i| self.rows[i].submenu.clone());
        child.map_or_else(|| self.clone(), |c| c.deepest())
    }

    /// Close it and the menus it opened from.
    fn dismiss(&self) {
        match self.parent.upgrade() {
            Some(parent) => parent.dismiss(),
            None => self.popover.popdown(),
        }
    }

    fn key(self: &Rc<Self>, key: gdk::Key) -> glib::Propagation {
        use gtk::gdk::Key;
        let selected = self.selection.selected();
        match key {
            Key::Up | Key::KP_Up | Key::Down | Key::KP_Down => {
                self.selection.step(matches!(key, Key::Down | Key::KP_Down));
                self.reveal();
            }
            Key::Right | Key::KP_Right => {
                if let Some(i) = selected {
                    if self.rows[i].submenu.is_some() {
                        self.open_submenu(i, true);
                    } else if let Some(to) = self.beside(i, true) {
                        self.selection.select(Some(to));
                    }
                }
            }
            Key::Left | Key::KP_Left
                if let Some(to) = selected.and_then(|i| self.beside(i, false)) =>
            {
                self.selection.select(Some(to));
            }
            Key::Left | Key::KP_Left | Key::Escape => match self.parent.upgrade() {
                Some(parent) => parent.close_submenu(),
                None if key == Key::Escape => self.popover.popdown(),
                None => {}
            },
            // Disabled items can still be selected, as in XP; Enter on them does nothing. With
            // none selected it closes the menus.
            Key::Return | Key::KP_Enter | Key::space => match selected {
                Some(i) => self.activate(i),
                None => self.dismiss(),
            },
            _ => match key.to_unicode().filter(|c| c.is_alphanumeric()) {
                Some(c) => {
                    let only = self.selection.mnemonic(c);
                    self.reveal();
                    if let Some(i) = only {
                        self.activate(i);
                    }
                }
                None => return glib::Propagation::Proceed,
            },
        }
        glib::Propagation::Stop
    }

    /// Do what item `i` does, from the keyboard: open its submenu with its first item
    /// selected, or click it.
    fn activate(self: &Rc<Self>, i: usize) {
        if self.rows[i].submenu.is_some() {
            self.open_submenu(i, true);
        } else {
            self.selection.activate(i);
        }
    }

    /// The pointer came onto item `i`: once it has rested there, open the item's submenu, or
    /// close the one that's open, as XP does (MenuShowDelay).
    fn hover(self: &Rc<Self>, i: usize) {
        self.cancel();
        // Coming into a submenu keeps it open, its item selected.
        if let Some(parent) = self.parent.upgrade() {
            parent.cancel();
            parent.selection.select(parent.open.get());
        }
        let opens = self.rows[i].enabled && self.rows[i].submenu.is_some();
        let open = self.open.get();
        if open == Some(i) || (open.is_none() && !opens) {
            return;
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(SHOW_DELAY, move || {
            if let Some(me) = weak.upgrade() {
                me.timer.take();
                me.close_submenu();
                if opens {
                    me.open_submenu(i, false);
                }
            }
        });
        self.timer.replace(Some(id));
    }

    fn cancel(&self) {
        if let Some(id) = self.timer.take() {
            id.remove();
        }
    }

    /// Open item `i`'s submenu, as XP places it: 3px over the menu's right edge and 3px above
    /// the item, or when it wouldn't fit on the screen, over the menu's left edge or with its
    /// bottom 3px below the item, or at the screen's.
    fn open_submenu(self: &Rc<Self>, i: usize, first: bool) {
        self.cancel();
        let row = &self.rows[i];
        let Some(submenu) = row.submenu.clone().filter(|_| row.enabled) else {
            return;
        };
        if self.open.get() != Some(i) {
            self.close_submenu();
            let (Some((mx, my, ..)), Some(at)) = (
                self.placed.get(),
                row.button
                    .compute_point(&self.inside(), &gtk::graphene::Point::new(0.0, 0.0)),
            ) else {
                return;
            };
            let (ix, iy) = (mx + 3 + at.x() as i32, my + 3 + at.y() as i32);
            let screen = self.screen.get();
            submenu.fit(screen.1);
            let (w, h) = submenu.size();
            // The item's right edge: in columns, not the menu's.
            let edge = ix + row.button.width() - 3;
            let right = edge + w <= screen.0;
            let down = iy - 3 + h <= screen.1;
            let x = if right { edge } else { ix - w };
            let up = iy + row.button.height() + 3 - h;
            let y = top(iy - 3, up, h, screen.1);
            submenu.placed.set(Some((x, y, w, h)));
            submenu.screen.set(screen);
            // Anchored at its corner nearest the item, which xdg_positioner needs to be
            // within the menu, and moved from there when it's at the screen's bottom.
            let popover = &submenu.popover;
            popover.set_offset(0, if down { 0 } else { y - up });
            popover.set_position(if right {
                gtk::PositionType::Right
            } else {
                gtk::PositionType::Left
            });
            popover.set_valign(if down {
                gtk::Align::Start
            } else {
                gtk::Align::End
            });
            let rx = if right { x - ix - 1 } else { x + w - ix };
            let ry = if down { y - iy } else { up + h - iy - 1 };
            popover.set_pointing_to(Some(&gdk::Rectangle::new(rx, ry, 1, 1)));
            row.button.add_css_class("open");
            self.open.set(Some(i));
            self.selection.select(Some(i));
            submenu.popover.popup();
        }
        if first {
            submenu.selection.select(None);
            submenu.selection.step(true);
        }
    }

    fn close_submenu(&self) {
        self.cancel();
        let Some(i) = self.open.take() else {
            return;
        };
        self.rows[i].button.remove_css_class("open");
        if let Some(submenu) = &self.rows[i].submenu {
            submenu.close_submenu();
            submenu.selection.select(None);
            submenu.popover.popdown();
        }
    }
}
