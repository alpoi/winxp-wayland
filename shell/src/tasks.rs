//! The task list: a button for each open window, as XP's taskbar band shows them.
//!
//! Measured against XP at 800x600: each button is 160px wide and the taskbar's full 30px
//! tall, and the buttons touch. When they don't fit, the band is split evenly, the leftover
//! pixels going one each to the last buttons. The 16px icon sits at 10,7, and at 11,8 when the
//! button is pressed or its window is active ("checked"), as Windows offsets a pushed button's
//! content.
//!
//! As XP does with "Group similar taskbar buttons" (its default), a program's windows sit
//! together, a new one after the others, and when the buttons would get narrower than
//! [GROUP_BELOW] a program's windows get a single button: a count in bold, the program's name
//! and an arrow, which opens a menu of the windows (group_menu.rs). XP groups the program used
//! least recently first, and keeps a group until every button would be full width again,
//! ungrouping the program used most recently first (see [regroup]).
//!
//! A window that wants attention (labwc refused it focus) flashes its button, and its group's,
//! as XP does when it refuses a program SetForegroundWindow: [FLASHES] times, then lit until
//! the window is activated.
//!
//! It also keeps the windows in XP's Z order, for the task switcher (switcher.rs), and opens a
//! window's menu from its title bar or Alt+Space (labwc's rc.xml runs `winxp-shell --window-menu`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::group_menu;
use crate::luna;
use crate::popup_menu::{self, Entry, Glyph, Item};
use crate::stretched::Stretched;
use crate::toplevels::{Change, Id, Info, Toplevels};
use crate::truncated::Truncated;

/// XP's widest task button.
const MAX_WIDTH: i32 = 160;

/// Buttons narrower than this get grouped. Measured with `xp.sh probe items` on XP's task
/// band, four windows on a band narrowed a pixel at a time: grouped at 435px (108.75 each), not
/// at 436px (109).
const GROUP_BELOW: i32 = 109;

/// [TaskBand::Toolbar.Button] SizingMargins: 17 columns on the left and 5 on the right stay
/// unscaled.
const SLICES: (i32, i32) = (17, 5);

/// [TaskBand.FlashButton] SizingMargins: 4 columns on each side.
const FLASH_SLICES: (i32, i32) = (4, 4);

/// A flashing button is lit, then plain, this many times, and then stays lit. Measured against
/// XP (ForegroundFlashCount's default of 3): lit for 690 ms, plain for 490 ms.
const FLASHES: u32 = 3;
const FLASH_LIT: Duration = Duration::from_millis(690);
const FLASH_PLAIN: Duration = Duration::from_millis(490);

/// What a window's button and a group's button share: the frame, the icon and the content box.
struct Face {
    button: gtk::Button,
    icon: gtk::Image,
    content: gtk::Box,
    overlay: gtk::Overlay,
}

struct Task {
    face: Face,
    label: Truncated,
    info: Info,
    /// Counts the flashes started and stopped, so a stale flash's timer stops.
    flash: u32,
    /// When it was last active, from [State::clock]: a window counts as active when it opens.
    used: u64,
}

/// A program's windows. Windows without an app ID each have a group of their own, never shown.
struct Group {
    key: Option<String>,
    /// Oldest first, in the order of their buttons.
    members: Vec<Id>,
    face: Face,
    count: gtk::Label,
    name: Truncated,
    /// Its windows share its button. Kept until there's room for them all at full width.
    grouped: bool,
}

struct State {
    tasks: HashMap<Id, Task>,
    groups: Vec<Group>,
    toplevels: Option<Toplevels>,
    frames: Option<Rc<luna::TaskFrames>>,
    /// Counts activations, to order windows by when they were last active.
    clock: u64,
    /// The windows in XP's Z order, topmost first: one comes to the top when it opens or is
    /// activated, and goes to the bottom when it's minimized.
    stack: Vec<Id>,
}

/// The task list's windows, for the rest of the shell. Cheap to clone.
#[derive(Clone)]
pub struct Tasks(Rc<RefCell<State>>);

/// Where a window's menu was opened from, which sets where it opens and its default item.
#[derive(Clone, Copy, PartialEq)]
pub enum MenuFrom {
    /// Alt+Space: at the window's client area, its first item selected.
    Keys,
    /// A press on the title bar's icon: at the window's client area.
    Icon,
    /// A right-click on the title bar: at the pointer, as the task button's menu.
    Title,
}

