//! The task list: a button for each open window, as XP's taskbar band shows them.
//!
//! Measured against XP at 800x600: each button is 160px wide and the taskbar's full 30px
//! tall, and the buttons touch. When they don't fit, the band is split evenly, the leftover
//! pixels going one each to the last buttons. The 16px icon sits at 10,7, and at 11,8 when the
//! button is pressed or its window is active ("checked"), as Windows offsets a pushed button's
//! content.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::luna;
use crate::popup_menu::{self, Entry, Glyph, Item};
use crate::stretched::Stretched;
use crate::toplevels::{Change, Id, Info, Toplevels};
use crate::truncated::Truncated;

/// XP's widest task button.
const MAX_WIDTH: i32 = 160;

/// [TaskBand::Toolbar.Button] SizingMargins: 17 columns on the left and 5 on the right stay
/// unscaled.
const SLICES: (i32, i32) = (17, 5);

struct Task {
    button: gtk::Button,
    icon: gtk::Image,
    label: Truncated,
    /// The Luna frame, when extracted; otherwise style.css draws a look-alike.
    frame: Option<(Stretched, Rc<luna::TaskFrames>)>,
    info: Info,
}

struct State {
    tasks: HashMap<Id, Task>,
    toplevels: Option<Toplevels>,
    frames: Option<Rc<luna::TaskFrames>>,
}

pub fn build() -> gtk::Widget {
    let band = gtk::Box::builder()
        .css_classes(["tasks"])
        .hexpand(true)
        .build();
    band.set_layout_manager(Some(glib::Object::new::<TaskLayout>()));

    let state = Rc::new(RefCell::new(State {
        tasks: HashMap::new(),
        toplevels: None,
        frames: luna::task_frames().map(Rc::new),
    }));
    // The connection's callback owns the state, for as long as the shell runs.
    let toplevels = Toplevels::connect({
        let state = state.clone();
        let band = band.downgrade();
        move |change| {
            if let Some(band) = band.upgrade() {
                apply(&state, &band, change);
            }
        }
    });
    state.borrow_mut().toplevels = toplevels;
    band.upcast()
}

/// Lays the buttons out as XP does (see the module's comment).
mod imp {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{MAX_WIDTH, children};

    #[derive(Default)]
    pub struct TaskLayout;

    #[glib::object_subclass]
    impl ObjectSubclass for TaskLayout {
        const NAME: &'static str = "WinxpTaskLayout";
        type Type = super::TaskLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for TaskLayout {}

    impl LayoutManagerImpl for TaskLayout {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            _: i32,
        ) -> (i32, i32, i32, i32) {
            let count = children(widget).count() as i32;
            match orientation {
                gtk::Orientation::Horizontal => (0, count * MAX_WIDTH, -1, -1),
                _ => (0, 0, -1, -1),
            }
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _: i32) {
            let visible: Vec<gtk::Widget> = children(widget).collect();
            let count = visible.len() as i32;
            if count == 0 {
                return;
            }
            let base = (width / count).min(MAX_WIDTH);
            let extra = if base < MAX_WIDTH {
                width - base * count
            } else {
                0
            };
            let mut x = 0;
            for (i, child) in visible.iter().enumerate() {
                let w = base + i32::from(i as i32 >= count - extra);
                child.size_allocate(&gtk::Allocation::new(x, 0, w, height), -1);
                x += w;
            }
        }
    }
}

glib::wrapper! {
    pub struct TaskLayout(ObjectSubclass<imp::TaskLayout>) @extends gtk::LayoutManager;
}

fn children(widget: &gtk::Widget) -> impl Iterator<Item = gtk::Widget> {
    std::iter::successors(widget.first_child(), |w| w.next_sibling()).filter(|w| w.is_visible())
}

fn apply(state: &Rc<RefCell<State>>, band: &gtk::Box, change: Change) {
    match change {
        Change::Updated(id, info) => {
            let mut s = state.borrow_mut();
            if !s.tasks.contains_key(&id) {
                let task = new_task(state, &id, s.frames.clone());
                band.append(&task.button);
                s.tasks.insert(id.clone(), task);
            }
            let task = s.tasks.get_mut(&id).expect("just added");
            update(task, info);
        }
        Change::Closed(id) => {
            if let Some(task) = state.borrow_mut().tasks.remove(&id) {
                band.remove(&task.button);
            }
        }
    }
}

