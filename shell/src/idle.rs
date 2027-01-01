//! Whether the user is at the computer, from labwc through `ext_idle_notify_v1`: it tells when
//! there has been no input for a while, and when input comes again. XP's notification area
//! counts an icon's unused time only while the user is active (shell32's IUserEventTimer), and
//! this is what tells ours. It starts the screen saver too (screen_saver.rs).
//!
//! As for the task list (toplevels.rs), it runs on a Wayland connection of its own, dispatched
//! from GLib's main loop.

use std::cell::RefCell;
use std::os::fd::AsRawFd;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

/// Whether the user has gone without input for the timeout. Without the protocol, never.
pub struct Idle {
    inner: Option<Inner>,
    idled: Box<dyn Fn()>,
    source: RefCell<Option<glib::SourceId>>,
}

impl Drop for Idle {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

struct Inner {
    conn: Connection,
    queue: RefCell<EventQueue<State>>,
    state: Rc<RefCell<State>>,
    _notification: ExtIdleNotificationV1,
}

#[derive(Default)]
struct State {
    idle: bool,
}

impl Idle {
    pub fn watch(timeout: Duration) -> Rc<Idle> {
        Self::watch_then(timeout, || {})
    }

    /// `idled` is called whenever the user has become idle.
    pub fn watch_then(timeout: Duration, idled: impl Fn() + 'static) -> Rc<Idle> {
        let idle = Rc::new(Idle {
            inner: Inner::connect(timeout),
            idled: Box::new(idled),
            source: RefCell::default(),
        });
        if let Some(inner) = &idle.inner {
            let fd = inner.conn.backend().poll_fd().as_raw_fd();
            let weak = Rc::downgrade(&idle);
            let source = glib_unix::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
                let Some(idle) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let was = idle.is_idle();
                match &idle.inner {
                    Some(inner) if inner.dispatch() => {
                        if idle.is_idle() && !was {
                            (idle.idled)();
                        }
                        glib::ControlFlow::Continue
                    }
                    _ => {
                        idle.source.take();
                        log!("lost the idle watch's Wayland connection");
                        glib::ControlFlow::Break
                    }
                }
            });
            idle.source.replace(Some(source));
        }
        idle
    }

    pub fn is_idle(&self) -> bool {
        self.inner
            .as_ref()
            .is_some_and(|inner| inner.state.borrow().idle)
    }
}

impl Inner {
    fn connect(timeout: Duration) -> Option<Inner> {
        let conn = Connection::connect_to_env()
            .map_err(|e| log!("no Wayland connection to watch for idle: {e}"))
            .ok()?;
        let (globals, queue) = registry_queue_init::<State>(&conn).ok()?;
        let qh = queue.handle();
        let notifier = globals
            .bind::<ExtIdleNotifierV1, _, _>(&qh, 1..=1, ())
            .map_err(|e| log!("can't tell when the user is idle: {e}"))
            .ok()?;
        let seat = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=1, ()).ok()?;
        let notification =
            notifier.get_idle_notification(timeout.as_millis() as u32, &seat, &qh, ());
        let _ = conn.flush();
        Some(Inner {
            conn,
            queue: RefCell::new(queue),
            state: Rc::default(),
            _notification: notification,
        })
    }

    /// Read and handle what labwc sent. False when the connection is gone.
    fn dispatch(&self) -> bool {
        let mut queue = self.queue.borrow_mut();
        if let Some(guard) = queue.prepare_read()
            && let Err(e) = guard.read()
            && !matches!(&e, wayland_client::backend::WaylandError::Io(io)
                if io.kind() == std::io::ErrorKind::WouldBlock)
        {
            log!("idle watch: {e}");
            return false;
        }
        let ok = queue.dispatch_pending(&mut self.state.borrow_mut()).is_ok();
        let _ = self.conn.flush();
        ok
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

impl Dispatch<ExtIdleNotifierV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtIdleNotifierV1,
        _: <ExtIdleNotifierV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => state.idle = true,
            ext_idle_notification_v1::Event::Resumed => state.idle = false,
            _ => {}
        }
    }
}
