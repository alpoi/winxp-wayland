//! The task switcher: XP's Alt+Tab window, as user32 draws it, in the classic look even under
//! Luna.
//!
//! labwc runs `winxp-shell --switch next` (or `previous`, with Shift) for each Tab pressed while
//! Alt is held. The first shows the switcher with the window below the active one selected; the
//! others step the selection, wrapping. Releasing Alt brings the selected window forward,
//! Escape closes the switcher without it. The switcher takes the keyboard to see Alt's release,
//! but leaves the active window active, as XP's does (labwc's layer-focus.patch knows its
//! namespace). When Alt is up by the time it has the keyboard (a quick Alt+Tab), it switches at
//! once.
//!
//! Measured against XP at 800x600 (`xp.sh probe windows`, screenshots): 331px wide, as seven
//! columns, and 120px tall for one row, 43px more for each other; centered in the work area, rounding down.
//! Its raised edge is 2px. The windows' icons, in XP's Z order (the active one first, minimized
//! ones last), are 32px in 43px cells, 5px in from a cell's top-left corner. The cells start 16px
//! in and 19px down, a single row centered; the selected cell has a 2px border of the selection
//! colour. Under the cells, 10px down and 15px in, a 301x36 field with a sunken 2px edge shows
//! the selected window's title in the caption font (bold 13px Trebuchet MS), 4px in from the field's left and centered
//! in its height.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::taskbar;
use crate::tasks::{self, Tasks};
use crate::toplevels::{Id, Info};

const COLUMNS: usize = 7;
const CELL: i32 = 43;
const ICON: i32 = 32;
const ICON_IN: i32 = 5;
const CELLS_AT: (i32, i32) = (16, 19);
const WIDTH: i32 = 331;
const ONE_ROW: i32 = 120;
const FIELD_X: i32 = 15;
/// Below the last row of cells.
const FIELD_GAP: i32 = 10;
const FIELD: (i32, i32) = (301, 36);
/// The title's left edge, in from the field's, and its right edge, in from the field's right.
const TEXT_IN: i32 = 4;
const EDGE: i32 = 2;

/// XP's system colours (`xp.sh probe colors`): COLOR_3DFACE, 3DLIGHT, 3DHILIGHT, 3DSHADOW,
/// 3DDKSHADOW and HIGHLIGHT.
const FACE: u32 = 0xECE9D8;
const LIGHT: u32 = 0xF1EFE2;
const HILIGHT: u32 = 0xFFFFFF;
const SHADOW: u32 = 0xACA899;
const DARK_SHADOW: u32 = 0x716F64;
const SELECTION: u32 = 0x316AC5;

/// How long the switcher waits for the keyboard before it gives up and switches.
const FOCUS_TIMEOUT: Duration = Duration::from_millis(500);

pub struct Switcher {
    app: gtk::Application,
    tasks: Tasks,
    shown: RefCell<Option<Shown>>,
}

/// The switcher while it shows: its window, the windows it lists and the selected one.
struct Shown {
    window: gtk::ApplicationWindow,
    windows: Vec<(Id, Info)>,
    selected: Rc<Cell<usize>>,
    area: gtk::DrawingArea,
    title: gtk::Label,
}

impl Switcher {
    pub fn new(app: &gtk::Application, tasks: Tasks) -> Switcher {
        Switcher {
            app: app.clone(),
            tasks,
            shown: RefCell::new(None),
        }
    }

    /// Alt+Tab (`forward`) or Alt+Shift+Tab: show the switcher, or move its selection.
    pub fn step(self: &Rc<Self>, forward: bool) {
        if let Some(shown) = &*self.shown.borrow() {
            let n = shown.windows.len();
            let i = shown.selected.get();
            shown.selected.set(if forward {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            });
            shown.update();
            return;
        }
        // XP shows nothing with one window or none.
        let windows = self.tasks.stack();
        let n = windows.len();
        if n < 2 {
            return;
        }
        let selected = if forward { 1 } else { n - 1 };
        let shown = self.show(windows, selected);
        *self.shown.borrow_mut() = Some(shown);
    }

