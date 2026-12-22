//! The tray icons' area, as XP's notification area lays them out when it hides inactive icons:
//! the icons that show, packed against the clock, and at the tray's left edge a chevron that
//! shows the hidden ones too, and hides them again.
//!
//! Measured against XP's (`xp.sh film`, scene `tray-hidden`): the chevron is 19x20, 5px down,
//! in the tray's 19px left content margin, so it doesn't widen the tray. A click shows every
//! icon, the tray widening by an icon at once and then at 3px per 15.6ms tick (the system
//! timer's), and once the pointer has been off the tray for a second it narrows again as fast. The chevron points left while
//! the icons are hidden and right once they all show, until they are hidden again: it turns at
//! the end of each slide. While the tray widens, the icons are laid out as they will be and
//! show once they fit, from the right; while it narrows, the hidden icons ride left of the
//! others and go when they would cover them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};

/// An icon's square.
pub const ICON: i32 = 18;
/// The chevron's slot: the tray's left content margin.
const CHEVRON_SLOT: i32 = 19;
/// XP's slide: 3px per tick of Windows' 15.625ms timer.
const SLIDE_PX_PER_MS: f64 = 3.0 / 15.625;
/// How long the pointer stays off the tray before XP hides the icons again.
const COLLAPSE_DELAY: Duration = Duration::from_millis(1000);

pub struct Area {
    root: gtk::Box,
    chevron: gtk::Button,
    icons: gtk::Fixed,
    /// The icons, left to right, and whether each is hidden while the tray is collapsed.
    entries: RefCell<Vec<(gtk::Widget, bool)>>,
    /// The user asked to see the hidden icons.
    expanded: Cell<bool>,
    /// The icons' width now, sliding towards collapsed or expanded.
    width: Cell<i32>,
    slide: RefCell<Option<Slide>>,
    collapse: RefCell<Option<glib::SourceId>>,
    /// The chevron points right: the hidden icons show, or are sliding away.
    open: Cell<bool>,
}

struct Slide {
    from: i32,
    start: i64,
    tick: gtk::TickCallbackId,
}

