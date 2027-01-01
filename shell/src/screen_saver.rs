//! XP's screen savers: starting the one that's set once the user has been idle for as long as is
//! set (idle.rs; a program that shows a video holds it off through labwc), and showing it over
//! every screen. Display Properties' Screen Saver tab (display_saver.rs) sets and previews it.
//! Kept in `$XDG_STATE_HOME/winxp-wayland/screen-saver`, a line for each with a tab after its name;
//! XP's own, Windows XP after 10 minutes, until it's set.
//!
//! As XP's were seen to:
//!
//! - Windows XP (logon.scr) shows its logo on black, at 50,50 first, and every 10 s elsewhere at
//!   random, whole.
//! - A key, Shift and the like too, a button, or the pointer more than 4px from where it was ends
//!   it. The wheel doesn't.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::idle::Idle;
use crate::luna;

const MOVES: Duration = Duration::from_secs(10);
const START: (i32, i32) = (50, 50);
const STILL: f64 = 4.0;
/// In minutes.
pub const MOST_WAIT: i32 = 9999;

thread_local! {
    static WATCH: RefCell<Option<Rc<Idle>>> = RefCell::default();
    /// The windows of the one that's on, and what moves in them.
    static SHOWN: RefCell<Vec<(gtk::Window, Playing)>> = RefCell::default();
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Saver {
    Blank,
    WindowsXp,
}

impl Saver {
    /// In the order of Display Properties' list.
    pub const ALL: [Saver; 2] = [Saver::Blank, Saver::WindowsXp];

    pub fn name(self) -> &'static str {
        match self {
            Saver::Blank => "Blank",
            Saver::WindowsXp => "Windows XP",
        }
    }

    /// What its own messages are titled.
    pub fn title(self) -> &'static str {
        match self {
            Saver::Blank => "Blank Screen Saver",
            Saver::WindowsXp => "Windows XP",
        }
    }

    /// What it moves about.
    pub fn picture(self) -> Option<Pixbuf> {
        match self {
            Saver::Blank => None,
            Saver::WindowsXp => luna::saver_logo(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenSaver {
    pub saver: Option<Saver>,
    /// In minutes.
    pub wait: i32,
}

fn path() -> PathBuf {
    crate::state_path("screen-saver")
}

impl ScreenSaver {
    pub fn kept() -> Self {
        Self::parse(&std::fs::read_to_string(path()).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut kept = Self {
            saver: Some(Saver::WindowsXp),
            wait: 10,
        };
        for (name, value) in text.lines().filter_map(|line| line.split_once('\t')) {
            match name {
                "saver" => kept.saver = Saver::ALL.into_iter().find(|s| s.name() == value),
                "wait" => {
                    if let Ok(wait) = value.parse::<i32>() {
                        kept.wait = wait.clamp(1, MOST_WAIT);
                    }
                }
                _ => {}
            }
        }
        kept
    }

    fn text(self) -> String {
        let saver = self.saver.map_or("", Saver::name);
        format!("saver\t{saver}\nwait\t{}\n", self.wait)
    }

    /// Keep it, and start it from now on.
    pub fn keep(self) {
        crate::save_state(&path(), &self.text());
        self.watch();
    }

    fn watch(self) {
        let wait = Duration::from_secs(self.wait as u64 * 60);
        let watch = (self.saver).map(|saver| Idle::watch_then(wait, move || show(saver)));
        WATCH.set(watch);
    }
}

/// Start the saver that's set whenever it's time.
pub fn start() {
    ScreenSaver::kept().watch();
}

/// A saver that's on in an area, until this is dropped.
pub struct Playing(Option<glib::SourceId>);

impl Drop for Playing {
    fn drop(&mut self) {
        if let Some(timer) = self.0.take() {
            timer.remove();
        }
    }
}

/// Show `picture`, if any, on black in an area, at `start` first.
pub fn play(area: &gtk::DrawingArea, picture: Option<Pixbuf>, start: (i32, i32)) -> Playing {
    let size = picture.as_ref().map(|p| (p.width(), p.height()));
    let at = Rc::new(Cell::new(start));
    area.set_draw_func({
        let at = at.clone();
        move |_, cr, _, _| {
            if let Err(e) = draw(cr, picture.as_ref(), at.get()) {
                log!("cannot draw the screen saver: {e}");
            }
        }
    });
    area.queue_draw();
    let area = area.downgrade();
    Playing(size.map(|(width, height)| {
        glib::timeout_add_local(MOVES, move || {
            if let Some(area) = area.upgrade() {
                let along = |room: i32| glib::random_int_range(0, room.max(0) + 1);
                at.set((along(area.width() - width), along(area.height() - height)));
                area.queue_draw();
            }
            glib::ControlFlow::Continue
        })
    }))
}

fn draw(
    cr: &cairo::Context,
    picture: Option<&Pixbuf>,
    (x, y): (i32, i32),
) -> Result<(), cairo::Error> {
    cr.set_source_rgb(0.0, 0.0, 0.0);
    cr.paint()?;
    if let Some(picture) = picture {
        cr.set_source_pixbuf(picture, x.into(), y.into());
        cr.paint()?;
    }
    Ok(())
}

/// Show a saver over every screen until the user is back.
pub fn show(saver: Saver) {
    if SHOWN.with_borrow(|shown| !shown.is_empty()) {
        return;
    }
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let picture = saver.picture();
    let monitors = display.monitors();
    let shown = (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
        .enumerate()
        .map(|(i, monitor)| {
            let window = window(&monitor, i == 0);
            let area = gtk::DrawingArea::new();
            let playing = play(&area, picture.clone(), START);
            window.set_child(Some(&area));
            window.present();
            (window, playing)
        })
        .collect();
    SHOWN.set(shown);
}

/// Called as an event is handled, so the windows go once it has been: GTK hands out the pointer's
/// motion while its frame clock holds all other events back, and without the clock it would never
/// let them go again.
fn end() {
    let shown = SHOWN.take();
    glib::idle_add_local_once(move || {
        for (window, _) in shown {
            window.destroy();
        }
    });
}

fn window(monitor: &gdk::Monitor, keyboard: bool) -> gtk::Window {
    let window = gtk::Window::new();
    window.add_css_class("screen-saver");
    window.init_layer_shell();
    window.set_namespace(Some("winxp-screen-saver"));
    window.set_layer(Layer::Overlay);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    // Over the taskbar too.
    window.set_exclusive_zone(-1);
    if keyboard {
        window.set_keyboard_mode(KeyboardMode::Exclusive);
    }
    window.set_monitor(Some(monitor));
    window.set_cursor_from_name(Some("none"));

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(|_, _, _, _| {
        end();
        glib::Propagation::Stop
    });
    window.add_controller(keys);
    let press = gtk::GestureClick::builder().button(0).build();
    press.connect_pressed(|_, _, _, _| end());
    window.add_controller(press);
    let motion = gtk::EventControllerMotion::new();
    // Where the pointer was first heard to be.
    let first = Cell::new(None);
    let moved = move |x: f64, y: f64| {
        let (from_x, from_y) = first.get().unwrap_or((x, y));
        first.set(Some((from_x, from_y)));
        if (x - from_x).abs() > STILL || (y - from_y).abs() > STILL {
            end();
        }
    };
    let moved = Rc::new(moved);
    motion.connect_enter({
        let moved = moved.clone();
        move |_, x, y| moved(x, y)
    });
    motion.connect_motion(move |_, x, y| moved(x, y));
    window.add_controller(motion);
    window
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_is_set() {
        let first = ScreenSaver::parse("");
        assert_eq!((first.saver, first.wait), (Some(Saver::WindowsXp), 10));
        for saver in [None, Some(Saver::Blank), Some(Saver::WindowsXp)] {
            let kept = ScreenSaver { saver, wait: 25 };
            assert_eq!(ScreenSaver::parse(&kept.text()), kept);
        }
        assert_eq!(ScreenSaver::parse("wait\t0").wait, 1);
    }
}