impl Tasks {
    /// The windows, topmost first, as XP's task switcher lists them.
    pub fn stack(&self) -> Vec<(Id, Info)> {
        let s = self.0.borrow();
        s.stack
            .iter()
            .filter_map(|id| Some((id.clone(), s.tasks.get(id)?.info.clone())))
            .collect()
    }

    pub fn activate(&self, id: &Id) {
        if let Some(toplevels) = &self.0.borrow().toplevels {
            toplevels.activate(id);
        }
    }

    /// The active window's menu, its top-left corner at `x`, `y` on the screen, over `parent`, a
    /// surface whose top-left corner is the screen's.
    pub fn window_menu(&self, from: MenuFrom, parent: &impl IsA<gtk::Widget>, x: f64, y: f64) {
        let s = self.0.borrow();
        let Some(id) = s
            .tasks
            .iter()
            .find(|(_, t)| t.info.activated)
            .map(|(id, _)| id)
        else {
            return;
        };
        let entries = window_entries(&s, id, from != MenuFrom::Title);
        if from == MenuFrom::Keys {
            popup_menu::popup_at_selected(parent, (0, 0), x, y, entries);
        } else {
            popup_menu::popup_at(parent, (0, 0), x, y, entries, false);
        }
    }
}

pub fn build() -> (gtk::Widget, Tasks) {
    let band = gtk::Box::builder()
        .css_classes(["tasks"])
        .hexpand(true)
        .build();
    let layout = glib::Object::new::<TaskLayout>();
    band.set_layout_manager(Some(layout.clone()));

    let state = Rc::new(RefCell::new(State {
        tasks: HashMap::new(),
        groups: Vec::new(),
        toplevels: None,
        frames: luna::task_frames().map(Rc::new),
        clock: 0,
        stack: Vec::new(),
    }));
    // Regroup when the band's width changes, after the layout that found it.
    layout.connect_resized({
        let state = Rc::downgrade(&state);
        let band = band.downgrade();
        move || {
            if let (Some(state), Some(band)) = (state.upgrade(), band.upgrade()) {
                regroup(&mut state.borrow_mut(), &band);
            }
        }
    });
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
    (band.upcast(), Tasks(state))
}

/// Lays the buttons out as XP does (see the module's comment).
mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{MAX_WIDTH, children};

    #[derive(Default)]
    pub struct TaskLayout {
        pub width: Cell<i32>,
        pub on_resized: RefCell<Option<std::rc::Rc<dyn Fn()>>>,
    }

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
            if self.width.replace(width) != width
                && let Some(f) = self.on_resized.borrow().clone()
            {
                glib::idle_add_local_once(move || f());
            }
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
                // GTK wants each child measured before it is allocated.
                child.measure(gtk::Orientation::Horizontal, -1);
                child.size_allocate(&gtk::Allocation::new(x, 0, w, height), -1);
                x += w;
            }
        }
    }
}

glib::wrapper! {
    pub struct TaskLayout(ObjectSubclass<imp::TaskLayout>) @extends gtk::LayoutManager;
}

impl TaskLayout {
    fn connect_resized(&self, f: impl Fn() + 'static) {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        self.imp().on_resized.replace(Some(Rc::new(f)));
    }
}

fn children(widget: &gtk::Widget) -> impl Iterator<Item = gtk::Widget> {
    std::iter::successors(widget.first_child(), |w| w.next_sibling()).filter(|w| w.is_visible())
}

