//! XP's balloon tip (comctl32's TTS_BALLOON tooltip): a rounded box in the tooltips' colours
//! whose stem points at a spot of the screen, with the menus' drop shadow. Its outline is XP's
//! pixel for pixel, measured where it opens down and up from its point, and to either side.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{cairo, gdk, glib, pango};

use crate::effects;

/// The stem's upright side is this far in from the body's side.
const STEM_X: i32 = 16;
/// Rows from the spot it points at to the body, and what the stem adds to the body's height.
const STEM_ABOVE: i32 = 16;
const STEM_ROWS: i32 = 17;
/// From the body's edge to the text, on the left and above; 1px more on the right and below.
const PAD: (i32, i32) = (14, 11);
/// DrawText's tab stops: 8 of the font's average characters, unrounded (5.4px).
const TAB: i32 = 43;
/// How far the shadow is off, right and down.
const SHADOW: i32 = 5;
/// The body's corners: the first and last black pixel of each row, from the body's side.
const CORNER: [(i32, i32); 6] = [(5, 5), (3, 5), (2, 3), (1, 2), (1, 1), (0, 1)];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pixel {
    Out,
    Border,
    Fill,
}

/// Which way it opens from its point: XP's opens down and to the right where it fits.
#[derive(Clone, Copy, PartialEq, Default)]
struct Side {
    up: bool,
    left: bool,
}

/// A balloon's pixels around a body of `w` by `h`: its rows, from the body's left side.
struct Shape {
    w: i32,
    h: i32,
    pixels: Vec<Pixel>,
}

impl Shape {
    fn new(w: i32, body: i32, side: Side) -> Shape {
        let h = body + STEM_ROWS;
        let mut shape = Shape {
            w,
            h,
            pixels: vec![Pixel::Out; (w * h) as usize],
        };
        let top = if side.up { 0 } else { STEM_ABOVE };
        for row in 0..body {
            let from_edge = row.min(body - 1 - row);
            let (first, last) = CORNER.get(from_edge as usize).copied().unwrap_or((0, 0));
            let y = top + row;
            shape.run(y, first, w - 1 - first, Pixel::Border);
            if from_edge > 0 {
                shape.run(y, last + 1, w - 2 - last, Pixel::Fill);
            }
        }
        // The upright side's column, and each row's slanted end, two pixels thick.
        let upright = if side.left { w - STEM_X } else { STEM_X };
        let (rows, slant): (std::ops::RangeInclusive<i32>, Box<dyn Fn(i32) -> i32>) =
            match (side.up, side.left) {
                (false, false) => (1..=top - 1, Box::new(|y| upright + y - 1)),
                (false, true) => (2..=top - 1, Box::new(|y| upright - y + 2)),
                (true, false) => (body..=body + 16, Box::new(|y| upright + 16 - (y - body))),
                (true, true) => (body..=body + 15, Box::new(|y| upright - 15 + (y - body))),
            };
        for y in rows {
            let end = slant(y);
            let (lo, hi) = (upright.min(end), upright.max(end));
            shape.run(y, lo, hi, Pixel::Fill);
            let inner = if side.left { end + 1 } else { end - 1 };
            shape.run(
                y,
                inner.min(end).max(lo),
                inner.max(end).min(hi),
                Pixel::Border,
            );
            shape.run(y, upright, upright, Pixel::Border);
        }
        // The body's border opens where the stem joins it.
        let (joint, wide) = match (side.up, side.left) {
            (false, false) => (top, 13),
            (false, true) => (top, 12),
            (true, false) => (body - 1, 15),
            (true, true) => (body - 1, 14),
        };
        if side.left {
            shape.run(joint, upright - wide, upright - 1, Pixel::Fill);
        } else {
            shape.run(joint, upright + 1, upright + wide, Pixel::Fill);
        }
        shape
    }

    /// Set the pixels of row `y` from `from` to `to`, both included.
    fn run(&mut self, y: i32, from: i32, to: i32, pixel: Pixel) {
        for x in from.max(0)..=to.min(self.w - 1) {
            self.pixels[(y * self.w + x) as usize] = pixel;
        }
    }

