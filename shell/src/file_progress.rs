//! XP's dialog while files are moved, copied or deleted: shell32's dialog 1020, each control at
//! its place in the 375x137 client area (dev/vm/xp.sh probe windows). labwc puts the window
//! where XP does, 30,33 from the desktop's corner (compositor/labwc/rc.xml).
//!
//! The Compressed (zipped) Folders' is the same dialog, zipfldr's own, with only the file's name;
//! Send To's Mail Recipient's says "Preparing to send:" and the file's path, and comes up under Send
//! Pictures via E-Mail while that asks.
//!
//! It appears once the job has run for a second, counting the question that came before it, and
//! goes with the job. It counts bytes for a copy, and files for the rest. A question pauses it.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gdk4_wayland::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::message_box;
use crate::{luna, truncated};

/// When the dialog appears.
const DELAY: Duration = Duration::from_secs(1);
/// How often it looks at the job.
const LOOK: Duration = Duration::from_millis(30);
/// An animation's frame: SysAnimate32's timer of 100ms, as XP's clock ticks.
const FRAME: Duration = Duration::from_millis(110);
/// How often it says how long is left, first this long after it appears.
const ESTIMATE: Duration = Duration::from_secs(2);

/// What a file counts for besides its bytes, about as in XP: of a 700 MB file and 1500 empty
/// ones, XP gives the empty ones the last 2 or 3 of the bar's 35 blocks.
pub const PER_FILE: u64 = 32 * 1024;

/// The bar's length, and that of a block with the gap after it.
const BAR: u64 = 285;
const STEP: u64 = 8;
const BLOCKS: u64 = 35;

/// How far a job is: its thread writes it, the dialog reads it.
#[derive(Default)]
pub struct Progress {
    pub cancel: gio::Cancellable,
    pub total: AtomicU64,
    pub done: AtomicU64,
    at: Mutex<At>,
}

/// The file it's at, and the names of the folders it's from and goes to.
#[derive(Clone, Default, PartialEq)]
struct At {
    path: String,
    name: String,
    from: String,
    to: Option<String>,
}

impl Progress {
    /// Begin a job of `total`, or the next: zipfldr fills the bar for each of the files sent.
    pub fn begin(&self, total: u64) {
        self.done.store(0, Relaxed);
        self.total.store(total, Relaxed);
    }

    /// Say which file the job has come to, and the folder it goes to, if any.
    pub fn come_to(&self, file: &gio::File, to: Option<&gio::File>) {
        let at = At {
            path: file.parse_name().into(),
            name: name(file),
            from: file.parent().as_ref().map(name).unwrap_or_default(),
            to: to.map(name),
        };
        *self.at.lock().expect("no panic while it's held") = at;
    }
}

fn name(file: &gio::File) -> String {
    file.basename()
        .map_or_else(|| file.uri().into(), |b| b.to_string_lossy().into_owned())
}

/// The jobs, by their titles and animations.
#[derive(Clone, Copy)]
pub enum Kind {
    Move,
    Copy,
    Recycle,
    /// The Recycle Bin's items, for good.
    Empty,
    Delete,
    /// Into a ZIP file.
    Compress,
    /// To a mail program.
    Mail,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::Move => "Moving...",
            Kind::Copy => "Copying...",
            Kind::Recycle | Kind::Empty | Kind::Delete => "Deleting...",
            Kind::Compress => "Compressing...",
            Kind::Mail => "Send Mail",
        }
    }

    fn animation(self) -> &'static str {
        match self {
            Kind::Move => "move",
            Kind::Copy | Kind::Mail => "copy",
            Kind::Recycle => "recycle",
            Kind::Empty => "empty",
            Kind::Delete => "delete",
            Kind::Compress => "compress",
        }
    }
}

/// The dialog of one job, there until it's dropped.
pub struct Dialog(Rc<Inner>);

struct Inner {
    owner: gtk::Window,
    kind: Kind,
    progress: Arc<Progress>,
    started: Instant,
    parts: OnceCell<Parts>,
    /// Whether a question or an error is open over it.
    paused: Cell<bool>,
    /// Whether one has just closed, and gave the dialog the keyboard.
    returned: Cell<bool>,
    /// A window that stays over it, whenever it appears.
    above: RefCell<Option<gtk::Window>>,
    timers: RefCell<Vec<glib::SourceId>>,
}

