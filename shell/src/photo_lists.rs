//! The Photo Printing Wizard's lists (photo_wizard.rs): the pictures, each with a check box in its
//! corner, and the layouts in groups. comctl32's list views, which GTK has none like: their
//! places are `xp.sh probe items`' (scenes `photo-select`, `photo-layout*`).

use std::cell::{Cell, RefCell};
use std::fmt::Write;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib, pango};

use crate::browse::{COMMAND, FACE, HIGHLIGHT, WHITE, set_color};
use crate::desktop_icon::{Rect, focus_rect};
use crate::photo_layouts::{Layout, Picture};
use crate::{luna, message_box};

/// From one picture to the next, and in its cell the picture's square, and the check box and the
/// white around it in the square's corner.
const CELL: (i32, i32) = (128, 141);
const SQUARE: Rect = Rect {
    x: 4,
    y: 2,
    width: 120,
    height: 120,
};
const CORNER: i32 = 16;
const CHECK: i32 = 13;

/// Of a layout: its height and the gap below it, its thumbnail, and its text's left and lines.
const ITEM: i32 = 66;
const GAP: i32 = 4;
const ITEM_X: i32 = 14;
const THUMBNAIL: (i32, i32, i32, i32) = (2, 2, 48, 62);
const TEXT_X: i32 = 54;
const LINE: i32 = 13;
const LABEL: i32 = 158;
/// Of a group: from its top to its first layout, its title and the line below that, and from its
/// last layout to the next group.
const GROUP: i32 = 33;
const TITLE: (i32, i32) = (14, 3);
const RULE_Y: i32 = 18;
const GROUP_GAP: i32 = 14;
const RULE: [u32; 2] = [0x3C_95FF, 0xCC_E3FF];
const GREY: u32 = 0x80_8080;

thread_local! {
    /// The lists of the last wizard opened, for `tree_items`.
    static OPEN: RefCell<(Weak<Pictures>, Weak<Layouts>)> = RefCell::default();
}

/// A list's area, how far it's scrolled, and who wants to know of a change.
struct View {
    area: gtk::DrawingArea,
    vertical: gtk::Adjustment,
    cues: Cell<bool>,
    changed: RefCell<Option<Box<dyn Fn()>>>,
}

impl View {
    fn new() -> Self {
        View {
            area: gtk::DrawingArea::builder()
                .css_classes(["list"])
                .focusable(true)
                .hexpand(true)
                .vexpand(true)
                .build(),
            vertical: gtk::Adjustment::new(0.0, 0.0, 0.0, 1.0, 0.0, 0.0),
            cues: Cell::new(message_box::by_keyboard()),
            changed: RefCell::default(),
        }
    }

    /// It in its edge, with its scroll bar when there's more than fits.
    fn framed(&self, (width, height): (i32, i32)) -> gtk::Box {
        let bar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&self.vertical));
        bar.set_visible(false);
        let view = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        view.add_css_class("view");
        view.set_overflow(gtk::Overflow::Hidden);
        view.set_size_request(width, height);
        view.append(&self.area);
        view.append(&bar);
        self.vertical
            .connect_changed(move |a| bar.set_visible(a.upper() > a.page_size()));
        view
    }

    fn top(&self) -> i32 {
        self.vertical.value() as i32
    }

    /// Fit the scroll bar to a list `height` tall.
    fn update_bar(&self, height: i32) {
        let page = self.area.height();
        if page > 0 {
            let most = f64::from((height - page).max(0));
            let value = self.vertical.value().min(most);
            let (upper, page) = (f64::from(height.max(page)), f64::from(page));
            self.vertical.configure(value, 0.0, upper, 13.0, page, page);
        }
    }

    /// Scroll as little as brings `from..to` into view.
    fn bring_in(&self, from: i32, to: i32) {
        let page = self.area.height();
        if page > 0 {
            let top = self.top().max(to - page).min(from);
            self.vertical.set_value(top.into());
        }
    }

    fn changed(&self) {
        self.area.queue_draw();
        if let Some(changed) = &*self.changed.borrow() {
            changed();
        }
    }

    /// The focus' dots, which stay where the screen has them as the list scrolls.
    fn draw_focus(&self, cr: &cairo::Context, r: Rect) -> Result<(), cairo::Error> {
        if !self.cues.get() {
            return Ok(());
        }
        let top = self.top();
        cr.save()?;
        cr.translate(0.0, top.into());
        focus_rect(cr, Rect { y: r.y - top, ..r })?;
        cr.restore()
    }

    /// Whether it has the keyboard.
    fn is_active(&self) -> bool {
        let window = self.area.root().and_downcast::<gtk::Window>();
        self.area.has_focus() && window.is_some_and(|w| w.is_active())
    }
}