    fn at(&self, x: i32, y: i32) -> Pixel {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            self.pixels[(y * self.w + x) as usize]
        } else {
            Pixel::Out
        }
    }

    /// How far inside the balloon a pixel is: the most pixels it can move, any way, and stay in.
    /// Up to 5; `None` outside.
    fn depth(&self, x: i32, y: i32) -> Option<usize> {
        let inside =
            |r: i32| (-r..=r).all(|dy| (-r..=r).all(|dx| self.at(x + dx, y + dy) != Pixel::Out));
        (0..=5)
            .take_while(|&r| inside(r))
            .last()
            .map(|r| r as usize)
    }

    /// The balloon over its shadow: XP's is the balloon's shape in black, 5px right and down of
    /// it, stronger the further inside the shape.
    fn draw(&self) -> Result<cairo::ImageSurface, cairo::Error> {
        const ALPHA: [u32; 6] = [3, 14, 43, 84, 113, 128];
        let (w, h) = (self.w + SHADOW, self.h + SHADOW);
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h)?;
        let stride = surface.stride() as usize;
        {
            let mut data = surface.data().map_err(|_| cairo::Error::SurfaceFinished)?;
            for y in 0..h {
                for x in 0..w {
                    let argb = match self.at(x, y) {
                        Pixel::Border => 0xff00_0000,
                        Pixel::Fill => 0xffff_ffe1,
                        Pixel::Out => self
                            .depth(x - SHADOW, y - SHADOW)
                            .filter(|_| effects::set().shadows)
                            .map_or(0, |depth| ALPHA[depth] << 24),
                    };
                    let i = y as usize * stride + x as usize * 4;
                    data[i..i + 4].copy_from_slice(&argb.to_ne_bytes());
                }
            }
        }
        Ok(surface)
    }
}

pub struct Balloon {
    popover: gtk::Popover,
    area: gtk::DrawingArea,
    label: gtk::Label,
    drawn: Rc<RefCell<Option<cairo::ImageSurface>>>,
    timer: RefCell<Option<glib::SourceId>>,
    covers: bool,
}

impl Balloon {
    /// A balloon over `parent`. If that `covers` the screen, the balloon goes to the side of its
    /// point where there's room; where a window is, only the compositor knows. A click on it
    /// hides it, then runs `clicked`.
    pub fn new(
        parent: &impl IsA<gtk::Widget>,
        covers: bool,
        clicked: impl Fn() + 'static,
    ) -> Rc<Balloon> {
        let mut tabs = pango::TabArray::new(1, true);
        tabs.set_tab(0, pango::TabAlign::Left, TAB);
        let label = gtk::Label::builder()
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .xalign(0.0)
            .margin_start(PAD.0)
            .tabs(&tabs)
            .build();
        let area = gtk::DrawingArea::new();
        let drawn: Rc<RefCell<Option<cairo::ImageSurface>>> = Rc::default();
        area.set_draw_func({
            let drawn = drawn.clone();
            move |_, cr, _, _| {
                if let Some(surface) = &*drawn.borrow()
                    && let Err(e) = cr
                        .set_source_surface(surface, 0.0, 0.0)
                        .and_then(|()| cr.paint())
                {
                    log!("cannot draw a balloon: {e}");
                }
            }
        });
        let overlay = gtk::Overlay::builder().child(&area).build();
        overlay.add_overlay(&label);
        let popover = gtk::Popover::builder()
            .has_arrow(false)
            .autohide(false)
            .position(gtk::PositionType::Bottom)
            .halign(gtk::Align::Start)
            .css_classes(["balloon"])
            .child(&overlay)
            .build();
        popover.set_parent(parent);
        let balloon = Rc::new(Balloon {
            popover,
            area,
            label,
            drawn,
            timer: RefCell::default(),
            covers,
        });
        let click = gtk::GestureClick::new();
        click.connect_pressed({
            let balloon = Rc::downgrade(&balloon);
            move |_, _, _, _| {
                if let Some(balloon) = balloon.upgrade() {
                    balloon.hide();
                }
                clicked();
            }
        });
        balloon.popover.add_controller(click);
        balloon
    }