    fn show(self: &Rc<Self>, windows: Vec<(Id, Info)>, selected: usize) -> Shown {
        let window = gtk::ApplicationWindow::new(&self.app);
        window.add_css_class("switcher");
        window.init_layer_shell();
        window.set_namespace(Some("winxp-switcher"));
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::Exclusive);

        let rows = windows.len().div_ceil(COLUMNS) as i32;
        let height = ONE_ROW + CELL * (rows - 1);
        // Centered in the work area, rounding down as XP does (wlroots would round up).
        let (w, h) = work_area();
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Top, true);
        window.set_margin(Edge::Left, (w - WIDTH) / 2);
        window.set_margin(Edge::Top, (h - height) / 2);
        let selected = Rc::new(Cell::new(selected));

        let area = gtk::DrawingArea::new();
        area.set_size_request(WIDTH, height);
        area.set_draw_func({
            let selected = selected.clone();
            let n = windows.len();
            move |_, cr, w, h| {
                if let Err(e) = draw(cr, w, h, n, selected.get()) {
                    eprintln!("winxp-shell: cannot draw the task switcher: {e}");
                }
            }
        });

        let fixed = gtk::Fixed::new();
        for (i, (_, info)) in windows.iter().enumerate() {
            let icon = gtk::Image::from_gicon(&tasks::app_icon(&info.app_id));
            icon.set_pixel_size(ICON);
            let (x, y) = cell(i, windows.len());
            fixed.put(&icon, f64::from(x + ICON_IN), f64::from(y + ICON_IN));
        }
        let (fx, fy) = field(rows);
        let title = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .single_line_mode(true)
            .build();
        title.set_size_request(FIELD.0 - 2 * TEXT_IN, FIELD.1 - 2 * EDGE);
        fixed.put(&title, f64::from(fx + TEXT_IN), f64::from(fy + EDGE));

        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&area));
        overlay.add_overlay(&fixed);
        window.set_child(Some(&overlay));

        let keys = gtk::EventControllerKey::new();
        keys.connect_key_released({
            let me = Rc::downgrade(self);
            move |_, key, _, _| {
                if matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R | gdk::Key::Meta_L)
                    && let Some(me) = me.upgrade()
                {
                    me.finish(true);
                }
            }
        });
        keys.connect_key_pressed({
            let me = Rc::downgrade(self);
            move |_, key, _, _| {
                if key == gdk::Key::Escape
                    && let Some(me) = me.upgrade()
                {
                    me.finish(false);
                }
                glib::Propagation::Stop
            }
        });
        window.add_controller(keys);

        // Alt may be up already: then switch as soon as the keyboard says so.
        window.connect_is_active_notify({
            let me = Rc::downgrade(self);
            move |window| {
                let alt = WidgetExt::display(window)
                    .default_seat()
                    .and_then(|s| s.keyboard())
                    .is_some_and(|k| k.modifier_state().contains(gdk::ModifierType::ALT_MASK));
                if window.is_active()
                    && !alt
                    && let Some(me) = me.upgrade()
                {
                    me.finish(true);
                }
            }
        });
        glib::timeout_add_local_once(FOCUS_TIMEOUT, {
            let me = Rc::downgrade(self);
            let window = window.downgrade();
            move || {
                let (Some(me), Some(window)) = (me.upgrade(), window.upgrade()) else {
                    return;
                };
                // Not in the condition below: its borrow would last through finish's.
                let waiting = !window.is_active()
                    && RefCell::borrow(&me.shown)
                        .as_ref()
                        .is_some_and(|s| s.window == window);
                if waiting {
                    me.finish(true);
                }
            }
        });

        let shown = Shown {
            window,
            windows,
            selected,
            area,
            title,
        };
        shown.update();
        shown.window.present();
        shown
    }

    /// Close the switcher, and with `switch`, bring the selected window forward.
    fn finish(&self, switch: bool) {
        let Some(shown) = self.shown.take() else {
            return;
        };
        shown.window.close();
        if switch {
            let (id, _) = &shown.windows[shown.selected.get()];
            self.tasks.activate(id);
        }
    }
}