/// What the two lists do alike with the pointer and the keyboard.
trait List: 'static {
    fn view(&self) -> &View;
    fn height(&self) -> i32;
    fn draw(&self, cr: &cairo::Context, width: i32, height: i32) -> Result<(), cairo::Error>;
    /// A press, on the list however far it's scrolled.
    fn pressed(&self, x: i32, y: i32);
    /// Whether a key did something.
    fn key(&self, key: gdk::Key) -> bool;
}

fn connect<L: List>(list: &Rc<L>) {
    let View { area, vertical, .. } = list.view();
    let weak = Rc::downgrade(list);
    area.set_draw_func(move |_, cr, width, height| {
        if let Some(list) = weak.upgrade()
            && let Err(e) = list.draw(cr, width, height)
        {
            log!("cannot draw a list: {e}");
        }
    });
    let weak = Rc::downgrade(list);
    area.connect_resize(move |_, _, _| {
        if let Some(list) = weak.upgrade() {
            list.view().update_bar(list.height());
        }
    });
    vertical.connect_value_changed({
        let area = area.downgrade();
        move |adjustment| {
            let whole = adjustment.value().round();
            if whole != adjustment.value() {
                adjustment.set_value(whole);
            } else if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        }
    });
    area.connect_has_focus_notify(|area| area.queue_draw());
    area.connect_root_notify(|area| {
        if let Some(window) = area.root().and_downcast::<gtk::Window>() {
            let area = area.downgrade();
            window.connect_is_active_notify(move |_| {
                if let Some(area) = area.upgrade() {
                    area.queue_draw();
                }
            });
        }
    });
    let press = gtk::GestureClick::new();
    let weak = Rc::downgrade(list);
    press.connect_pressed(move |_, _, x, y| {
        if let Some(list) = weak.upgrade() {
            list.view().area.grab_focus();
            list.pressed(x as i32, y as i32 + list.view().top());
        }
    });
    area.add_controller(press);
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.connect_scroll({
        let vertical = vertical.clone();
        move |_, _, notches| {
            vertical.set_value(vertical.value() + (notches * 39.0).round());
            glib::Propagation::Stop
        }
    });
    area.add_controller(scroll);
    let keys = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(list);
    keys.connect_key_pressed(move |_, key, _, mods| match weak.upgrade() {
        Some(list) if !mods.intersects(COMMAND) && list.key(key) => {
            list.view().cues.set(true);
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
    area.add_controller(keys);
}

fn fill_rect(cr: &cairo::Context, rgb: u32, r: Rect) -> Result<(), cairo::Error> {
    set_color(cr, rgb);
    cr.rectangle(r.x.into(), r.y.into(), r.width.into(), r.height.into());
    cr.fill()
}

/// A rectangle's edge, `thick` wide, inside it.
fn edge(cr: &cairo::Context, rgb: u32, r: Rect, thick: i32) -> Result<(), cairo::Error> {
    set_color(cr, rgb);
    let half = f64::from(thick) / 2.0;
    cr.set_line_width(thick.into());
    cr.rectangle(
        f64::from(r.x) + half,
        f64::from(r.y) + half,
        (r.width - thick).into(),
        (r.height - thick).into(),
    );
    cr.stroke()
}

fn around(r: Rect, by: i32) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        width: r.width + 2 * by,
        height: r.height + 2 * by,
    }
}

struct Tile {
    path: PathBuf,
    picture: Rc<Picture>,
    chosen: Cell<bool>,
}

/// The pictures, and which are chosen to be printed.
pub struct Pictures {
    view: View,
    tiles: RefCell<Vec<Tile>>,
    selected: Cell<usize>,
    /// Without the bitmaps it draws its own.
    checks: Option<[Pixbuf; 2]>,
}

impl Pictures {
    pub fn new() -> Rc<Self> {
        let pictures = Rc::new(Pictures {
            view: View::new(),
            tiles: RefCell::default(),
            selected: Cell::new(0),
            checks: luna::check_boxes(CHECK),
        });
        connect(&pictures);
        OPEN.with(|open| open.borrow_mut().0 = Rc::downgrade(&pictures));
        pictures
    }

    pub fn view(&self, size: (i32, i32)) -> gtk::Box {
        self.view.framed(size)
    }

    pub fn area(&self) -> &gtk::DrawingArea {
        &self.view.area
    }

    /// Have `changed` run whenever other pictures are chosen.
    pub fn connect_changed(&self, changed: impl Fn() + 'static) {
        self.view.changed.replace(Some(Box::new(changed)));
    }

    pub fn add(&self, path: PathBuf, picture: Picture) {
        self.tiles.borrow_mut().push(Tile {
            path,
            picture: Rc::new(picture),
            chosen: Cell::new(true),
        });
        self.view.update_bar(self.height());
        self.view.changed();
    }

    pub fn choose_all(&self, chosen: bool) {
        for tile in &*self.tiles.borrow() {
            tile.chosen.set(chosen);
        }
        self.view.changed();
    }

    pub fn len(&self) -> usize {
        self.tiles.borrow().len()
    }

    pub fn any_chosen(&self) -> bool {
        self.tiles.borrow().iter().any(|t| t.chosen.get())
    }

    pub fn all_chosen(&self) -> bool {
        self.tiles.borrow().iter().all(|t| t.chosen.get())
    }

    pub fn chosen(&self) -> Vec<(PathBuf, Rc<Picture>)> {
        let tiles = self.tiles.borrow();
        let chosen = tiles.iter().filter(|t| t.chosen.get());
        chosen
            .map(|t| (t.path.clone(), t.picture.clone()))
            .collect()
    }

    fn columns(&self) -> usize {
        (self.view.area.width() / CELL.0).max(1) as usize
    }

    /// The square of a picture.
    fn square(&self, i: usize) -> Rect {
        let columns = self.columns();
        Rect {
            x: SQUARE.x + (i % columns) as i32 * CELL.0,
            y: SQUARE.y + (i / columns) as i32 * CELL.1,
            ..SQUARE
        }
    }

    fn toggle(&self, i: usize) {
        if let Some(tile) = self.tiles.borrow().get(i) {
            tile.chosen.set(!tile.chosen.get());
        }
        self.view.changed();
    }

    fn select(&self, i: usize) {
        if i < self.tiles.borrow().len() {
            self.selected.set(i);
            let square = self.square(i);
            self.view
                .bring_in(square.y - SQUARE.y, square.y - SQUARE.y + CELL.1);
            self.view.area.queue_draw();
        }
    }

    fn draw_check(
        &self,
        cr: &cairo::Context,
        x: i32,
        y: i32,
        on: bool,
    ) -> Result<(), cairo::Error> {
        if let Some(checks) = &self.checks {
            cr.set_source_pixbuf(&checks[usize::from(on)], x.into(), y.into());
            return cr.paint();
        }
        let r = Rect {
            x,
            y,
            width: CHECK,
            height: CHECK,
        };
        edge(cr, 0x1C_5180, r, 1)?;
        if on {
            set_color(cr, 0x21_A121);
            cr.set_line_width(2.0);
            let (x, y) = (f64::from(x), f64::from(y));
            cr.move_to(x + 3.0, y + 6.0);
            cr.line_to(x + 5.5, y + 8.5);
            cr.line_to(x + 10.0, y + 4.0);
            cr.stroke()?;
        }
        Ok(())
    }
}

impl List for Pictures {
    fn view(&self) -> &View {
        &self.view
    }

    fn height(&self) -> i32 {
        self.tiles.borrow().len().div_ceil(self.columns()) as i32 * CELL.1
    }

    fn draw(&self, cr: &cairo::Context, _: i32, _: i32) -> Result<(), cairo::Error> {
        set_color(cr, WHITE);
        cr.paint()?;
        cr.translate(0.0, (-self.view.top()).into());
        let active = self.view.is_active();
        for (i, tile) in self.tiles.borrow().iter().enumerate() {
            let square = self.square(i);
            let pixbuf = &tile.picture.pixbuf;
            let (width, height) = (f64::from(pixbuf.width()), f64::from(pixbuf.height()));
            let scale = f64::from(square.width) / width.max(height);
            cr.save()?;
            cr.translate(
                f64::from(square.x) + ((f64::from(square.width) - width * scale) / 2.0).round(),
                f64::from(square.y) + ((f64::from(square.height) - height * scale) / 2.0).round(),
            );
            cr.scale(scale, scale);
            cr.set_source_pixbuf(pixbuf, 0.0, 0.0);
            cr.paint()?;
            cr.restore()?;
            if i == self.selected.get() {
                let ring = around(square, 2);
                edge(cr, if active { HIGHLIGHT } else { FACE }, ring, 2)?;
                if active {
                    // The highlight reaches a pixel further, under the focus' dots.
                    let ring = around(square, 3);
                    edge(cr, HIGHLIGHT, ring, 1)?;
                    self.view.draw_focus(cr, ring)?;
                }
            }
            let corner = Rect {
                x: square.x + square.width - CORNER,
                width: CORNER,
                height: CORNER,
                ..square
            };
            fill_rect(cr, WHITE, corner)?;
            if i != self.selected.get() {
                edge(cr, FACE, square, 1)?;
            }
            self.draw_check(cr, corner.x + 2, corner.y + 2, tile.chosen.get())?;
        }
        Ok(())
    }

    fn pressed(&self, x: i32, y: i32) {
        let tiles = self.tiles.borrow().len();
        let within =
            |r: Rect| (r.x..r.x + r.width).contains(&x) && (r.y..r.y + r.height).contains(&y);
        if let Some(i) = (0..tiles).find(|&i| within(self.square(i))) {
            self.select(i);
            let square = self.square(i);
            if x >= square.x + square.width - CORNER && y < square.y + CORNER {
                self.toggle(i);
            }
        }
    }

    fn key(&self, key: gdk::Key) -> bool {
        use gdk::Key;
        let last = self.tiles.borrow().len().saturating_sub(1);
        let (at, columns) = (self.selected.get(), self.columns());
        match key {
            Key::Left | Key::KP_Left => self.select(at.saturating_sub(1)),
            Key::Right | Key::KP_Right => self.select(at + 1),
            Key::Up | Key::KP_Up => self.select(at.checked_sub(columns).unwrap_or(at)),
            Key::Down | Key::KP_Down => self.select(at + columns),
            Key::Home | Key::KP_Home => self.select(0),
            Key::End | Key::KP_End => self.select(last),
            Key::space => self.toggle(at),
            _ => return false,
        }
        true
    }
}

/// The layouts, and which is chosen.
pub struct Layouts {
    view: View,
    layouts: Vec<&'static Layout>,
    /// Each one's thumbnail.
    thumbnails: Vec<Option<Pixbuf>>,
    chosen: Cell<usize>,
    /// Whether the user chose it: XP selects the first without focusing it.
    focused: Cell<bool>,
}

impl Layouts {
    pub fn new(layouts: Vec<&'static Layout>) -> Rc<Self> {
        let thumbnails = layouts.iter().map(|l| luna::photo_layout(l.picture));
        let layouts = Rc::new(Layouts {
            view: View::new(),
            thumbnails: thumbnails.collect(),
            layouts,
            chosen: Cell::new(0),
            focused: Cell::new(false),
        });
        connect(&layouts);
        OPEN.with(|open| open.borrow_mut().1 = Rc::downgrade(&layouts));
        layouts
    }

    pub fn view(&self, size: (i32, i32)) -> gtk::Box {
        self.view.framed(size)
    }

    pub fn area(&self) -> &gtk::DrawingArea {
        &self.view.area
    }

    pub fn connect_changed(&self, changed: impl Fn() + 'static) {
        self.view.changed.replace(Some(Box::new(changed)));
    }

    pub fn chosen(&self) -> &'static Layout {
        self.layouts[self.chosen.get()]
    }

    /// The top of each layout, and of its group's title if it's its group's first.
    fn tops(&self) -> Vec<(i32, Option<i32>)> {
        let mut y = 0;
        let mut group = None;
        self.layouts
            .iter()
            .map(|layout| {
                let mut title = None;
                if group.replace(layout.group) != Some(layout.group) {
                    if y > 0 {
                        y += GROUP_GAP - GAP;
                    }
                    title = Some(y);
                    y += GROUP;
                }
                let top = y;
                y += ITEM + GAP;
                (top, title)
            })
            .collect()
    }

    fn choose(&self, i: usize) {
        if let Some(&(top, title)) = self.tops().get(i) {
            self.chosen.set(i);
            self.focused.set(true);
            // The first's title too.
            let from = if i == 0 { title.unwrap_or(top) } else { top };
            self.view.bring_in(from, top + ITEM);
            self.view.changed();
        }
    }

    fn draw_title(
        &self,
        cr: &cairo::Context,
        title: &str,
        y: i32,
        width: i32,
    ) -> Result<(), cairo::Error> {
        // The font has no bold: GDI draws it twice, a pixel apart, and spaces it as much.
        let text = self.view.area.create_pango_layout(Some(title));
        let spaced = pango::AttrList::new();
        spaced.insert(pango::AttrInt::new_letter_spacing(pango::SCALE));
        text.set_attributes(Some(&spaced));
        set_color(cr, 0);
        for x in [TITLE.0, TITLE.0 + 1] {
            cr.move_to(x.into(), (y + TITLE.1).into());
            pangocairo::functions::show_layout(cr, &text);
        }
        let rule = cairo::LinearGradient::new(0.0, 0.0, width.into(), 0.0);
        for (at, rgb) in [0.0, 1.0].into_iter().zip(RULE) {
            let part = |shift: u32| f64::from(rgb >> shift & 0xff) / 255.0;
            rule.add_color_stop_rgb(at, part(16), part(8), part(0));
        }
        cr.set_source(&rule)?;
        cr.rectangle(0.0, (y + RULE_Y).into(), width.into(), 1.0);
        cr.fill()
    }

    fn draw_thumbnail(
        &self,
        cr: &cairo::Context,
        i: usize,
        (x, y): (i32, i32),
        lit: bool,
    ) -> Result<(), cairo::Error> {
        let r = Rect {
            x,
            y,
            width: THUMBNAIL.2,
            height: THUMBNAIL.3,
        };
        if let Some(thumbnail) = &self.thumbnails[i] {
            cr.set_source_pixbuf(thumbnail, x.into(), y.into());
            cr.paint()?;
        } else {
            fill_rect(cr, WHITE, r)?;
            edge(cr, 0, r, 1)?;
        }
        if lit {
            // Every other pixel in the selection's colour.
            set_color(cr, HIGHLIGHT);
            for row in 0..r.height {
                for column in (0..r.width).filter(|c| (c + row) % 2 == 0) {
                    cr.rectangle((x + column).into(), (y + row).into(), 1.0, 1.0);
                }
            }
            cr.fill()?;
        }
        Ok(())
    }
}