fn apply(state: &Rc<RefCell<State>>, band: &gtk::Box, change: Change) {
    let mut s = state.borrow_mut();
    match change {
        Change::Updated(id, info) => {
            let key = (!info.app_id.is_empty()).then(|| info.app_id.clone());
            let moved = s
                .tasks
                .get(&id)
                .is_some_and(|t| t.info.app_id != info.app_id);
            if moved {
                leave(&mut s, band, &id);
            }
            if !s.tasks.contains_key(&id) {
                let task = new_task(state, &id, s.frames.clone());
                s.tasks.insert(id.clone(), task);
                join(state, &mut s, band, &id, key);
            }
            s.clock += 1;
            let clock = s.clock;
            let task = s.tasks.get_mut(&id).expect("just added");
            let raised = task.used == 0 || info.activated && !task.info.activated;
            let lowered = info.minimized && !task.info.minimized;
            if raised {
                task.used = clock;
            }
            let was_urgent = task.info.urgent;
            update(task, info);
            if task.info.urgent != was_urgent {
                task.flash += 1;
                set_class(&task.face, "flashing", task.info.urgent);
                if task.info.urgent {
                    next_flash(state, &id, 1, task.flash);
                }
            }
            if raised || lowered {
                s.stack.retain(|w| w != &id);
                if lowered {
                    s.stack.push(id);
                } else {
                    s.stack.insert(0, id);
                }
            }
        }
        Change::Closed(id) => {
            s.stack.retain(|w| w != &id);
            leave(&mut s, band, &id);
            if let Some(task) = s.tasks.remove(&id) {
                band.remove(&task.face.button);
            }
        }
    }
    for i in 0..s.groups.len() {
        update_group(&s, i);
    }
    regroup(&mut s, band);
}

/// Put a window's button after its program's others, or start a group for it at the end.
fn join(state: &Rc<RefCell<State>>, s: &mut State, band: &gtk::Box, id: &Id, key: Option<String>) {
    let button = s.tasks[id].face.button.clone();
    let found = key
        .as_ref()
        .and_then(|k| s.groups.iter().position(|g| g.key.as_ref() == Some(k)));
    let i = match found {
        Some(i) => i,
        None => {
            let group = new_group(state, key, s.frames.clone());
            band.append(&group.face.button);
            s.groups.push(group);
            s.groups.len() - 1
        }
    };
    let group = &s.groups[i];
    let after = group.members.last().map_or(group.face.button.clone(), |m| {
        s.tasks[m].face.button.clone()
    });
    if button.parent().is_some() {
        band.reorder_child_after(&button, Some(&after));
    } else {
        band.insert_child_after(&button, Some(&after));
    }
    s.groups[i].members.push(id.clone());
}

/// Take a window out of its group, removing the group when it was the last.
fn leave(s: &mut State, band: &gtk::Box, id: &Id) {
    let Some(i) = s.groups.iter().position(|g| g.members.contains(id)) else {
        return;
    };
    s.groups[i].members.retain(|m| m != id);
    if s.groups[i].members.is_empty() {
        let group = s.groups.remove(i);
        band.remove(&group.face.button);
    }
}

/// Decide which programs get a single button, as XP does. Measured with `xp.sh probe items`, on
/// a 593px band: while the buttons would be narrower than GROUP_BELOW, XP groups the program
/// whose windows were least recently active (of two Calculators opened before four Notepads,
/// the Calculators; after a Calculator was activated again, the Notepads). It keeps a group
/// until ungrouping it leaves every button its full width: a group of four Notepads stayed
/// when four 148px buttons would have fitted, and went at three. Of two groups, the one used
/// most recently went first.
fn regroup(s: &mut State, band: &gtk::Box) {
    let width = band.width();
    if width <= 0 {
        return;
    }
    let used = |g: &Group| g.members.iter().map(|m| s.tasks[m].used).max().unwrap_or(0);
    let order: Vec<u64> = s.groups.iter().map(used).collect();
    for group in &mut s.groups {
        group.grouped &= group.members.len() >= 2;
    }
    let count = |groups: &[Group]| -> i32 {
        groups
            .iter()
            .map(|g| if g.grouped { 1 } else { g.members.len() as i32 })
            .sum()
    };
    while count(&s.groups) > 0 && width / count(&s.groups) < GROUP_BELOW {
        let next = (0..s.groups.len())
            .filter(|&i| !s.groups[i].grouped && s.groups[i].members.len() >= 2)
            .min_by_key(|&i| order[i]);
        match next {
            Some(i) => s.groups[i].grouped = true,
            None => break,
        }
    }
    while let Some(i) = (0..s.groups.len())
        .filter(|&i| s.groups[i].grouped)
        .max_by_key(|&i| order[i])
    {
        let after = count(&s.groups) + s.groups[i].members.len() as i32 - 1;
        if width / after < MAX_WIDTH {
            break;
        }
        s.groups[i].grouped = false;
    }
    for group in &s.groups {
        group.face.button.set_visible(group.grouped);
        for m in &group.members {
            s.tasks[m].face.button.set_visible(!group.grouped);
        }
    }
}

