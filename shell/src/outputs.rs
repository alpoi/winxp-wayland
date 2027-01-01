//! The screens and their resolutions, from labwc through `zwlr_output_management_v1`, for Display
//! Properties' Settings (display_settings.rs). What's chosen there is kept in
//! `~/.local/state/winxp-wayland/display`, a line for each screen, "1024x768@60004 DESCRIPTION", and
//! set again when the session starts and when the screen is plugged in.
//!
//! As for the task list (toplevels.rs), it runs on a Wayland connection of its own, dispatched
//! from GLib's main loop.

use std::cell::RefCell;
use std::os::fd::AsRawFd;
use std::rc::Rc;

use gtk::glib;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, event_created_child};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1,
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};

/// A size in pixels, and a refresh rate in mHz, 0 for whichever suits the size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mode {
    pub size: (i32, i32),
    pub refresh: i32,
}

/// A screen that's on.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Its connector's name, as GDK gives it too.
    pub name: String,
    description: String,
    pub model: String,
    pub mode: Mode,
    /// The sizes it can have, smallest first.
    pub sizes: Vec<(i32, i32)>,
}

/// XP offers no smaller sizes, unless they're all asked for.
const SMALLEST: (i32, i32) = (800, 600);

struct Listed {
    proxy: ZwlrOutputModeV1,
    mode: Mode,
    preferred: bool,
}

struct Head {
    proxy: ZwlrOutputHeadV1,
    name: String,
    description: String,
    model: String,
    enabled: bool,
    modes: Vec<Listed>,
    current: Option<ZwlrOutputModeV1>,
    /// Whether what was kept for it has been set, or needn't be.
    settled: bool,
}

impl Head {
    fn mode(&self) -> Mode {
        let listed = |current: &ZwlrOutputModeV1| self.modes.iter().find(|m| m.proxy == *current);
        let current = self.current.as_ref().and_then(listed);
        current.map_or(Mode::default(), |m| m.mode)
    }

    fn screen(&self) -> Screen {
        let mode = self.mode();
        Screen {
            name: self.name.clone(),
            description: self.description.clone(),
            model: self.model.clone(),
            mode,
            sizes: sizes(self.modes.iter().map(|m| m.mode.size), mode.size),
        }
    }
}

/// The sizes to offer, smallest first, among them the one it has.
fn sizes(all: impl Iterator<Item = (i32, i32)>, current: (i32, i32)) -> Vec<(i32, i32)> {
    let mut sizes: Vec<_> = all
        .filter(|s| s.0 >= SMALLEST.0 && s.1 >= SMALLEST.1)
        .chain([current])
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    sizes
}

/// Which of a screen's modes to set for `wanted`: that very one, or else of its size the one the
/// screen prefers, or else the fastest. None when it has none of the size.
fn pick(modes: &[(Mode, bool)], wanted: Mode) -> Option<usize> {
    let ranked = modes.iter().enumerate();
    ranked
        .filter(|(_, (mode, _))| mode.size == wanted.size && mode.refresh > 0)
        .max_by_key(|(_, (mode, preferred))| (*mode == wanted, *preferred, mode.refresh))
        .map(|(i, _)| i)
}

type Done = Box<dyn FnOnce(bool)>;

#[derive(Default)]
struct State {
    heads: Vec<Head>,
    /// The state that labwc last described in full.
    serial: Option<u32>,
    /// How the configuration asked for went.
    answer: Option<Answer>,
}

enum Answer {
    Set,
    Refused,
    /// The screens had changed since the state it was asked for.
    Stale,
}

/// What was asked for, until it's answered.
struct Asked {
    name: String,
    mode: Mode,
    done: Done,
    /// Whether it must be asked again.
    stale: bool,
}

struct Inner {
    conn: Connection,
    queue: RefCell<EventQueue<State>>,
    state: RefCell<State>,
    manager: ZwlrOutputManagerV1,
    asked: RefCell<Option<Asked>>,
}

