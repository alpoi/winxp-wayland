//! comctl32's trackbar, a level one with ticks below it, each place a stop: Display Properties'
//! resolutions. Its parts are placed as qt/style.cpp's, from Luna's bitmaps, and it does as it
//! was seen to in XP (scene `display-settings`):
//!
//! - The thumb goes from stop to stop, also while it's dragged.
//! - A press beside it takes it a stop that way, and on while it's held until it's there, but
//!   does nothing beyond the middle of the first or last stop's thumb.
//! - Right, Up, Page Up and a notch down of the wheel are one more; Home and End the ends.
//! - Its thumb is orange with the focus, but only once it's been used: a key let go, or the
//!   pointer over it. The first key's move still draws it green.
//!
//! It's on a tab's page, which it draws under itself: XP's focus rectangle inverts it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};

use crate::browse::{COMMAND, set_color};
use crate::desktop_icon::{Rect, focus_rect};
use crate::luna;

/// The thumb, and how far it and the channel's ends are from the bar's.
const THUMB: (i32, i32) = (11, 21);
const THUMB_Y: i32 = 2;
const CHANNEL_X: i32 = 8;
const CHANNEL_Y: i32 = 10;
const TICK_Y: i32 = 25;
/// [TrackBar.Tics] Color.
const TICK: u32 = 0xA1A192;
/// How long a press beside the thumb is held before it goes on, as filmed in XP, and how long
/// between stops then.
const FIRST_REPEAT: Duration = Duration::from_millis(500);
const REPEAT: Duration = Duration::from_millis(50);

/// The thumb's bitmap's frames.
const NORMAL: i32 = 0;
const PRESSED: i32 = 2;
const FOCUSED: i32 = 3;

#[derive(Clone, Copy)]
enum Press {
    /// On the thumb, this far from its left.
    Thumb(i32),
    /// Beside it, now at this place.
    Beside(i32),
}

type Moved = Box<dyn Fn(usize)>;

pub struct Slider {
    pub area: gtk::DrawingArea,
    width: i32,
    stops: i32,
    at: Cell<i32>,
    press: Cell<Option<Press>>,
    repeat: RefCell<Option<glib::SourceId>>,
    used: Cell<bool>,
    page: Option<Pixbuf>,
    thumb: Option<Pixbuf>,
    channel: Option<Pixbuf>,
    moved: RefCell<Option<Moved>>,
}

/// How far the thumb is from the first stop's, as MulDiv rounds.
fn offset(at: i32, stops: i32, span: i32) -> i32 {
    let last = (stops - 1).max(1);
    (at * span * 2 + last) / (last * 2)
}

/// The stop nearest to a thumb this far from the first's.
fn nearest(offset: i32, stops: i32, span: i32) -> i32 {
    let last = stops - 1;
    ((offset * last * 2 + span).div_euclid(span * 2)).clamp(0, last)
}

impl Slider {
    pub fn new(width: i32, height: i32, stops: usize, at: usize) -> Rc<Self> {
        let area = gtk::DrawingArea::builder()
            .css_classes(["slider"])
            .focusable(true)
            .content_width(width)
            .content_height(height)
            .build();
        let slider = Rc::new(Self {
            area,
            width,
            stops: stops as i32,
            at: Cell::new(at as i32),
            press: Cell::new(None),
            repeat: RefCell::default(),
            used: Cell::new(false),
            page: luna::tab_page(),
            thumb: luna::slider("down"),
            channel: luna::slider("track"),
            moved: RefCell::default(),
        });
        slider.connect();
        slider
    }

    /// Call `moved` with each stop the user moves it to.
    pub fn connect_moved(&self, moved: impl Fn(usize) + 'static) {
        self.moved.replace(Some(Box::new(moved)));
    }

    pub fn at(&self) -> usize {
        self.at.get() as usize
    }

    /// Move it, without telling.
    pub fn set(&self, at: usize) {
        self.at.set(at as i32);
        self.area.queue_draw();
    }

    fn span(&self) -> i32 {
        (self.width - 2 * CHANNEL_X - THUMB.0).max(1)
    }