struct Parts {
    window: gtk::Window,
    name: gtk::Label,
    folders: gtk::Label,
    blocks: Vec<gtk::Box>,
    left: gtk::Label,
    shown: Cell<Instant>,
    at: RefCell<At>,
    estimate: RefCell<Estimate>,
}

impl Dialog {
    /// Follow a job that began at `started`, for files on the desktop, `owner`.
    pub fn new(owner: &gtk::Window, kind: Kind, progress: Arc<Progress>, started: Instant) -> Self {
        let inner = Rc::new(Inner {
            owner: owner.clone(),
            kind,
            progress,
            started,
            parts: OnceCell::new(),
            paused: Cell::new(false),
            returned: Cell::new(false),
            above: RefCell::default(),
            timers: RefCell::default(),
        });
        inner.every(LOOK, Inner::look);
        Dialog(inner)
    }

    /// Run `question`, a box over the window it's given: the dialog, which takes no clicks and
    /// stands still meanwhile, or without one the desktop.
    pub async fn over<T>(&self, question: impl AsyncFnOnce(&gtk::Window) -> T) -> T {
        self.over_own(async |window| question(window.unwrap_or(&self.0.owner)).await)
            .await
    }

    /// `over`, for a box that holds up nothing without the dialog: it's given None.
    pub async fn over_own<T>(&self, question: impl AsyncFnOnce(Option<&gtk::Window>) -> T) -> T {
        self.0.paused.set(true);
        // It names the file that's asked about.
        self.0.update();
        let window = self.0.parts.get().map(|p| p.window.clone());
        let answer = question(window.as_ref()).await;
        self.0.paused.set(false);
        self.0.returned.set(window.is_some());
        if let Some(parts) = self.0.parts.get() {
            // The time spent asking isn't the job's.
            parts.estimate.borrow_mut().restart();
        }
        answer
    }

    /// Put the dialog, once it appears, under `window`, which holds it up until it closes.
    pub fn stay_under(&self, window: &gtk::Window) {
        self.0.above.replace(Some(window.clone()));
        if let Some(parts) = self.0.parts.get() {
            message_box::over(window, &parts.window);
        }
        window.connect_unmap({
            let this = Rc::downgrade(&self.0);
            move |_| {
                if let Some(this) = this.upgrade() {
                    this.above.take();
                    match this.parts.get() {
                        Some(parts) => {
                            this.returned.set(true);
                            parts.window.present();
                        }
                        None => message_box::give_keyboard(&this.owner),
                    }
                }
            }
        });
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.0.close();
    }
}

impl Inner {
    /// Whether something is asked over it.
    fn held(&self) -> bool {
        self.paused.get() || self.above.borrow().is_some()
    }

    fn every(self: &Rc<Self>, time: Duration, run: fn(&Rc<Self>)) {
        let this: Weak<Self> = Rc::downgrade(self);
        let timer = glib::timeout_add_local(time, move || {
            if let Some(this) = this.upgrade()
                && !this.paused.get()
            {
                run(&this);
            }
            glib::ControlFlow::Continue
        });
        self.timers.borrow_mut().push(timer);
    }

    fn look(self: &Rc<Self>) {
        if self.parts.get().is_none() {
            if self.started.elapsed() < DELAY {
                return;
            }
            let _ = self.parts.set(self.show());
            if let (Some(above), Some(parts)) = (&*self.above.borrow(), self.parts.get()) {
                message_box::over(above, &parts.window);
                above.present();
            }
        }
        self.returned.set(false);
        self.update();
    }

    /// Show how far the job is, if the dialog is open.
    fn update(&self) {
        let Some(parts) = self.parts.get() else {
            return;
        };
        let at = self
            .progress
            .at
            .lock()
            .expect("no panic while it's held")
            .clone();
        // Emptying the Recycle Bin, it names no files.
        if !matches!(self.kind, Kind::Empty) && *parts.at.borrow() != at {
            let shorten = |text: &str, width| shorten(&parts.name, text, width);
            let mail = matches!(self.kind, Kind::Mail);
            parts.name.set_text(&if mail {
                "Preparing to send:".into()
            } else {
                shorten(&at.name, 354)
            });
            parts.folders.set_text(&match &at.to {
                _ if mail => shorten(&at.path, 354),
                _ if matches!(self.kind, Kind::Compress) => String::new(),
                Some(to) => format!(
                    "From '{}' to '{}'",
                    shorten(&at.from, 118),
                    shorten(to, 118)
                ),
                None => format!("From '{}'", shorten(&at.from, 118)),
            });
            parts.at.replace(at);
        }
        let done = self.progress.done.load(Relaxed);
        let total = self.progress.total.load(Relaxed);
        let filled = blocks(BAR, done, total).min(BLOCKS);
        for (i, block) in parts.blocks.iter().enumerate() {
            block.set_visible((i as u64) < filled);
        }
        // These don't say how long is left.
        if !matches!(self.kind, Kind::Compress | Kind::Mail)
            && parts.shown.get().elapsed() >= ESTIMATE
        {
            parts.shown.set(Instant::now());
            if let Some(text) = parts.estimate.borrow_mut().left(done, total) {
                parts.left.set_text(&text);
            }
        }
    }