    /// Show `text`, pointing at the pixel `at` of the parent, for `time` unless it's hidden.
    pub fn show(self: &Rc<Self>, text: &str, at: (i32, i32), time: Duration) {
        let Some(parent) = self.popover.parent() else {
            return;
        };
        self.label.set_text(text);
        let measure = |o| self.label.measure(o, -1).1;
        // Its margins are in what it measures.
        let w = measure(gtk::Orientation::Horizontal) + PAD.0 + 1;
        let body = {
            self.label.set_margin_top(0);
            measure(gtk::Orientation::Vertical) + 2 * PAD.1 + 1
        };
        let h = body + STEM_ROWS;
        let side = Side {
            up: self.covers && at.1 + h > parent.height(),
            left: self.covers && at.0 - STEM_X + w + 1 > parent.width(),
        };
        let shape = Shape::new(w, body, side);
        match shape.draw() {
            Ok(surface) => *self.drawn.borrow_mut() = Some(surface),
            Err(e) => log!("cannot draw a balloon: {e}"),
        }
        self.area.set_content_width(w + SHADOW);
        self.area.set_content_height(h + SHADOW);
        self.area.queue_draw();
        self.label
            .set_margin_top(PAD.1 + if side.up { 0 } else { STEM_ABOVE });
        let x = if side.left {
            at.0 + STEM_X - 1 - w
        } else {
            at.0 - STEM_X
        };
        let y = if side.up { at.1 - h } else { at.1 };
        // Its top-left goes below this pixel.
        self.popover
            .set_pointing_to(Some(&gdk::Rectangle::new(x, y - 1, 1, 1)));
        self.popover.popup();

        let hide = glib::timeout_add_local_once(time, {
            let balloon = Rc::downgrade(self);
            move || {
                if let Some(balloon) = balloon.upgrade() {
                    balloon.timer.take();
                    balloon.popover.popdown();
                }
            }
        });
        if let Some(old) = self.timer.replace(Some(hide)) {
            old.remove();
        }
    }

    pub fn hide(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
            self.popover.popdown();
        }
    }
}

impl Drop for Balloon {
    fn drop(&mut self) {
        self.hide();
        self.popover.unparent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(shape: &Shape, y: i32, x: std::ops::Range<i32>) -> String {
        x.map(|x| match shape.at(x, y) {
            Pixel::Out => '~',
            Pixel::Border => '#',
            Pixel::Fill => '.',
        })
        .collect()
    }

    /// Rows of XP's balloon for a refused character, 312x49 without its stem.
    #[test]
    fn outline_is_xps() {
        let shape = |up, left| Shape::new(312, 49, Side { up, left });
        let s = shape(false, false);
        assert_eq!(row(&s, 0, 0..312), "~".repeat(312));
        assert_eq!(row(&s, 1, 14..20), "~~#~~~");
        assert_eq!(row(&s, 4, 14..22), "~~#.##~~");
        assert_eq!(row(&s, 15, 14..33), "~~#............##~~");
        assert_eq!(row(&s, 16, 3..34), "~~############.............####");
        assert_eq!(row(&s, 17, 0..8), "~~~###..");
        assert_eq!(row(&s, 21, 0..4), "##..");
        assert_eq!(row(&s, 64, 0..8), "~~~~~###");
        assert_eq!(row(&s, 65, 0..312), "~".repeat(312));
        let s = shape(false, true);
        assert_eq!(row(&s, 1, 280..312), "~".repeat(32));
        assert_eq!(row(&s, 2, 294..299), "~~#~~");
        assert_eq!(row(&s, 15, 281..299), "~~##...........#~~");
        assert_eq!(row(&s, 16, 280..312), "####............###########~~~~~");
        let s = shape(true, false);
        assert_eq!(row(&s, 48, 5..35), "############...............###");
        assert_eq!(row(&s, 50, 15..34), "~#.............##~~");
        assert_eq!(row(&s, 64, 15..20), "~##~~");
        let s = shape(true, true);
        assert_eq!(row(&s, 48, 278..312), "####..............###########~~~~~");
        assert_eq!(row(&s, 50, 280..299), "~~##............#~~");
        assert_eq!(row(&s, 64, 294..299), "~~#~~");
    }
}