impl List for Layouts {
    fn view(&self) -> &View {
        &self.view
    }

    fn height(&self) -> i32 {
        self.tops()
            .last()
            .map_or(0, |(top, _)| top + ITEM + GROUP_GAP)
    }

    fn draw(&self, cr: &cairo::Context, width: i32, _: i32) -> Result<(), cairo::Error> {
        set_color(cr, WHITE);
        cr.paint()?;
        cr.translate(0.0, (-self.view.top()).into());
        let active = self.view.is_active();
        for (i, (layout, (top, title))) in self.layouts.iter().zip(self.tops()).enumerate() {
            if let Some(y) = title {
                self.draw_title(cr, layout.group, y, width)?;
            }
            let chosen = i == self.chosen.get();
            let at = (ITEM_X + THUMBNAIL.0, top + THUMBNAIL.1);
            self.draw_thumbnail(cr, i, at, chosen && active)?;
            let label = Rect {
                x: ITEM_X + TEXT_X,
                y: top + (ITEM - 2 * LINE) / 2,
                width: width - ITEM_X - TEXT_X,
                height: 2 * LINE,
            };
            if chosen {
                fill_rect(cr, if active { HIGHLIGHT } else { FACE }, label)?;
            }
            if chosen && active {
                // It ends out of view, where XP's label does.
                let whole = Rect {
                    width: LABEL,
                    ..label
                };
                if self.focused.get() {
                    self.view.draw_focus(cr, whole)?;
                }
            }
            for (line, text) in [layout.title, layout.description].into_iter().enumerate() {
                set_color(
                    cr,
                    match (chosen, line) {
                        (true, _) if active => WHITE,
                        (false, 1) => GREY,
                        _ => 0,
                    },
                );
                cr.move_to(label.x.into(), (label.y + line as i32 * LINE).into());
                let text = self.view.area.create_pango_layout(Some(text));
                pangocairo::functions::show_layout(cr, &text);
            }
        }
        Ok(())
    }