thread_local! {
    static OUTPUTS: RefCell<Option<Rc<Inner>>> = const { RefCell::new(None) };
}

/// Connect, for as long as the shell runs, and set the resolutions that were kept.
pub fn start() {
    let Some(inner) = Inner::connect() else {
        return;
    };
    let fd = inner.conn.backend().poll_fd().as_raw_fd();
    let weak = Rc::downgrade(&inner);
    glib_unix::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
        let Some(inner) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if inner.dispatch() {
            return glib::ControlFlow::Continue;
        }
        log!("lost the screens' Wayland connection");
        OUTPUTS.take();
        glib::ControlFlow::Break
    });
    OUTPUTS.set(Some(inner));
}

/// The screen with a connector of this name, or else the first that's on.
pub fn screen(connector: Option<&str>) -> Option<Screen> {
    let inner = OUTPUTS.with_borrow(Clone::clone)?;
    let state = inner.state.borrow();
    let on = || state.heads.iter().filter(|h| h.enabled);
    on().find(|h| Some(h.name.as_str()) == connector)
        .or_else(|| on().next())
        .map(Head::screen)
}

/// Give the screen called `name` a mode; `done` gets whether labwc could.
pub fn set(name: &str, mode: Mode, done: impl FnOnce(bool) + 'static) {
    match OUTPUTS.with_borrow(Clone::clone) {
        Some(inner) => inner.set(name, mode, Box::new(done)),
        None => done(false),
    }
}

/// Have the screen called `name` keep the mode it has now.
pub fn keep(name: &str) {
    let Some(screen) = screen(Some(name)).filter(|s| s.name == name) else {
        return;
    };
    let text = with_kept(&kept(), &screen.description, screen.mode);
    crate::save_state(&path(), &text);
}

fn path() -> std::path::PathBuf {
    crate::state_path("display")
}

fn kept() -> String {
    std::fs::read_to_string(path()).unwrap_or_default()
}

/// What `text`, the file, keeps for the screen described so.
fn kept_for(text: &str, description: &str) -> Option<Mode> {
    let (mode, _) = text
        .lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(_, of)| *of == description)?;
    let (size, refresh) = mode.split_once('@')?;
    let (width, height) = size.split_once('x')?;
    Some(Mode {
        size: (width.parse().ok()?, height.parse().ok()?),
        refresh: refresh.parse().ok()?,
    })
}

/// The file with this mode for the screen described so, in place of any other.
fn with_kept(text: &str, description: &str, mode: Mode) -> String {
    let of = |line: &str| line.split_once(' ').map(|(_, of)| of.to_owned());
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| of(line).as_deref() != Some(description))
        .map(str::to_owned)
        .collect();
    let ((width, height), refresh) = (mode.size, mode.refresh);
    lines.push(format!("{width}x{height}@{refresh} {description}"));
    lines.join("\n") + "\n"
}

impl Inner {
    fn connect() -> Option<Rc<Inner>> {
        let conn = Connection::connect_to_env()
            .map_err(|e| log!("no Wayland connection for the screens: {e}"))
            .ok()?;
        let (globals, queue) = registry_queue_init::<State>(&conn).ok()?;
        let manager = globals
            .bind::<ZwlrOutputManagerV1, _, _>(&queue.handle(), 3..=4, ())
            .map_err(|e| log!("can't set resolutions: {e}"))
            .ok()?;
        let _ = conn.flush();
        Some(Rc::new(Inner {
            conn,
            queue: RefCell::new(queue),
            state: RefCell::default(),
            manager,
            asked: RefCell::default(),
        }))
    }

