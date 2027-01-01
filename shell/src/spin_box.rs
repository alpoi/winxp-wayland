//! XP's edit with a spin box at its end (an up-down control, its buddy the edit): its arrows,
//! the Up and Down keys and the wheel too, take its number one further, and held, faster.
//!
//! As comctl32's was seen to: an arrow held counts on after 510 ms, every 110 ms, by 1 at first,
//! by 5 from 2.1 s and by 30 from 4.2 s, then from one multiple of that to the next. A number out
//! of its range counts as the end it's past. The arrows select it, the keys and the wheel don't.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};

const DELAY: Duration = Duration::from_millis(510);
const TICK: Duration = Duration::from_millis(110);
/// From which tick on, by how much.
const STEPS: [(u32, i32); 3] = [(34, 30), (15, 5), (0, 1)];
/// An arrow's width.
const ARROW: i32 = 17;

pub struct SpinBox {
    pub entry: gtk::Entry,
    arrows: [gtk::Button; 2],
    /// From 1.
    most: i32,
}

impl SpinBox {
    /// Put one on `page`, its edit 20px high and `width` wide, with the arrows `inside` its frame
    /// and its number beside them, or else after it.
    pub fn new(
        page: &gtk::Fixed,
        (x, y, width): (i32, i32, i32),
        inside: bool,
        value: i32,
        most: i32,
    ) -> Rc<Self> {
        let entry = gtk::Entry::builder()
            .text(value.to_string())
            .max_length(most.to_string().len() as i32)
            .activates_default(true)
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        entry.set_size_request(width, 20);
        page.put(&entry, x.into(), y.into());
        let (at, height) = if inside {
            entry.add_css_class("with-spin");
            EditableExt::set_alignment(&entry, 1.0);
            ((x + width - ARROW - 1, y + 1), 9)
        } else {
            ((x + width, y), 10)
        };
        let arrows = ["up", "down"].map(|class| {
            let arrow = gtk::Button::builder()
                .css_classes(["spin", class])
                .focusable(false)
                .width_request(ARROW)
                .height_request(height)
                .build();
            if inside {
                arrow.add_css_class("inside");
            }
            arrow
        });
        let spin = Rc::new(Self {
            entry,
            arrows,
            most,
        });
        for (i, by) in [1, -1].into_iter().enumerate() {
            let arrow = &spin.arrows[i];
            let down = at.1 + i as i32 * height;
            page.put(arrow, at.0.into(), down.into());
            spin.hold(arrow, by);
        }

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&spin);
        keys.connect_key_pressed(move |_, key, _, _| {
            let by = match key {
                gdk::Key::Up | gdk::Key::KP_Up => 1,
                gdk::Key::Down | gdk::Key::KP_Down => -1,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(spin) = weak.upgrade() {
                spin.step(by);
            }
            glib::Propagation::Stop
        });
        spin.entry.add_controller(keys);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let weak = Rc::downgrade(&spin);
        scroll.connect_scroll(move |_, _, notches| {
            if let Some(spin) = weak.upgrade().filter(|spin| spin.entry.has_focus()) {
                spin.step(if notches < 0.0 { 1 } else { -1 });
            }
            glib::Propagation::Stop
        });
        spin.entry.add_controller(scroll);
        spin
    }

    /// The number in it, as far as it can be read.
    pub fn value(&self) -> i32 {
        number(&self.entry.text(), self.most)
    }

    pub fn set_sensitive(&self, sensitive: bool) {
        self.entry.set_sensitive(sensitive);
        for arrow in &self.arrows {
            arrow.set_sensitive(sensitive);
        }
    }

    fn step(&self, by: i32) {
        let to = stepped(self.value(), by, self.most);
        self.entry.grab_focus_without_selecting();
        self.entry.set_text(&to.to_string());
    }

    /// Count while an arrow is held.
    fn hold(self: &Rc<Self>, arrow: &gtk::Button, way: i32) {
        // Which press this is, so that an earlier one's ticks stop.
        let press = Rc::new(Cell::new(0u32));
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        click.connect_pressed({
            let press = press.clone();
            move |_, _, _, _| {
                let Some(spin) = weak.upgrade() else {
                    return;
                };
                spin.step(way);
                spin.entry.select_region(0, -1);
                let this = press.get().wrapping_add(1);
                press.set(this);
                let (press, weak) = (press.clone(), weak.clone());
                glib::spawn_future_local(async move {
                    glib::timeout_future(DELAY).await;
                    for tick in 1.. {
                        let Some(spin) = weak.upgrade().filter(|_| press.get() == this) else {
                            return;
                        };
                        spin.step(way * step_at(tick));
                        spin.entry.select_region(0, -1);
                        drop(spin);
                        glib::timeout_future(TICK).await;
                    }
                });
            }
        });
        let stop = move || press.set(press.get().wrapping_add(1));
        // The button takes the press from the gesture, which then only hears that it's cancelled;
        // the button's state tells of the release.
        arrow.connect_state_flags_changed(move |arrow, before| {
            let active = gtk::StateFlags::ACTIVE;
            if before.contains(active) && !arrow.state_flags().contains(active) {
                stop();
            }
        });
        arrow.add_controller(click);
    }
}

fn step_at(tick: u32) -> i32 {
    let step = STEPS.iter().find(|(from, _)| tick >= *from);
    step.map_or(1, |(_, by)| *by)
}

/// The number `text` begins with, within 1 and `most`.
fn number(text: &str, most: i32) -> i32 {
    let digits = text.find(|c: char| !c.is_ascii_digit());
    let digits = &text[..digits.unwrap_or(text.len())];
    digits.parse().unwrap_or(1).clamp(1, most)
}

/// `value` taken further: by more than one, to a multiple of it.
fn stepped(value: i32, by: i32, most: i32) -> i32 {
    let step = by.abs();
    let to = value + by;
    let to = if by > 0 {
        (to + step - 1) / step * step
    } else {
        to.div_euclid(step) * step
    };
    to.clamp(1, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As an arrow held was seen to count in XP.
    #[test]
    fn counts_as_xp() {
        let mut value = 2;
        let mut at = Vec::new();
        for tick in 1..=36 {
            value = stepped(value, step_at(tick), 9999);
            at.push(value);
        }
        assert_eq!(at[13..18], [16, 25, 30, 35, 40]);
        assert_eq!(at[32..], [115, 150, 180, 210]);
    }

    #[test]
    fn stays_in_range() {
        assert_eq!(stepped(1, -1, 9999), 1);
        assert_eq!(stepped(9990, 30, 9999), 9999);
        assert_eq!(number("", 9999), 1);
        assert_eq!(number("0", 9999), 1);
        assert_eq!(number("99", 15), 15);
    }
}