    /// The thumb's left.
    fn thumb_x(&self) -> i32 {
        CHANNEL_X + offset(self.at.get(), self.stops, self.span())
    }

    fn go(&self, to: i32) {
        let to = to.clamp(0, self.stops - 1);
        if to != self.at.replace(to) {
            self.area.queue_draw();
            if let Some(moved) = &*self.moved.borrow() {
                moved(to as usize);
            }
        }
    }

    /// Go a stop towards a press beside the thumb. False once it's there.
    fn step(&self, x: i32) -> bool {
        let first = CHANNEL_X + THUMB.0 / 2;
        let thumb = self.thumb_x();
        if !(first..=first + self.span()).contains(&x) || (thumb..thumb + THUMB.0).contains(&x) {
            return false;
        }
        self.go(self.at.get() + if x < thumb { -1 } else { 1 });
        true
    }

    fn repeat_after(self: &Rc<Self>, wait: Duration) {
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(wait, move || {
            let Some(slider) = weak.upgrade() else {
                return;
            };
            slider.repeat.take();
            if let Some(Press::Beside(x)) = slider.press.get() {
                slider.step(x);
                slider.repeat_after(REPEAT);
            }
        });
        self.repeat.replace(Some(id));
    }

    fn released(&self) {
        self.press.set(None);
        if let Some(id) = self.repeat.take() {
            id.remove();
        }
        self.area.queue_draw();
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |area, cr, _, height| {
            if let Some(slider) = weak.upgrade()
                && let Err(e) = slider.draw(area, cr, height)
            {
                log!("cannot draw a slider: {e}");
            }
        });
        self.area.connect_has_focus_notify(|area| area.queue_draw());