fn new_face(frames: Option<Rc<luna::TaskFrames>>) -> Face {
    let icon = gtk::Image::builder()
        .pixel_size(16)
        .valign(gtk::Align::Start)
        .build();
    let content = gtk::Box::builder().css_classes(["content"]).build();
    content.append(&icon);

    let overlay = gtk::Overlay::new();
    // The Luna frame, when extracted; otherwise style.css draws a look-alike.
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
    if frame.is_none() {
        button.add_css_class("look-alike");
    }
    if let Some((frame, frames)) = frame {
        let show = move |button: &gtk::Button| {
            let (texture, (left, right)) = frames.pick(button);
            frame.set_slices(left, right);
            frame.set_texture(texture);
        };
        let show = Rc::new(show);
        button.connect_state_flags_changed({
            let show = show.clone();
            move |button, _| show(button)
        });
        button.connect_notify_local(Some("css-classes"), move |button, _| show(button));
    }
    Face {
        button,
        icon,
        content,
        overlay,
    }
}

fn new_task(state: &Rc<RefCell<State>>, id: &Id, frames: Option<Rc<luna::TaskFrames>>) -> Task {
    let face = new_face(frames);
    let label = Truncated::new();
    label.set_hexpand(true);
    label.set_valign(gtk::Align::Start);
    face.content.append(&label);

    face.button.connect_clicked({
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
    face.button.add_controller(right);

    Task {
        face,
        label,
        info: Info::default(),
        flash: 0,
        used: 0,
    }
}

/// A group's button. Measured against XP: the count in bold [TaskBand.GroupCount] where a
/// window's title would start, the name after it, and the text cut 4px sooner than a title;
/// a white 5px arrow 9px from the right edge and 14px down, which moves 1px right and down
/// with the content.
fn new_group(
    state: &Rc<RefCell<State>>,
    key: Option<String>,
    frames: Option<Rc<luna::TaskFrames>>,
) -> Group {
    let face = new_face(frames);
    face.button.add_css_class("group");
    let count = gtk::Label::builder()
        .css_classes(["count"])
        .valign(gtk::Align::Start)
        .build();
    let name = Truncated::new();
    name.set_hexpand(true);
    name.set_valign(gtk::Align::Start);
    face.content.append(&count);
    face.content.append(&name);

    let arrow = gtk::DrawingArea::builder()
        .content_width(5)
        .content_height(3)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .css_classes(["arrow"])
        .build();
    arrow.set_draw_func(|area, cr, _, _| {
        let c = area.color();
        cr.set_source_rgba(
            c.red().into(),
            c.green().into(),
            c.blue().into(),
            c.alpha().into(),
        );
        for (row, (x, w)) in [(0, 5), (1, 3), (2, 1)].into_iter().enumerate() {
            cr.rectangle(x.into(), row as f64, w.into(), 1.0);
        }
        let _ = cr.fill();
    });
    face.overlay.add_overlay(&arrow);

    let key_for_click = key.clone();
    face.button.connect_clicked({
        let state = Rc::downgrade(state);
        move |button| {
            if let Some(state) = state.upgrade() {
                open_group_menu(&state, key_for_click.as_ref(), button);
            }
        }
    });
    let right = gtk::GestureClick::builder().button(3).build();
    right.connect_released({
        let state = Rc::downgrade(state);
        let key = key.clone();
        move |g, _, x, y| {
            if let (Some(state), Some(button)) = (state.upgrade(), g.widget()) {
                group_window_menu(&state.borrow(), key.as_ref(), &button, x, y);
            }
        }
    });
    face.button.add_controller(right);
    face.button.set_visible(false);

    Group {
        key,
        members: Vec::new(),
        face,
        count,
        name,
        grouped: false,
    }
}

fn group_of<'a>(s: &'a State, key: Option<&String>) -> Option<&'a Group> {
    key.and_then(|k| s.groups.iter().find(|g| g.key.as_ref() == Some(k)))
}

