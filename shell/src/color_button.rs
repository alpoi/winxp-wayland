//! XP's colour button (desk.cpl's), as Display Properties' Color: a button showing a colour, and
//! the palette it opens below it, of twenty. Its Other... is still to come, so disabled.
//!
//! Each part is where XP draws it (`xp.sh probe windows`, and the pixels of a screenshot; scenes
//! `display-desktop-colors*`): the palette is 98x151, with a dialog's raised edge 3px wide round
//! a 92x145 client area; its colours are 23px apart, each 15x15 in a sunken edge. The button's own
//! colour, if it isn't one of them, is beside Other.... The one pointed at last is ringed, the
//! button's own to begin with. As XP's, it takes no keys but Escape and Tab.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, glib};

use crate::browse::{FACE, WHITE, set_color};

const SIZE: (i32, i32) = (75, 21);
/// The colour, in its black edge.
const SWATCH: (i32, i32, i32, i32) = (6, 5, 53, 11);

const PALETTE: (i32, i32) = (98, 151);
/// The first colour's edge in the palette, and from one to the next.
const FIRST: (i32, i32) = (5, 5);
const PITCH: i32 = 23;
const COLUMNS: i32 = 4;
/// The edge of the button's own colour.
const OWN: (i32, i32) = (74, 126);
const COLORS: [u32; 20] = [
    0xff_ff_ff, 0x00_00_00, 0xc0_c0_c0, 0x80_80_80, //
    0xff_00_00, 0x80_00_00, 0xff_ff_00, 0x80_80_00, //
    0x00_ff_00, 0x00_80_00, 0x00_ff_ff, 0x00_80_80, //
    0x00_00_ff, 0x00_00_80, 0xff_00_ff, 0x80_00_80, //
    0xc0_dc_c0, 0xa6_ca_f0, 0xff_fb_f0, 0xa0_a0_a4,
];
/// The edges' colours, from Luna's [SysMetrics].
const LIGHT: u32 = 0xf1_ef_e2;
const SHADOW: u32 = 0xac_a8_99;
const DARK: u32 = 0x71_6f64;