fn new_task(state: &Rc<RefCell<State>>, id: &Id, frames: Option<Rc<luna::TaskFrames>>) -> Task {
    let icon = gtk::Image::builder()
        .pixel_size(16)
        .valign(gtk::Align::Start)
        .build();
    let label = Truncated::new();
    label.set_hexpand(true);
    label.set_valign(gtk::Align::Start);
    let content = gtk::Box::builder().css_classes(["content"]).build();
    content.append(&icon);
    content.append(&label);

    let overlay = gtk::Overlay::new();
    let frame = frames.map(|frames| {
        let frame = Stretched::new(frames.normal.clone());
        frame.set_slices(SLICES.0, SLICES.1);
        (frame, frames)
    });
    match &frame {
        Some((frame, _)) => {
            overlay.set_child(Some(frame));
            overlay.add_overlay(&content);
        }
        None => overlay.set_child(Some(&content)),
    }

    let button = gtk::Button::builder()
        .child(&overlay)
        .css_classes(["task"])
        .build();
    if let Some((frame, frames)) = frame.clone() {
        button.connect_state_flags_changed(move |button, _| {
            frame.set_texture(frames.pick(button));
        });
    }
    button.connect_clicked({
        let state = Rc::downgrade(state);
        let id = id.clone();
        move |_| {
            let Some(state) = state.upgrade() else {
                return;
            };
            let s = state.borrow();
            let (Some(toplevels), Some(task)) = (&s.toplevels, s.tasks.get(&id)) else {
                return;
            };
            // As in XP: the active window's button minimizes it, any other brings it forward.
            if task.info.activated && !task.info.minimized {
                toplevels.minimize(&id);
            } else {
                toplevels.activate(&id);
            }
        }
    });

    let right = gtk::GestureClick::builder().button(3).build();
    right.connect_released({
        let state = Rc::downgrade(state);
        let id = id.clone();
        move |g, _, x, y| {
            if let (Some(state), Some(button)) = (state.upgrade(), g.widget()) {
                window_menu(&state.borrow(), &id, &button, x, y);
            }
        }
    });
    button.add_controller(right);

    Task {
        button,
        icon,
        label,
        frame,
        info: Info::default(),
    }
}

/// The window's menu, opened by right-clicking its button. As in XP, the window comes forward
/// first unless it's minimized, and the items follow its state: Restore unless it is restored,
/// Minimize or Maximize unless it already is, and in bold Restore for a minimized window, else
/// Close. Move and Size stay disabled: labwc offers clients no way to start them.
fn window_menu(state: &State, id: &Id, button: &gtk::Widget, x: f64, y: f64) {
    let (Some(toplevels), Some(task)) = (&state.toplevels, state.tasks.get(id)) else {
        return;
    };
    let Info {
        minimized,
        maximized,
        activated,
        ..
    } = task.info;
    if !minimized && !activated {
        toplevels.activate(id);
    }
    let item = |label, glyph, enabled, default, action: fn(&Toplevels, &Id)| {
        let (toplevels, id) = (toplevels.clone(), id.clone());
        Item {
            label,
            accel: None,
            glyph,
            enabled,
            default,
            action: Box::new(move || action(&toplevels, &id)),
        }
    };
    let restore: fn(&Toplevels, &Id) = if minimized {
        |t, id| t.activate(id)
    } else {
        |t, id| t.unmaximize(id)
    };
    let entries = vec![
        Entry::Item(item(
            "_Restore",
            Some(Glyph::Restore),
            minimized || maximized,
            minimized,
            restore,
        )),
        Entry::Item(item("_Move", None, false, false, |_, _| {})),
        Entry::Item(item("_Size", None, false, false, |_, _| {})),
        Entry::Item(item(
            "Mi_nimize",
            Some(Glyph::Minimize),
            !minimized,
            false,
            |t, id| t.minimize(id),
        )),
        Entry::Item(item(
            "Ma_ximize",
            Some(Glyph::Maximize),
            !maximized,
            false,
            |t, id| {
                t.maximize(id);
                t.activate(id);
            },
        )),
        Entry::Separator,
        Entry::Item(Item {
            accel: Some("Alt+F4"),
            ..item("_Close", Some(Glyph::Close), true, !minimized, |t, id| {
                t.close(id)
            })
        }),
    ];
    popup_menu::popup(button, x, y, entries);
}

fn update(task: &mut Task, info: Info) {
    if task.info.app_id != info.app_id || task.icon.gicon().is_none() {
        task.icon.set_from_gicon(&app_icon(&info.app_id));
    }
    task.label.set_text(&info.title);
    task.button.set_tooltip_text(Some(&info.title));
    let checked = info.activated && !info.minimized;
    if checked {
        task.button.add_css_class("checked");
    } else {
        task.button.remove_css_class("checked");
    }
    task.info = info;
    if let Some((frame, frames)) = &task.frame {
        frame.set_texture(frames.pick(&task.button));
    }
}

/// The icon of the window's program: its desktop entry's, else an icon named like its app ID.
fn app_icon(app_id: &str) -> gio::Icon {
    let entry = gio_unix::DesktopAppInfo::new(&format!("{app_id}.desktop"))
        .or_else(|| gio_unix::DesktopAppInfo::new(&format!("{}.desktop", app_id.to_lowercase())));
    if let Some(icon) = entry.and_then(|e| e.icon()) {
        return icon;
    }
    let theme = gtk::IconTheme::for_display(&gtk::gdk::Display::default().expect("display"));
    let name = if !app_id.is_empty() && theme.has_icon(app_id) {
        app_id
    } else {
        "application-x-executable"
    };
    gio::ThemedIcon::new(name).upcast()
}

impl luna::TaskFrames {
    /// The frame for a button's state: pressed, else checked (its window is active), hot or not.
    fn pick(&self, button: &gtk::Button) -> &gtk::gdk::Texture {
        let flags = button.state_flags();
        let hot = flags.contains(gtk::StateFlags::PRELIGHT);
        if flags.contains(gtk::StateFlags::ACTIVE) {
            &self.pressed
        } else if button.has_css_class("checked") {
            if hot {
                &self.checked_hot
            } else {
                &self.checked
            }
        } else if hot {
            &self.hot
        } else {
            &self.normal
        }
    }
}