/// The group's windows, newest at the top, each title without " - " and the program's name.
fn open_group_menu(state: &Rc<RefCell<State>>, key: Option<&String>, button: &gtk::Button) {
    let s = state.borrow();
    let (Some(group), Some(toplevels)) = (group_of(&s, key), &s.toplevels) else {
        return;
    };
    let suffix = format!(" - {}", app_name(key.map_or("", |k| k)));
    let entries = group
        .members
        .iter()
        .rev()
        .map(|id| {
            let task = &s.tasks[id];
            let title = &task.info.title;
            let (toplevels, id) = (toplevels.clone(), id.clone());
            group_menu::Entry {
                icon: app_icon(&task.info.app_id),
                title: title.strip_suffix(&suffix).unwrap_or(title).to_owned(),
                action: Box::new(move || toplevels.activate(&id)),
            }
        })
        .collect();
    // While its menu is open, XP draws the group's button hot and checked.
    button.add_css_class("open");
    let weak = button.downgrade();
    group_menu::popup(button, entries, move || {
        if let Some(b) = weak.upgrade() {
            b.remove_css_class("open");
        }
    });
}

/// The group's menu from a right-click, as XP's: arranging the windows (which labwc offers
/// clients no way to do, so disabled), and minimizing or closing them all.
fn group_window_menu(state: &State, key: Option<&String>, button: &gtk::Widget, x: f64, y: f64) {
    let (Some(group), Some(toplevels)) = (group_of(state, key), &state.toplevels) else {
        return;
    };
    let item =
        |label, enabled, action: Box<dyn Fn()>| Entry::Item(Item::new(label, enabled, action));
    let all = |f: fn(&Toplevels, &Id)| -> Box<dyn Fn()> {
        let (toplevels, members) = (toplevels.clone(), group.members.clone());
        Box::new(move || members.iter().for_each(|id| f(&toplevels, id)))
    };
    let entries = vec![
        item("Ca_scade", false, Box::new(|| {})),
        item("Tile _Horizontally", false, Box::new(|| {})),
        item("Tile V_ertically", false, Box::new(|| {})),
        item("_Minimize Group", true, all(|t, id| t.minimize(id))),
        Entry::Separator,
        item("_Close Group", true, all(|t, id| t.close(id))),
    ];
    popup_menu::popup(button, x, y, entries);
}

/// The window's menu, opened by right-clicking its button. As in XP, the window comes forward
/// first unless it's minimized.
fn window_menu(state: &State, id: &Id, button: &gtk::Widget, x: f64, y: f64) {
    let (Some(toplevels), Some(task)) = (&state.toplevels, state.tasks.get(id)) else {
        return;
    };
    if !task.info.minimized && !task.info.activated {
        toplevels.activate(id);
    }
    popup_menu::popup(button, x, y, window_entries(state, id, false));
}

/// A window's menu: its items follow its state, Restore unless it is restored, Minimize or
/// Maximize unless it already is. As XP's (`xp.sh probe items`), the default item, in bold, is
/// Close in the system menu (from Alt+Space or the title bar's icon); in the menu from a right
/// click (on the task button or the title bar), Restore for a minimized or maximized window and
/// Maximize for any other. Move and Size stay disabled: labwc offers clients no way to start
/// them.
fn window_entries(state: &State, id: &Id, system: bool) -> Vec<Entry> {
    let (Some(toplevels), Some(task)) = (&state.toplevels, state.tasks.get(id)) else {
        return Vec::new();
    };
    let Info {
        minimized,
        maximized,
        ..
    } = task.info;
    let item = |label: &'static str, glyph, enabled, default, action: fn(&Toplevels, &Id)| {
        let (toplevels, id) = (toplevels.clone(), id.clone());
        Item {
            glyph,
            default,
            ..Item::new(label, enabled, move || action(&toplevels, &id))
        }
    };
    let restore: fn(&Toplevels, &Id) = if minimized {
        |t, id| t.activate(id)
    } else {
        |t, id| t.unmaximize(id)
    };
    vec![
        Entry::Item(item(
            "_Restore",
            Some(Glyph::Restore),
            minimized || maximized,
            !system && (minimized || maximized),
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
            !system && !minimized && !maximized,
            |t, id| {
                t.maximize(id);
                t.activate(id);
            },
        )),
        Entry::Separator,
        Entry::Item(Item {
            accel: Some("Alt+F4"),
            ..item("_Close", Some(Glyph::Close), true, system, |t, id| {
                t.close(id)
            })
        }),
    ]
}

fn set_class(face: &Face, class: &str, on: bool) {
    if on {
        face.button.add_css_class(class);
    } else {
        face.button.remove_css_class(class);
    }
}