    fn show(self: &Rc<Self>) -> Parts {
        let window = gtk::Window::builder()
            .title(self.kind.title())
            .resizable(false)
            .build();
        window.add_css_class("file-progress");
        let fixed = gtk::Fixed::new();
        fixed.set_size_request(375, 137);
        let frames = luna::animation(self.kind.animation(), 60);
        if let Some(first) = frames.first() {
            let picture = gtk::Picture::for_paintable(first);
            picture.set_can_shrink(false);
            fixed.put(&picture, 11.0, 0.0);
            let picture = picture.downgrade();
            let frame = Cell::new(0);
            // Its own timer, stopped with the others.
            let this = Rc::downgrade(self);
            let timer = glib::timeout_add_local(FRAME, move || {
                if let (Some(picture), Some(this)) = (picture.upgrade(), this.upgrade())
                    && !this.held()
                {
                    frame.set((frame.get() + 1) % frames.len());
                    picture.set_paintable(Some(&frames[frame.get()]));
                }
                glib::ControlFlow::Continue
            });
            self.timers.borrow_mut().push(timer);
        }
        let label = |y: f64| {
            let label = gtk::Label::builder().xalign(0.0).yalign(0.0).build();
            fixed.put(&label, 11.0, y);
            label
        };
        let (name, folders, left) = (label(62.0), label(78.0), label(120.0));
        if matches!(self.kind, Kind::Empty) {
            name.set_text("Emptying the Recycle Bin");
        }

        let track = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        track.add_css_class("track");
        track.set_size_request(BAR as i32, 13);
        fixed.put(&track, 11.0, 102.0);
        let blocks = (0..BLOCKS)
            .map(|i| {
                let block = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                block.add_css_class("block");
                block.set_size_request(6, 7);
                block.set_visible(false);
                fixed.put(&block, (15 + i * STEP) as f64, 105.0);
                block
            })
            .collect();

        let cancel = gtk::Button::with_label("Cancel");
        cancel.set_size_request(60, 23);
        fixed.put(&cancel, 303.0, 102.0);
        cancel.connect_clicked({
            let this = Rc::downgrade(self);
            move |_| {
                if let Some(this) = this.upgrade() {
                    this.cancel();
                }
            }
        });
        window.connect_close_request({
            let this = Rc::downgrade(self);
            move |_| {
                if let Some(this) = this.upgrade()
                    && !this.held()
                {
                    this.cancel();
                }
                glib::Propagation::Stop
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed({
            let this = Rc::downgrade(self);
            move |_, key, _, _| match this.upgrade() {
                Some(this) if key == gdk::Key::Escape => {
                    this.cancel();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        window.add_controller(keys);
        window.set_child(Some(&fixed));
        window.set_default_widget(Some(&cancel));
        gtk::prelude::GtkWindowExt::set_focus(&window, Some(&cancel));
        message_box::follow_input(&window);
        // XP's button shows no focus, even in a job begun from the keyboard.
        window.set_focus_visible(false);
        window.connect_focus_visible_notify(|window| {
            if window.gets_focus_visible() {
                window.set_focus_visible(false);
            }
        });
        window.present();
        // As message_box.rs does: labwc places it by this.
        if let Some(toplevel) = window
            .surface()
            .and_downcast::<gdk4_wayland::WaylandToplevel>()
        {
            toplevel.set_application_id(match self.kind {
                Kind::Compress => "winxp-zip-progress",
                Kind::Mail => "winxp-mail-progress",
                _ => "winxp-file-progress",
            });
        }
        Parts {
            window,
            name,
            folders,
            blocks,
            left,
            shown: Cell::new(Instant::now()),
            at: RefCell::default(),
            estimate: RefCell::new(Estimate::new(self.started)),
        }
    }

    /// End the job: the dialog goes at once, the job when its thread next looks.
    fn cancel(&self) {
        self.progress.cancel.cancel();
        self.close();
    }

    fn close(&self) {
        for timer in self.timers.take() {
            timer.remove();
        }
        let Some(parts) = self.parts.get() else {
            return;
        };
        let active = parts.window.is_active() || self.returned.get();
        let open = parts.window.is_visible();
        parts.window.destroy();
        if open && active {
            message_box::give_keyboard(&self.owner);
        }
    }
}

/// `text` cut to `width` pixels with "..." after it, as PathCompactPath cuts a name.
fn shorten(label: &gtk::Label, text: &str, width: i32) -> String {
    let layout = pango::Layout::new(&label.pango_context());
    layout.set_text(text);
    if layout.pixel_size().0 <= width {
        return text.to_owned();
    }
    truncated::with_dots(&layout, text, width)
}

/// How many blocks are filled of a bar `bar` px long: its share of that, rounded up to a whole
/// block.
pub fn blocks(bar: u64, done: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    let filled =
        (u128::from(done.min(total)) * u128::from(bar) + u128::from(total / 2)) / u128::from(total);
    (filled as u64).div_ceil(STEP)
}

/// How long is left, from the job's speed.
struct Estimate {
    since: Instant,
    done: u64,
    /// Bytes a second, smoothed.
    speed: Option<f64>,
    shown: bool,
}

impl Estimate {
    fn new(started: Instant) -> Self {
        Estimate {
            since: started,
            done: 0,
            speed: None,
            shown: false,
        }
    }

    /// Leave out the time until now.
    fn restart(&mut self) {
        self.since = Instant::now();
    }

    fn left(&mut self, done: u64, total: u64) -> Option<String> {
        let seconds = self.since.elapsed().as_secs_f64();
        self.since = Instant::now();
        self.after(seconds, done, total)
    }

    /// What to say `seconds` after the last time; None to leave what's there. XP's speed follows
    /// the last seconds' slowly, and it says nothing of a job it first sees near its end.
    fn after(&mut self, seconds: f64, done: u64, total: u64) -> Option<String> {
        let now = done.saturating_sub(self.done) as f64 / seconds.max(0.001);
        self.done = done;
        let speed = self.speed.map_or(now, |old| (old * 2.0 + now) / 3.0);
        self.speed = Some(speed);
        if speed <= 0.0 {
            return None;
        }
        let left = total.saturating_sub(done) as f64 / speed;
        if !self.shown && left <= 5.0 {
            return None;
        }
        self.shown = true;
        Some(time_left(left))
    }
}

/// XP's words for it: seconds in fives, and from a minute on, minutes, both rounded up.
fn time_left(seconds: f64) -> String {
    let fives = ((seconds / 5.0).ceil() as u64).max(1) * 5;
    if fives <= 60 {
        format!("{fives} Seconds Remaining")
    } else {
        format!("{} Minutes Remaining", (seconds / 60.0).ceil() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_fill_as_xps() {
        assert_eq!(blocks(BAR, 0, 0), 0);
        assert_eq!(blocks(BAR, 0, 100), 0);
        assert_eq!(blocks(BAR, 1, 100), 1);
        assert_eq!(blocks(BAR, 50, 100), 18);
        assert_eq!(blocks(BAR, 100, 100), 36);
        assert_eq!(blocks(BAR, 200, 100), 36);
        // The Extraction Wizard's, with one of two files out.
        assert_eq!(blocks(246, 1, 2), 16);
    }

    #[test]
    fn time_left_is_xps() {
        for (seconds, text) in [
            (0.2, "5 Seconds Remaining"),
            (21.0, "25 Seconds Remaining"),
            (59.0, "60 Seconds Remaining"),
            (61.0, "2 Minutes Remaining"),
            (120.0, "2 Minutes Remaining"),
        ] {
            assert_eq!(time_left(seconds), text);
        }
    }

    /// XP's 700 MB copy: the blocks filled every 2 s, and what it said.
    #[test]
    fn estimates_are_near_xps() {
        let mut estimate = Estimate::new(Instant::now());
        assert_eq!(
            estimate.after(3.2, 50, 350).as_deref(),
            Some("20 Seconds Remaining")
        );
        // Slower for a while: it follows slowly.
        assert_eq!(
            estimate.after(2.0, 65, 350).as_deref(),
            Some("25 Seconds Remaining")
        );
        // A job that's nearly done when first seen.
        let mut short = Estimate::new(Instant::now());
        assert_eq!(short.after(3.0, 200, 300), None);
    }
}