impl Shown {
    fn update(&self) {
        let (_, info) = &self.windows[self.selected.get()];
        self.title.set_text(&info.title);
        self.area.queue_draw();
    }
}

/// The work area's size: the first monitor's, less the taskbar.
fn work_area() -> (i32, i32) {
    gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_then(|m| m.downcast::<gdk::Monitor>().ok())
        .map_or((800, 600 - taskbar::HEIGHT), |m| {
            let g = m.geometry();
            (g.width(), g.height() - taskbar::HEIGHT)
        })
}

/// Cell `i`'s top-left corner, of `n`.
fn cell(i: usize, n: usize) -> (i32, i32) {
    let (row, column) = ((i / COLUMNS) as i32, (i % COLUMNS) as i32);
    // A single row is centered.
    let indent = if n < COLUMNS {
        (COLUMNS - n) as i32 * CELL / 2
    } else {
        0
    };
    (CELLS_AT.0 + indent + column * CELL, CELLS_AT.1 + row * CELL)
}

/// The title's field's top-left corner, under `rows` rows of cells.
fn field(rows: i32) -> (i32, i32) {
    (FIELD_X, CELLS_AT.1 + rows * CELL + FIELD_GAP)
}

fn draw(
    cr: &gtk::cairo::Context,
    w: i32,
    h: i32,
    n: usize,
    selected: usize,
) -> Result<(), gtk::cairo::Error> {
    fill(cr, FACE, 0, 0, w, h)?;
    edge(cr, (0, 0, w, h), [LIGHT, HILIGHT, SHADOW, DARK_SHADOW])?;
    let (x, y) = cell(selected, n);
    fill(cr, SELECTION, x, y, CELL, EDGE)?;
    fill(cr, SELECTION, x, y + CELL - EDGE, CELL, EDGE)?;
    fill(cr, SELECTION, x, y, EDGE, CELL)?;
    fill(cr, SELECTION, x + CELL - EDGE, y, EDGE, CELL)?;
    let (fx, fy) = field(n.div_ceil(COLUMNS) as i32);
    edge(
        cr,
        (fx, fy, FIELD.0, FIELD.1),
        [SHADOW, DARK_SHADOW, LIGHT, HILIGHT],
    )
}

/// A 2px edge as DrawEdge draws it: `colours` are the outer top-left, the inner top-left, the
/// inner bottom-right and the outer bottom-right. The bottom-right lines are drawn last, over
/// the top-left lines' corners.
fn edge(
    cr: &gtk::cairo::Context,
    (x, y, w, h): (i32, i32, i32, i32),
    [outer_tl, inner_tl, inner_br, outer_br]: [u32; 4],
) -> Result<(), gtk::cairo::Error> {
    fill(cr, outer_tl, x, y, w - 1, 1)?;
    fill(cr, outer_tl, x, y, 1, h - 1)?;
    fill(cr, inner_tl, x + 1, y + 1, w - 3, 1)?;
    fill(cr, inner_tl, x + 1, y + 1, 1, h - 3)?;
    fill(cr, inner_br, x + 1, y + h - 2, w - 2, 1)?;
    fill(cr, inner_br, x + w - 2, y + 1, 1, h - 2)?;
    fill(cr, outer_br, x, y + h - 1, w, 1)?;
    fill(cr, outer_br, x + w - 1, y, 1, h)
}

fn fill(
    cr: &gtk::cairo::Context,
    rgb: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Result<(), gtk::cairo::Error> {
    let channel = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
    cr.set_source_rgb(channel(16), channel(8), channel(0));
    cr.rectangle(x.into(), y.into(), w.into(), h.into());
    cr.fill()
}
