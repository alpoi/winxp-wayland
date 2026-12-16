//! The open windows, from labwc through `zwlr_foreign_toplevel_management_v1`.
//!
//! GTK doesn't implement this protocol (only panels need it), so it runs on a Wayland
//! connection of its own, dispatched from GLib's main loop. Sharing GTK's connection would need
//! a wakeup whenever GTK reads events meant for our queue, which GLib can't give us.

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::rc::Rc;

use gtk::glib;
use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

/// One window, as labwc last described it (after its `done` event).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub title: String,
    pub app_id: String,
    pub activated: bool,
    pub minimized: bool,
    pub maximized: bool,
    /// It wants the user's attention: it asked for focus and labwc refused.
    pub urgent: bool,
}

/// The state value labwc's patched wlroots sends for an urgent window, one that wants attention
/// (nix/patches/wlroots-foreign-toplevel-urgent.patch). The protocol itself has no such state.
const STATE_URGENT: u32 = 0x5850;

/// What changed, in the order labwc reported it.
pub enum Change {
    /// A new window or a new description of one.
    Updated(Id, Info),
    Closed(Id),
}

pub type Id = ObjectId;

struct Window {
    handle: ZwlrForeignToplevelHandleV1,
    /// What labwc has sent since the last `done`.
    pending: Info,
    /// Whether labwc has finished describing it once.
    announced: bool,
}

struct State {
    windows: HashMap<Id, Window>,
    changes: Vec<Change>,
}

/// The connection and the window list. Cheap to clone.
#[derive(Clone)]
pub struct Toplevels(Rc<Inner>);

struct Inner {
    conn: Connection,
    queue: RefCell<EventQueue<State>>,
    state: RefCell<State>,
    seat: Option<wl_seat::WlSeat>,
}

impl Toplevels {
    /// Connect and call `on_change` for every change, from the main loop. None when the
    /// compositor lacks the protocol (or there's no Wayland), leaving the task list empty.
    pub fn connect(on_change: impl Fn(Change) + 'static) -> Option<Toplevels> {
        let conn = Connection::connect_to_env()
            .map_err(|e| eprintln!("winxp-shell: no Wayland connection for the task list: {e}"))
            .ok()?;
        let (globals, queue) = registry_queue_init::<State>(&conn).ok()?;
        let qh = queue.handle();
        globals
            .bind::<ZwlrForeignToplevelManagerV1, _, _>(&qh, 1..=3, ())
            .map_err(|e| eprintln!("winxp-shell: no task list: {e}"))
            .ok()?;
        let seat = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=1, ()).ok();

        let inner = Rc::new(Inner {
            conn,
            queue: RefCell::new(queue),
            state: RefCell::new(State {
                windows: HashMap::new(),
                changes: Vec::new(),
            }),
            seat,
        });
        let toplevels = Toplevels(inner);

        let fd = toplevels.0.conn.backend().poll_fd().as_raw_fd();
        let weak = Rc::downgrade(&toplevels.0);
        glib_unix::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !Toplevels(inner).dispatch(&on_change) {
                eprintln!("winxp-shell: lost the task list's Wayland connection");
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        // Ask for the current windows now; the answers arrive through the watch above.
        toplevels.flush();
        Some(toplevels)
    }

    /// Read and handle what labwc sent, then report the changes outside any borrow, so
    /// `on_change` can make requests. False when the connection is gone.
    fn dispatch(&self, on_change: &impl Fn(Change)) -> bool {
        {
            let mut queue = self.0.queue.borrow_mut();
            if let Some(guard) = queue.prepare_read()
                && let Err(e) = guard.read()
                && !matches!(&e, wayland_client::backend::WaylandError::Io(io)
                    if io.kind() == std::io::ErrorKind::WouldBlock)
            {
                eprintln!("winxp-shell: task list: {e}");
                return false;
            }
            let mut state = self.0.state.borrow_mut();
            if queue.dispatch_pending(&mut state).is_err() {
                return false;
            }
        }
        let changes = std::mem::take(&mut self.0.state.borrow_mut().changes);
        for change in changes {
            on_change(change);
        }
        self.flush();
        true
    }

    fn flush(&self) {
        let _ = self.0.conn.flush();
    }

    fn handle(&self, id: &Id) -> Option<ZwlrForeignToplevelHandleV1> {
        let state = self.0.state.borrow();
        state.windows.get(id).map(|w| w.handle.clone())
    }

    /// Bring a window to the front and focus it, restoring it if minimized.
    pub fn activate(&self, id: &Id) {
        if let (Some(handle), Some(seat)) = (self.handle(id), &self.0.seat) {
            handle.activate(seat);
            self.flush();
        }
    }

    fn request(&self, id: &Id, f: impl FnOnce(&ZwlrForeignToplevelHandleV1)) {
        if let Some(handle) = self.handle(id) {
            f(&handle);
            self.flush();
        }
    }

    pub fn minimize(&self, id: &Id) {
        self.request(id, |h| h.set_minimized());
    }

    pub fn maximize(&self, id: &Id) {
        self.request(id, |h| h.set_maximized());
    }

    pub fn unmaximize(&self, id: &Id) {
        self.request(id, |h| h.unset_maximized());
    }

    pub fn close(&self, id: &Id) {
        self.request(id, |h| h.close());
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

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            state.windows.insert(
                toplevel.id(),
                Window {
                    handle: toplevel,
                    pending: Info::default(),
                    announced: false,
                },
            );
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event;
        let id = handle.id();
        if let Event::Closed = event {
            if let Some(window) = state.windows.remove(&id) {
                window.handle.destroy();
                if window.announced {
                    state.changes.push(Change::Closed(id));
                }
            }
            return;
        }
        let Some(window) = state.windows.get_mut(&id) else {
            return;
        };
        match event {
            Event::Title { title } => window.pending.title = title,
            Event::AppId { app_id } => window.pending.app_id = app_id,
            Event::State { state: states } => {
                let states: Vec<u32> = states
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| u32::from_ne_bytes(*b))
                    .collect();
                let has = |s: zwlr_foreign_toplevel_handle_v1::State| states.contains(&(s as u32));
                window.pending.activated = has(zwlr_foreign_toplevel_handle_v1::State::Activated);
                window.pending.minimized = has(zwlr_foreign_toplevel_handle_v1::State::Minimized);
                window.pending.maximized = has(zwlr_foreign_toplevel_handle_v1::State::Maximized);
                window.pending.urgent = states.contains(&STATE_URGENT);
            }
            Event::Done => {
                window.announced = true;
                state
                    .changes
                    .push(Change::Updated(id, window.pending.clone()));
            }
            _ => {}
        }
    }
}