    fn pressed(&self, x: i32, y: i32) {
        let at = |&(top, _): &(i32, _)| (top..top + ITEM).contains(&y);
        if let Some(i) = self.tops().iter().position(at).filter(|_| x >= ITEM_X) {
            self.choose(i);
        }
    }

    fn key(&self, key: gdk::Key) -> bool {
        use gdk::Key;
        let last = self.layouts.len() - 1;
        let at = self.chosen.get();
        // As many as fit whole.
        let page = (self.view.area.height() / (ITEM + GAP) - 1).max(1) as usize;
        self.choose(match key {
            Key::Up | Key::KP_Up => at.saturating_sub(1),
            Key::Down | Key::KP_Down => (at + 1).min(last),
            Key::Page_Up | Key::KP_Page_Up => at.saturating_sub(page),
            Key::Page_Down | Key::KP_Page_Down => (at + page).min(last),
            Key::Home | Key::KP_Home => 0,
            Key::End | Key::KP_End => last,
            _ => return false,
        });
        true
    }
}

/// For `winxp-shell --tree`: the items in `widget`, if it is one of the lists', as `xp.sh probe
/// items` gives them.
pub fn tree_items(widget: &gtk::Widget, origin: (f64, f64)) -> Vec<String> {
    let (pictures, layouts) = OPEN.with(|open| {
        let open = open.borrow();
        (open.0.upgrade(), open.1.upgrade())
    });
    let line = |view: &View, i: usize, (x, y, width, height): (i32, i32, i32, i32), lit: bool| {
        let (x, y) = (origin.0 as i32 + x, origin.1 as i32 + y - view.top());
        let mut line = format!("{i} {x},{y} {width}x{height}");
        if lit {
            line.push_str(" selected");
        }
        line
    };
    if let Some(list) = pictures.filter(|p| p.view.area.upcast_ref::<gtk::Widget>() == widget) {
        let tiles = list.tiles.borrow();
        return (0..tiles.len())
            .map(|i| {
                let square = list.square(i);
                let cell = (square.x - SQUARE.x, square.y - SQUARE.y, CELL.0, 124);
                let mut line = line(&list.view, i, cell, i == list.selected.get());
                if tiles[i].chosen.get() {
                    line.push_str(" checked");
                }
                line
            })
            .collect();
    }
    if let Some(list) = layouts.filter(|l| l.view.area.upcast_ref::<gtk::Widget>() == widget) {
        let tops = list.tops();
        return tops
            .iter()
            .enumerate()
            .map(|(i, &(top, _))| {
                let item = (ITEM_X, top, TEXT_X + LABEL, ITEM);
                let mut line = line(&list.view, i, item, i == list.chosen.get());
                let _ = write!(line, " {:?}", list.layouts[i].title);
                line
            })
            .collect();
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photo_layouts;

    /// `xp.sh probe items`: the layouts' places in the reference XP's list, which begins at 239.
    #[test]
    fn layouts_are_where_xps_are() {
        let layouts = photo_layouts::all(true);
        let mut group = "";
        let mut y = 0;
        let tops: Vec<i32> = layouts
            .iter()
            .map(|l| {
                if l.group != group {
                    y += if group.is_empty() {
                        GROUP
                    } else {
                        GROUP + GROUP_GAP - GAP
                    };
                    group = l.group;
                }
                y += ITEM + GAP;
                239 + y - ITEM - GAP
            })
            .collect();
        assert_eq!(tops, [272, 342, 455, 568, 681, 794, 864, 977, 1090]);
    }
}