/// Step `step` of a window's flash (see [FLASHES]), after the time the last step lasts: even steps
/// light the button, odd ones don't, and the last stays lit. Stops if the flash did.
fn next_flash(state: &Rc<RefCell<State>>, id: &Id, step: u32, generation: u32) {
    // Each step waits out the one before it.
    let delay = if (step - 1).is_multiple_of(2) {
        FLASH_LIT
    } else {
        FLASH_PLAIN
    };
    let state = Rc::downgrade(state);
    let id = id.clone();
    glib::timeout_add_local_once(delay, move || {
        let Some(state) = state.upgrade() else {
            return;
        };
        let mut s = state.borrow_mut();
        let Some(task) = s.tasks.get_mut(&id) else {
            return;
        };
        if task.flash != generation {
            return;
        }
        set_class(&task.face, "flashing", step.is_multiple_of(2));
        if step < FLASHES * 2 {
            next_flash(&state, &id, step + 1, generation);
        }
        if let Some(i) = s.groups.iter().position(|g| g.members.contains(&id)) {
            update_group(&s, i);
        }
    });
}

fn update(task: &mut Task, info: Info) {
    if task.info.app_id != info.app_id || task.face.icon.gicon().is_none() {
        task.face.icon.set_from_gicon(&app_icon(&info.app_id));
    }
    task.label.set_text(&info.title);
    task.face.button.set_tooltip_text(Some(&info.title));
    set_class(&task.face, "checked", info.activated && !info.minimized);
    task.info = info;
}

/// A group's button shows how many windows it has, is checked when one of them is active, and
/// lit while one of them flashes.
fn update_group(s: &State, i: usize) {
    let group = &s.groups[i];
    let Some(key) = &group.key else {
        return;
    };
    if group.face.icon.gicon().is_none() {
        group.face.icon.set_from_gicon(&app_icon(key));
        group.name.set_text(&format!(" {}", app_name(key)));
    }
    group.count.set_text(&group.members.len().to_string());
    let checked = group.members.iter().any(|m| {
        let info = &s.tasks[m].info;
        info.activated && !info.minimized
    });
    set_class(&group.face, "checked", checked);
    let lit = group
        .members
        .iter()
        .any(|m| s.tasks[m].face.button.has_css_class("flashing"));
    set_class(&group.face, "flashing", lit);
}

fn desktop_entry(app_id: &str) -> Option<gio_unix::DesktopAppInfo> {
    gio_unix::DesktopAppInfo::new(&format!("{app_id}.desktop"))
        .or_else(|| gio_unix::DesktopAppInfo::new(&format!("{}.desktop", app_id.to_lowercase())))
}

/// The program's name, as a group's button shows it: its desktop entry's, else its app ID.
fn app_name(app_id: &str) -> String {
    desktop_entry(app_id).map_or_else(|| app_id.to_owned(), |e| e.name().to_string())
}

/// The icon of the window's program: its desktop entry's, else an icon named like its app ID.
pub fn app_icon(app_id: &str) -> gio::Icon {
    if let Some(icon) = desktop_entry(app_id).and_then(|e| e.icon()) {
        return icon;
    }
    let theme = gtk::IconTheme::for_display(&gtk::gdk::Display::default().expect("display"));
    let name = if !app_id.is_empty() && theme.has_icon(app_id) {
        app_id
    } else if app_id.starts_with("winxp-") {
        // The shell's own dialogs, as Explorer's in XP, and their messages.
        return crate::desktop::themed("folder");
    } else {
        "application-x-executable"
    };
    gio::ThemedIcon::new(name).upcast()
}

impl luna::TaskFrames {
    /// The frame for a button's state, and its slices: pressed, else lit by a flash, else checked
    /// (its window is active), hot or not. A group's button with its menu open is drawn hot and
    /// checked, as XP draws it.
    fn pick(&self, button: &gtk::Button) -> (&gtk::gdk::Texture, (i32, i32)) {
        let flags = button.state_flags();
        let open = button.has_css_class("open");
        let hot = flags.contains(gtk::StateFlags::PRELIGHT) || open;
        let frame = if flags.contains(gtk::StateFlags::ACTIVE) {
            &self.pressed
        } else if button.has_css_class("flashing") && !open {
            return (&self.flash, FLASH_SLICES);
        } else if button.has_css_class("checked") || open {
            if hot {
                &self.checked_hot
            } else {
                &self.checked
            }
        } else if hot {
            &self.hot
        } else {
            &self.normal
        };
        (frame, SLICES)
    }
}