        let drag = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(move |_, x, y| {
            let Some(slider) = weak.upgrade() else {
                return;
            };
            slider.area.grab_focus();
            let (x, y, thumb) = (x as i32, y as i32, slider.thumb_x());
            let on_thumb =
                (thumb..thumb + THUMB.0).contains(&x) && (THUMB_Y..THUMB_Y + THUMB.1).contains(&y);
            if on_thumb {
                slider.press.set(Some(Press::Thumb(x - thumb)));
            } else {
                slider.press.set(Some(Press::Beside(x)));
                slider.step(x);
                slider.repeat_after(FIRST_REPEAT);
            }
            slider.area.queue_draw();
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_update(move |drag, dx, _| {
            let (Some(slider), Some((x, _))) = (weak.upgrade(), drag.start_point()) else {
                return;
            };
            let x = (x + dx).floor() as i32;
            match slider.press.get() {
                Some(Press::Thumb(from)) => {
                    let offset = x - from - CHANNEL_X;
                    slider.go(nearest(offset, slider.stops, slider.span()));
                }
                Some(Press::Beside(_)) => slider.press.set(Some(Press::Beside(x))),
                None => {}
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_end(move |_, _, _| {
            if let Some(slider) = weak.upgrade() {
                slider.released();
            }
        });
        self.area.add_controller(drag);

        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_enter(move |_, _, _| {
            if let Some(slider) = weak.upgrade() {
                slider.used.set(true);
                slider.area.queue_draw();
            }
        });
        self.area.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        let weak = Rc::downgrade(self);
        scroll.connect_scroll(move |_, _, notches| {
            if let Some(slider) = weak.upgrade() {
                slider.go(slider.at.get() + notches as i32);
            }
            glib::Propagation::Stop
        });
        self.area.add_controller(scroll);

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| {
            use gdk::Key;
            let Some(slider) = weak.upgrade().filter(|_| !mods.intersects(COMMAND)) else {
                return glib::Propagation::Proceed;
            };
            let at = slider.at.get();
            let to = match key {
                Key::Right | Key::KP_Right | Key::Up | Key::KP_Up => at + 1,
                Key::Page_Up | Key::KP_Page_Up => at + 1,
                Key::Left | Key::KP_Left | Key::Down | Key::KP_Down => at - 1,
                Key::Page_Down | Key::KP_Page_Down => at - 1,
                Key::Home | Key::KP_Home => 0,
                Key::End | Key::KP_End => slider.stops - 1,
                _ => return glib::Propagation::Proceed,
            };
            slider.go(to);
            if let Some(window) = slider.area.root().and_downcast::<gtk::Window>() {
                window.set_focus_visible(true);
            }
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(self);
        keys.connect_key_released(move |_, _, _, _| {
            if let Some(slider) = weak.upgrade() {
                slider.used.set(true);
            }
        });
        self.area.add_controller(keys);
    }

    fn draw(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
        height: i32,
    ) -> Result<(), cairo::Error> {
        let origin = gtk::graphene::Point::zero();
        let at = (area.parent()).and_then(|page| area.compute_point(&page, &origin));
        if let (Some(page), Some(at)) = (&self.page, at) {
            cr.set_source_pixbuf(page, (-at.x()).into(), (-at.y()).into());
            cr.source().set_extend(cairo::Extend::Repeat);
            cr.paint()?;
        }
        let length = self.width - 2 * CHANNEL_X;
        if let Some(channel) = &self.channel {
            // 5x5, its outer two rows and columns as they are ([TrackBar.Track]).
            let column = |x: i32| match x {
                0 | 1 => x,
                _ if x >= length - 2 => x - length + 5,
                _ => 2,
            };
            for y in 0..4 {
                for x in 0..length {
                    let (from_x, from_y) = (column(x), if y < 2 { y } else { y + 1 });
                    let (x, y) = (f64::from(CHANNEL_X + x), f64::from(CHANNEL_Y + y));
                    cr.set_source_pixbuf(channel, x - f64::from(from_x), y - f64::from(from_y));
                    cr.rectangle(x, y, 1.0, 1.0);
                    cr.fill()?;
                }
            }
        } else {
            set_color(cr, 0x9D9C99);
            cr.rectangle(CHANNEL_X.into(), CHANNEL_Y.into(), length.into(), 1.0);
            cr.fill()?;
        }
        set_color(cr, TICK);
        for stop in 0..self.stops {
            let x = CHANNEL_X + THUMB.0 / 2 + offset(stop, self.stops, self.span());
            let long = if stop == 0 || stop == self.stops - 1 {
                4
            } else {
                3
            };
            cr.rectangle(x.into(), TICK_Y.into(), 1.0, long.into());
        }
        cr.fill()?;

        let frame = match self.press.get() {
            Some(Press::Thumb(_)) => PRESSED,
            _ if area.has_focus() && self.used.get() => FOCUSED,
            _ => NORMAL,
        };
        let x = f64::from(self.thumb_x());
        if let Some(thumb) = &self.thumb {
            cr.set_source_pixbuf(thumb, x, f64::from(THUMB_Y - frame * THUMB.1));
        } else {
            set_color(cr, 0x778892);
        }
        cr.rectangle(x, THUMB_Y.into(), THUMB.0.into(), THUMB.1.into());
        cr.fill()?;

        let cues = area
            .root()
            .and_downcast::<gtk::Window>()
            .is_some_and(|w| w.gets_focus_visible());
        if area.has_focus() && cues {
            let whole = Rect {
                x: 0,
                y: 0,
                width: self.width,
                height,
            };
            focus_rect(cr, whole)?;
        }
        Ok(())
    }
}

impl Drop for Slider {
    fn drop(&mut self) {
        if let Some(id) = self.repeat.take() {
            id.remove();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// XP's, of three resolutions, the bar 87px wide.
    #[test]
    fn places_the_thumb() {
        assert_eq!([0, 1, 2].map(|at| offset(at, 3, 60)), [0, 30, 60]);
        assert_eq!(offset(0, 1, 60), 0);
        assert_eq!(
            [13, 16, 29, 46, 200].map(|x| nearest(x, 3, 60)),
            [0, 1, 1, 2, 2]
        );
        assert_eq!(nearest(-40, 3, 60), 0);
        assert_eq!(nearest(40, 1, 60), 0);
    }
}