    /// Read and handle what labwc sent. False when the connection is gone.
    fn dispatch(&self) -> bool {
        {
            let mut queue = self.queue.borrow_mut();
            if let Some(guard) = queue.prepare_read()
                && let Err(e) = guard.read()
                && !matches!(&e, wayland_client::backend::WaylandError::Io(io)
                    if io.kind() == std::io::ErrorKind::WouldBlock)
            {
                log!("screens: {e}");
                return false;
            }
            if queue
                .dispatch_pending(&mut self.state.borrow_mut())
                .is_err()
            {
                return false;
            }
        }
        // `done` runs outside any borrow, as it may ask for more.
        let answer = self.state.borrow_mut().answer.take();
        match answer {
            Some(Answer::Stale) => {
                if let Some(asked) = &mut *self.asked.borrow_mut() {
                    asked.stale = true;
                }
            }
            Some(answer) => {
                let asked = self.asked.take();
                if let Some(asked) = asked {
                    (asked.done)(matches!(answer, Answer::Set));
                }
            }
            None => {}
        }
        self.ask_again();
        self.settle();
        let _ = self.conn.flush();
        true
    }

    /// Set what was kept for a screen that's new, one at a time.
    fn settle(&self) {
        if self.asked.borrow().is_some() || self.state.borrow().serial.is_none() {
            return;
        }
        let text = kept();
        let wanted = {
            let mut state = self.state.borrow_mut();
            let mut new = state.heads.iter_mut().filter(|h| h.enabled && !h.settled);
            new.find_map(|head| {
                head.settled = true;
                let mode = kept_for(&text, &head.description)?;
                (mode != head.mode()).then(|| (head.name.clone(), mode))
            })
        };
        if let Some((name, mode)) = wanted {
            let shown = name.clone();
            let done = move |ok: bool| {
                if !ok {
                    log!("cannot set {shown} to {mode:?}, which was kept for it");
                }
            };
            self.set(&name, mode, Box::new(done));
        }
    }

    fn set(&self, name: &str, mode: Mode, done: Done) {
        let serial = self.state.borrow().serial;
        let free = self.asked.borrow().is_none();
        if free && serial.is_some_and(|serial| self.configure(serial, name, mode)) {
            self.asked.replace(Some(Asked {
                name: name.to_owned(),
                mode,
                done,
                stale: false,
            }));
            let _ = self.conn.flush();
        } else {
            done(false);
        }
    }

    /// Ask again for what was asked too late, of the state labwc has described since.
    fn ask_again(&self) {
        let now = self.state.borrow().serial;
        let Some(mut asked) = self.asked.take() else {
            return;
        };
        if let (true, Some(serial)) = (asked.stale, now) {
            if !self.configure(serial, &asked.name, asked.mode) {
                return (asked.done)(false);
            }
            asked.stale = false;
        }
        self.asked.replace(Some(asked));
    }