fn rgb([r, g, b]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

fn fill(cr: &cairo::Context, color: u32, (x, y, w, h): (i32, i32, i32, i32)) {
    set_color(cr, color);
    cr.rectangle(x.into(), y.into(), w.into(), h.into());
    // Kept by the context, for whoever finishes with it.
    let _ = cr.fill();
}

/// A 1px edge, its top and left one colour, its bottom and right another.
fn edge(cr: &cairo::Context, (x, y, w, h): (i32, i32, i32, i32), top: u32, bottom: u32) {
    fill(cr, bottom, (x, y + h - 1, w, 1));
    fill(cr, bottom, (x + w - 1, y, 1, h));
    fill(cr, top, (x, y, w - 1, 1));
    fill(cr, top, (x, y, 1, h - 1));
}

/// A colour in black, white and black, 23x23.
fn ringed(cr: &cairo::Context, color: u32, (x, y): (i32, i32)) {
    for (i, color) in (0..).zip([0, WHITE, 0, color]) {
        fill(cr, color, (x + i, y + i, 23 - 2 * i, 23 - 2 * i));
    }
}

type Chosen = Box<dyn Fn([u8; 3])>;

/// The button's focus rectangle, its dots what inverting the button under them gives.
fn focus(cr: &cairo::Context) {
    let (left, top, right, bottom) = (4, 4, 70, 16);
    for x in (left..=right).step_by(2) {
        fill(cr, 0x10_15_23, (x, top, 1, 1));
        fill(cr, 0x00_02_3e, (x, bottom, 1, 1));
    }
    for y in (top + 2..bottom).step_by(2) {
        fill(cr, 0x19_1b_31, (left, y, 1, 1));
        fill(cr, 0x19_1b_31, (right, y, 1, 1));
    }
}

pub struct ColorButton {
    pub button: gtk::Button,
    color: Cell<[u8; 3]>,
    face: gtk::DrawingArea,
    chosen: RefCell<Option<Chosen>>,
}

impl ColorButton {
    pub fn new(color: [u8; 3]) -> Rc<Self> {
        let face = gtk::DrawingArea::builder()
            .content_width(SIZE.0)
            .content_height(SIZE.1)
            .build();
        let button = gtk::Button::builder()
            .css_classes(["color-button"])
            .child(&face)
            .build();
        button.set_size_request(SIZE.0, SIZE.1);
        let this = Rc::new(Self {
            button,
            color: Cell::new(color),
            face,
            chosen: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        this.face.set_draw_func(move |_, cr, _, _| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let (x, y, w, h) = SWATCH;
            fill(cr, 0, SWATCH);
            let color = rgb(this.color.get());
            fill(cr, color, (x + 1, y + 1, w - 2, h - 2));
            fill(cr, SHADOW, (62, y, 1, h));
            fill(cr, WHITE, (63, y, 1, h));
            for i in 0..3 {
                fill(cr, 0, (65 + i, 9 + i, 5 - 2 * i, 1));
            }
            if this.button.has_focus() {
                focus(cr);
            }
        });
        // XP shows its focus however it came, and makes it look the default button.
        this.button.connect_has_focus_notify(|button| {
            if button.has_focus() {
                button.add_css_class("default");
            } else {
                button.remove_css_class("default");
            }
            if let Some(face) = button.child() {
                face.queue_draw();
            }
        });
        let weak = Rc::downgrade(&this);
        this.button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open();
            }
        });
        this
    }

    /// Have `chosen` told of each colour picked.
    pub fn connect_chosen(&self, chosen: impl Fn([u8; 3]) + 'static) {
        self.chosen.replace(Some(Box::new(chosen)));
    }

    fn choose(&self, color: u32) {
        let [_, r, g, b] = color.to_be_bytes();
        self.color.set([r, g, b]);
        self.face.queue_draw();
        if let Some(chosen) = &*self.chosen.borrow() {
            chosen([r, g, b]);
        }
    }

    fn open(self: &Rc<Self>) {
        let popover = gtk::Popover::builder()
            .css_classes(["color-palette"])
            .has_arrow(false)
            .halign(gtk::Align::Start)
            .position(gtk::PositionType::Bottom)
            .build();
        popover.set_parent(&self.button);
        let palette = Palette::new(rgb(self.color.get()));
        let fixed = gtk::Fixed::new();
        fixed.put(&palette.area, 0.0, 0.0);
        let other = gtk::Button::with_mnemonic("_Other...");
        other.set_size_request(67, 23);
        other.set_sensitive(false);
        fixed.put(&other, 4.0, 124.0);
        popover.set_child(Some(&fixed));

        palette.connect({
            let (this, popover) = (Rc::downgrade(self), popover.downgrade());
            move |color| {
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
                if let Some(this) = this.upgrade() {
                    this.choose(color);
                }
            }
        });
        popover.connect_closed(move |popover| {
            // The popover holds it.
            let _ = &palette;
            // Once GTK is done with it.
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    }
}

/// The open palette.
struct Palette {
    area: gtk::DrawingArea,
    /// The twenty, and the button's own if it's another.
    colors: Vec<u32>,
    /// The one ringed.
    hot: Cell<usize>,
}

impl Palette {
    fn new(own: u32) -> Rc<Self> {
        let area = gtk::DrawingArea::builder()
            .content_width(PALETTE.0)
            .content_height(PALETTE.1)
            .focusable(true)
            .build();
        let mut colors = COLORS.to_vec();
        if !colors.contains(&own) {
            colors.push(own);
        }
        let hot = colors.iter().position(|c| *c == own).unwrap_or(0);
        let this = Rc::new(Self {
            area,
            colors,
            hot: Cell::new(hot),
        });
        let weak = Rc::downgrade(&this);
        this.area.set_draw_func(move |_, cr, _, _| {
            if let Some(this) = weak.upgrade() {
                this.draw(cr);
            }
        });
        this
    }

    fn draw(&self, cr: &cairo::Context) {
        let (w, h) = PALETTE;
        fill(cr, FACE, (0, 0, w, h));
        edge(cr, (0, 0, w, h), LIGHT, DARK);
        edge(cr, (1, 1, w - 2, h - 2), WHITE, SHADOW);
        edge(cr, (4, 120, 90, 2), SHADOW, WHITE);
        for (i, color) in self.colors.iter().enumerate() {
            let (x, y) = place(i);
            edge(cr, (x, y, 19, 19), SHADOW, WHITE);
            edge(cr, (x + 1, y + 1, 17, 17), DARK, LIGHT);
            fill(cr, *color, (x + 2, y + 2, 15, 15));
        }
        let (x, y) = place(self.hot.get());
        ringed(cr, self.colors[self.hot.get()], (x - 2, y - 2));
    }

    /// The colour at a point.
    fn at(&self, x: f64, y: f64) -> Option<usize> {
        at(x as i32, y as i32).filter(|i| *i < self.colors.len())
    }

    fn connect(self: &Rc<Self>, chosen: impl Fn(u32) + 'static) {
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_motion(move |_, x, y| {
            if let Some(this) = weak.upgrade()
                && let Some(hot) = this.at(x, y)
                && this.hot.replace(hot) != hot
            {
                this.area.queue_draw();
            }
        });
        self.area.add_controller(motion);

        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, x, y| {
            let color = weak
                .upgrade()
                .and_then(|this| this.at(x, y).map(|i| this.colors[i]));
            if let Some(color) = color {
                chosen(color);
            }
        });
        self.area.add_controller(click);
    }
}

/// Where a colour's edge begins.
fn place(i: usize) -> (i32, i32) {
    if i >= COLORS.len() {
        return OWN;
    }
    let i = i as i32;
    (FIRST.0 + i % COLUMNS * PITCH, FIRST.1 + i / COLUMNS * PITCH)
}

/// The colour at a point, the button's own after the twenty.
fn at(x: i32, y: i32) -> Option<usize> {
    (0..=COLORS.len()).find(|&i| {
        let (left, top) = place(i);
        (left..left + 19).contains(&x) && (top..top + 19).contains(&y)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_colour_pointed_at() {
        assert_eq!(at(5, 5), Some(0));
        assert_eq!(at(24, 5), None);
        assert_eq!(at(28, 28), Some(5));
        assert_eq!(at(80, 110), Some(19));
        assert_eq!(at(80, 130), Some(20));
    }
}