impl Area {
    pub fn new() -> Rc<Area> {
        // The look-alike's arrow; XP's bitmaps have their own.
        let chevron = gtk::Button::builder()
            .child(&gtk::Image::from_icon_name("pan-start-symbolic"))
            .css_classes(["tray-chevron"])
            .focusable(false)
            .valign(gtk::Align::Start)
            .halign(gtk::Align::Start)
            .visible(false)
            .build();
        let slot = gtk::Box::builder().width_request(CHEVRON_SLOT).build();
        slot.append(&chevron);
        let icons = gtk::Fixed::builder()
            .valign(gtk::Align::Center)
            .height_request(ICON)
            .overflow(gtk::Overflow::Hidden)
            .build();
        let root = gtk::Box::builder().css_classes(["tray-icons"]).build();
        root.append(&slot);
        root.append(&icons);
        let area = Rc::new(Area {
            root,
            chevron,
            icons,
            entries: RefCell::default(),
            expanded: Cell::new(false),
            width: Cell::new(0),
            slide: RefCell::default(),
            collapse: RefCell::default(),
            open: Cell::new(false),
        });
        let weak = Rc::downgrade(&area);
        area.chevron.connect_clicked(move |_| {
            if let Some(area) = weak.upgrade() {
                area.set_expanded(!area.expanded.get());
            }
        });
        area.connect_pointer();
        area
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn chevron(&self) -> &gtk::Button {
        &self.chevron
    }

    /// The chevron points right.
    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    /// The icons, left to right, hidden ones included.
    pub fn icons(&self) -> Vec<gtk::Widget> {
        self.entries
            .borrow()
            .iter()
            .map(|(w, _)| w.clone())
            .collect()
    }

    /// A new icon, on the left of the others, as XP adds them.
    pub fn add(&self, icon: &impl IsA<gtk::Widget>, hidden: bool) {
        let icon = icon.upcast_ref::<gtk::Widget>();
        self.icons.put(icon, 0.0, 0.0);
        self.entries.borrow_mut().insert(0, (icon.clone(), hidden));
        self.changed();
    }

    pub fn remove(&self, icon: &impl IsA<gtk::Widget>) {
        let icon = icon.upcast_ref::<gtk::Widget>();
        self.entries.borrow_mut().retain(|(w, _)| w != icon);
        self.icons.remove(icon);
        self.changed();
    }

    pub fn set_hidden(&self, icon: &impl IsA<gtk::Widget>, hidden: bool) {
        let icon = icon.upcast_ref::<gtk::Widget>();
        let mut entries = self.entries.borrow_mut();
        let Some(entry) = entries.iter_mut().find(|(w, _)| w == icon) else {
            return;
        };
        if entry.1 == hidden {
            return;
        }
        entry.1 = hidden;
        drop(entries);
        self.changed();
    }

    /// The icons changed: jump to the width they need, without a slide, as XP does.
    fn changed(&self) {
        if !self.entries.borrow().iter().any(|(_, hidden)| *hidden) {
            self.expanded.set(false);
            self.open.set(false);
        }
        self.stop_slide();
        self.width.set(self.target());
        self.layout();
    }

    /// The icons' width at rest.
    fn target(&self) -> i32 {
        let entries = self.entries.borrow();
        let n = entries
            .iter()
            .filter(|(_, hidden)| self.expanded.get() || !hidden)
            .count();
        n as i32 * ICON
    }

    fn set_expanded(self: &Rc<Self>, expanded: bool) {
        self.cancel_collapse();
        if self.expanded.get() == expanded {
            return;
        }
        self.expanded.set(expanded);
        let mut from = self.width.get();
        if let Some(slide) = self.slide.take() {
            slide.tick.remove();
        }
        // XP widens by an icon at once, then slides (measured with two hidden icons).
        if expanded {
            from = (from + ICON).min(self.target());
        }
        let weak = Rc::downgrade(self);
        let tick = self.icons.add_tick_callback(move |_, clock| {
            let Some(area) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            area.step(clock)
        });
        // Now: an idle frame clock's last frame may be long past. Its times count the same.
        let start = glib::monotonic_time();
        *self.slide.borrow_mut() = Some(Slide { from, start, tick });
        self.width.set(from);
        self.layout();
    }

    fn step(&self, clock: &gdk::FrameClock) -> glib::ControlFlow {
        let (from, start) = match &*self.slide.borrow() {
            Some(slide) => (slide.from, slide.start),
            None => return glib::ControlFlow::Break,
        };
        let to = self.target();
        let travelled = ((clock.frame_time() - start) as f64 / 1000.0 * SLIDE_PX_PER_MS) as i32;
        let width = if to > from {
            (from + travelled).min(to)
        } else {
            (from - travelled).max(to)
        };
        self.width.set(width);
        if width == to {
            // The tick ends once this returns; its id is spent.
            self.slide.take();
            self.open.set(self.expanded.get());
            self.layout();
            return glib::ControlFlow::Break;
        }
        self.layout();
        glib::ControlFlow::Continue
    }

    fn stop_slide(&self) {
        if let Some(slide) = self.slide.take() {
            slide.tick.remove();
        }
        self.open.set(self.expanded.get());
    }

    /// Place the icons for the current width, and point the chevron.
    fn layout(&self) {
        let entries = self.entries.borrow();
        let width = self.width.get();
        let all = entries.len() as i32 * ICON;
        let shown = entries.iter().filter(|(_, hidden)| !hidden).count() as i32 * ICON;
        let sliding = self.slide.borrow().is_some();
        let (mut x_hidden, mut x_shown) = (0, width - shown);
        for (i, (icon, hidden)) in entries.iter().enumerate() {
            let x = if width == all {
                i as i32 * ICON
            } else if !sliding && !hidden {
                let x = x_shown;
                x_shown += ICON;
                x
            } else if !sliding {
                -ICON
            } else if self.expanded.get() {
                // Widening: as they will be, from the right.
                width - all + i as i32 * ICON
            } else if *hidden {
                let x = x_hidden;
                x_hidden += ICON;
                // Gone where it would cover the icons that stay.
                if x + ICON > width - shown { -ICON } else { x }
            } else {
                let x = x_shown;
                x_shown += ICON;
                x
            };
            let fits = x >= 0 && x + ICON <= width;
            icon.set_visible(fits);
            if fits {
                self.icons.move_(icon, x as f64, 0.0);
            }
        }
        let any_hidden = entries.iter().any(|(_, hidden)| *hidden);
        drop(entries);
        self.icons.set_size_request(width, ICON);
        self.chevron.set_visible(any_hidden);
        let open = self.open.get();
        if open != self.chevron.has_css_class("open") {
            if open {
                self.chevron.add_css_class("open");
            } else {
                self.chevron.remove_css_class("open");
            }
            if let Some(arrow) = self.chevron.child().and_downcast::<gtk::Image>() {
                arrow.set_icon_name(Some(if open {
                    "pan-end-symbolic"
                } else {
                    "pan-start-symbolic"
                }));
            }
        }
    }

    /// Once the pointer has left the tray for a second, the hidden icons go again.
    fn connect_pointer(self: &Rc<Self>) {
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_enter(move |_, _, _| {
            if let Some(area) = weak.upgrade() {
                area.cancel_collapse();
            }
        });
        let weak = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            let Some(area) = weak.upgrade() else {
                return;
            };
            if !area.expanded.get() {
                return;
            }
            area.cancel_collapse();
            let weak = Rc::downgrade(&area);
            let id = glib::timeout_add_local_once(COLLAPSE_DELAY, move || {
                if let Some(area) = weak.upgrade() {
                    area.collapse.take();
                    area.set_expanded(false);
                }
            });
            *area.collapse.borrow_mut() = Some(id);
        });
        // The whole tray, clock included, as XP's TrayNotifyWnd: the area's parent.
        let motion = RefCell::new(Some(motion));
        self.root.connect_realize(move |root| {
            if let (Some(tray), Some(motion)) = (root.parent(), motion.take()) {
                tray.add_controller(motion);
            }
        });
    }

    fn cancel_collapse(&self) {
        if let Some(id) = self.collapse.take() {
            id.remove();
        }
    }
}
