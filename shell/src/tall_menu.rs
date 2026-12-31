//! Popup menus taller than the screen, as XP fits them at 800x600.
//!
//! - Send To breaks into columns, each as wide as its own widest item and as tall as the screen
//!   allows, 4px apart with a 1px line in the gap's second pixel.
//! - Any other scrolls between two 15px strips, each with an arrow (black, or gray where there's no
//!   more) in the same place whatever the menu's width. Only whole items count towards its height.
//!   Pressing an arrow scrolls by an item, a separator too, again after 400ms, and then every
//!   110ms; resting on it or turning the wheel does nothing. It stops once the last item shows
//!   whole, at an item's top, which can leave room below.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::all_programs::Selection;
use crate::popup_menu::fill;

const STRIP: i32 = 15;
const FIRST: Duration = Duration::from_millis(400);
const NEXT: Duration = Duration::from_millis(110);

const UP: &[(i32, i32, i32, i32)] = &[
    (20, 5, 1, 1),
    (19, 6, 3, 1),
    (18, 7, 5, 1),
    (17, 8, 7, 1),
    (16, 9, 9, 1),
];
const DOWN: &[(i32, i32, i32, i32)] = &[
    (16, 5, 9, 1),
    (17, 6, 7, 1),
    (18, 7, 5, 1),
    (19, 8, 3, 1),
    (20, 9, 1, 1),
];

/// `list`'s children and their heights.
fn children(list: &gtk::Box) -> Vec<(gtk::Widget, i32)> {
    std::iter::successors(list.first_child(), |c| c.next_sibling())
        .map(|c| {
            let height = c.measure(gtk::Orientation::Vertical, -1).1;
            (c, height)
        })
        .collect()
}

/// Break `list`'s items into columns no taller than `height`, and give each one's.
pub fn columns(list: &gtk::Box, height: i32) -> Vec<Vec<gtk::Widget>> {
    let mut columns = vec![Vec::new()];
    let mut y = 0;
    for (child, h) in children(list) {
        if y > 0 && y + h > height {
            columns.push(Vec::new());
            y = 0;
        }
        y += h;
        list.remove(&child);
        columns.last_mut().expect("never empty").push(child);
    }
    list.set_orientation(gtk::Orientation::Horizontal);
    for (i, column) in columns.iter().enumerate() {
        if i > 0 {
            list.append(&gtk::Box::builder().css_classes(["divider"]).build());
        }
        let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for child in column {
            items.append(child);
        }
        list.append(&items);
    }
    columns
}

/// How far each item is from the top, how much shows at once of the `room`, and the last item that
/// scrolling brings to the top.
fn extent(heights: &[i32], room: i32) -> (Vec<i32>, i32, usize) {
    let mut total = 0;
    let mut view = 0;
    let mut tops = Vec::new();
    for h in heights {
        tops.push(total);
        total += h;
        if total <= room {
            view = total;
        }
    }
    let last = tops.iter().position(|top| total - top <= view);
    (tops, view, last.unwrap_or(0))
}

pub struct Scroller {
    scrolled: gtk::ScrolledWindow,
    up: gtk::DrawingArea,
    down: gtk::DrawingArea,
    items: Vec<(gtk::Widget, i32)>,
    tops: Vec<i32>,
    view: i32,
    last: usize,
    /// The item at the top.
    top: Cell<usize>,
    timer: RefCell<Option<glib::SourceId>>,
}

impl Scroller {
    /// Make `popover`, whose child is `list`, a scrolling menu no taller than `height` inside.
    pub fn new(
        popover: &gtk::Popover,
        list: &gtk::Box,
        selection: &Rc<Selection>,
        height: i32,
    ) -> Rc<Self> {
        let items = children(list);
        let heights: Vec<i32> = items.iter().map(|&(_, h)| h).collect();
        let (tops, view, last) = extent(&heights, height - 2 * STRIP);
        let below: i32 = heights[last..].iter().sum();
        list.set_margin_bottom(view - below);

        let strip = |arrow: &'static [(i32, i32, i32, i32)]| {
            let strip = gtk::DrawingArea::builder()
                .content_height(STRIP)
                .css_classes(["scroll"])
                .build();
            strip.set_draw_func(move |area, cr, _, _| fill(area, cr, arrow, 0));
            strip
        };
        let (up, down) = (strip(UP), strip(DOWN));
        popover.set_child(gtk::Widget::NONE);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .min_content_height(view)
            .max_content_height(view)
            .child(list)
            .build();
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        wheel.connect_scroll(|_, _, _| glib::Propagation::Stop);
        scrolled.add_controller(wheel);
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.append(&up);
        frame.append(&scrolled);
        frame.append(&down);
        popover.set_child(Some(&frame));

        let me = Rc::new(Scroller {
            scrolled,
            up,
            down,
            items,
            tops,
            view,
            last,
            top: Cell::new(0),
            timer: RefCell::new(None),
        });
        for (strip, down) in [(&me.up, false), (&me.down, true)] {
            let press = gtk::GestureClick::new();
            let weak = Rc::downgrade(&me);
            press.connect_pressed(move |_, _, _, _| {
                if let Some(me) = weak.upgrade()
                    && me.step(down)
                {
                    me.again(down, FIRST);
                }
            });
            let weak = Rc::downgrade(&me);
            press.connect_end(move |_, _| {
                if let Some(me) = weak.upgrade() {
                    me.stop();
                }
            });
            strip.add_controller(press);
            let motion = gtk::EventControllerMotion::new();
            let selection = selection.clone();
            motion.connect_enter(move |_, _, _| selection.select(None));
            strip.add_controller(motion);
        }
        me.show(0);
        me
    }

    /// Scroll item `top` to the top.
    pub fn show(&self, top: usize) {
        self.top.set(top);
        self.scrolled.vadjustment().set_value(self.tops[top].into());
        for (strip, more) in [(&self.up, top > 0), (&self.down, top < self.last)] {
            if more {
                strip.remove_css_class("off");
            } else {
                strip.add_css_class("off");
            }
        }
    }

    /// Scroll as little as shows `item` whole, by whole items.
    pub fn reveal(&self, item: &gtk::Widget) {
        let Some(i) = self.items.iter().position(|(w, _)| w == item) else {
            return;
        };
        let end = self.tops[i] + self.items[i].1;
        let mut top = self.top.get().min(i);
        while end - self.tops[top] > self.view {
            top += 1;
        }
        self.show(top);
    }

    /// Scroll by an item, if there are more.
    fn step(&self, down: bool) -> bool {
        let top = self.top.get();
        let to = if down {
            Some(top + 1).filter(|&to| to <= self.last)
        } else {
            top.checked_sub(1)
        };
        if let Some(to) = to {
            self.show(to);
        }
        to.is_some()
    }

    fn again(self: &Rc<Self>, down: bool, after: Duration) {
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(after, move || {
            if let Some(me) = weak.upgrade() {
                me.timer.take();
                if me.step(down) {
                    me.again(down, NEXT);
                }
            }
        });
        self.stop();
        self.timer.replace(Some(id));
    }

    fn stop(&self) {
        if let Some(id) = self.timer.take() {
            id.remove();
        }
    }
}

impl Drop for Scroller {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extent_as_xps_new_menu() {
        // Folder, Shortcut, a separator and 43 types: XP shows 560px, and stops with the 29 last.
        let mut heights = vec![19, 19, 9];
        heights.extend([19; 43]);
        let (tops, view, last) = extent(&heights, 600 - 6 - 30);
        assert_eq!(view, 560);
        assert_eq!(tops[3], 47);
        assert_eq!(heights.len() - last, 29);
    }
}