    /// Ask for the mode, and for the other screens as they are, as the protocol wants them all.
    /// False without such a screen.
    fn configure(&self, serial: u32, name: &str, mode: Mode) -> bool {
        let state = self.state.borrow();
        if !state.heads.iter().any(|h| h.enabled && h.name == name) {
            return false;
        }
        let qh = self.queue.borrow().handle();
        let configuration = self.manager.create_configuration(serial, &qh, ());
        for head in &state.heads {
            if !head.enabled {
                configuration.disable_head(&head.proxy);
                continue;
            }
            let configured = configuration.enable_head(&head.proxy, &qh, ());
            if head.name != name {
                continue;
            }
            let modes: Vec<_> = head.modes.iter().map(|m| (m.mode, m.preferred)).collect();
            match pick(&modes, mode) {
                Some(i) => configured.set_mode(&head.modes[i].proxy),
                None => configured.set_custom_mode(mode.size.0, mode.size.1, mode.refresh),
            }
        }
        configuration.apply();
        true
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrOutputManagerV1,
        event: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_output_manager_v1::Event::Head { head } => state.heads.push(Head {
                proxy: head,
                name: String::new(),
                description: String::new(),
                model: String::new(),
                enabled: false,
                modes: Vec::new(),
                current: None,
                settled: false,
            }),
            zwlr_output_manager_v1::Event::Done { serial } => state.serial = Some(serial),
            _ => {}
        }
    }

    event_created_child!(State, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwlrOutputHeadV1,
        event: zwlr_output_head_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_output_head_v1::Event;
        if matches!(event, Event::Finished) {
            state.heads.retain(|h| h.proxy != *proxy);
            proxy.release();
            return;
        }
        let Some(head) = state.heads.iter_mut().find(|h| h.proxy == *proxy) else {
            return;
        };
        match event {
            Event::Name { name } => head.name = name,
            Event::Description { description } => head.description = description,
            Event::Model { model } => head.model = model,
            Event::Enabled { enabled } => head.enabled = enabled != 0,
            Event::CurrentMode { mode } => head.current = Some(mode),
            Event::Mode { mode } => head.modes.push(Listed {
                proxy: mode,
                mode: Mode::default(),
                preferred: false,
            }),
            _ => {}
        }
    }

    event_created_child!(State, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwlrOutputModeV1,
        event: zwlr_output_mode_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_output_mode_v1::Event;
        if matches!(event, Event::Finished) {
            for head in &mut state.heads {
                head.modes.retain(|m| m.proxy != *proxy);
            }
            proxy.release();
            return;
        }
        let mut modes = state.heads.iter_mut().flat_map(|h| &mut h.modes);
        if let Some(listed) = modes.find(|m| m.proxy == *proxy) {
            match event {
                Event::Size { width, height } => listed.mode.size = (width, height),
                Event::Refresh { refresh } => listed.mode.refresh = refresh,
                Event::Preferred => listed.preferred = true,
                _ => {}
            }
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwlrOutputConfigurationV1,
        event: zwlr_output_configuration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_output_configuration_v1::Event;
        state.answer = Some(match event {
            Event::Succeeded => Answer::Set,
            Event::Cancelled => Answer::Stale,
            _ => Answer::Refused,
        });
        proxy.destroy();
    }
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrOutputConfigurationHeadV1,
        _: <ZwlrOutputConfigurationHeadV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: i32, height: i32, refresh: i32) -> Mode {
        Mode {
            size: (width, height),
            refresh,
        }
    }

    #[test]
    fn offers_each_size_once() {
        let all = [(1024, 768), (640, 480), (800, 600), (1024, 768), (720, 900)];
        let offered = sizes(all.into_iter(), (800, 600));
        assert_eq!(offered, [(800, 600), (1024, 768)]);
        // The one it has is there, even if it's no mode of the screen's, or a small one.
        assert_eq!(
            sizes(all.into_iter(), (640, 480)),
            [(640, 480), (800, 600), (1024, 768)]
        );
    }

    #[test]
    fn picks_the_best_mode_of_a_size() {
        let modes = [
            (mode(1920, 1080, 60000), false),
            (mode(1920, 1080, 144000), false),
            (mode(2560, 1440, 60000), true),
            (mode(2560, 1440, 165000), false),
            (mode(800, 600, 0), false),
        ];
        assert_eq!(pick(&modes, mode(1920, 1080, 0)), Some(1));
        assert_eq!(pick(&modes, mode(1920, 1080, 60000)), Some(0));
        assert_eq!(pick(&modes, mode(2560, 1440, 0)), Some(2));
        // Without a rate it's a custom mode, set as such.
        assert_eq!(pick(&modes, mode(800, 600, 0)), None);
    }

    #[test]
    fn keeps_a_mode_for_each_screen() {
        let one = with_kept("", "Dell U2720Q (DP-1)", mode(1920, 1080, 60000));
        let two = with_kept(&one, "Other (HDMI-A-1)", mode(1024, 768, 60004));
        let again = with_kept(&two, "Dell U2720Q (DP-1)", mode(800, 600, 0));
        assert_eq!(again.lines().count(), 2);
        assert_eq!(
            kept_for(&again, "Dell U2720Q (DP-1)"),
            Some(mode(800, 600, 0))
        );
        assert_eq!(
            kept_for(&again, "Other (HDMI-A-1)"),
            Some(mode(1024, 768, 60004))
        );
        assert_eq!(kept_for(&again, "Another"), None);
        assert_eq!(kept_for("nonsense Another", "Another"), None);
    }
}
