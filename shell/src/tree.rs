//! `winxp-shell --tree`: print every mapped widget with its screen position and size, so
//! layout can be compared with XP's in numbers instead of measured from screenshots.
//!
//! Each line is `[<Type>] cssname.class#name X,Y WxH [detail]`, indented by depth. Bounds are
//! border boxes (margins excluded). Layer surfaces are placed from their anchors and margins,
//! and popovers from their parent surface. An ordinary window's position is the compositor's
//! secret on Wayland, so its widgets are given relative to it, and its line says so.

use std::fmt::Write;

use gtk::gdk;
use gtk::prelude::*;
use gtk4_layer_shell::{Edge, LayerShell};

pub fn dump() -> String {
    let mut out = String::new();
    let toplevels = gtk::Window::list_toplevels();
    for window in toplevels
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Window>())
    {
        if !window.is_mapped() {
            continue;
        }
        let (origin, note) = match layer_origin(window, &toplevels) {
            Some(origin) => (
                origin,
                format!("layer {}", window.namespace().unwrap_or_default()),
            ),
            None => {
                let title = window.title().unwrap_or_default();
                ((0.0, 0.0), format!("toplevel {title:?}, window-relative"))
            }
        };
        native(&mut out, window.upcast_ref(), origin, 0, &note);
    }
    out
}

/// Print a native widget (window or popover) and its descendants. `origin` is the screen
/// position of its surface.
fn native(out: &mut String, native: &gtk::Widget, origin: (f64, f64), depth: usize, note: &str) {
    let (tx, ty) = native
        .native()
        .map_or((0.0, 0.0), |n| n.surface_transform());
    let frame = Frame {
        native,
        x: origin.0 + tx,
        y: origin.1 + ty,
        origin,
    };
    widget(out, &frame, native, depth, Some(note));
}

struct Frame<'a> {
    native: &'a gtk::Widget,
    /// Screen position of the native widget's own coordinate space.
    x: f64,
    y: f64,
    /// Screen position of its surface, which popovers are placed against.
    origin: (f64, f64),
}

fn widget(out: &mut String, frame: &Frame, w: &gtk::Widget, depth: usize, note: Option<&str>) {
    let indent = "  ".repeat(depth);
    let type_name = w.type_().name();
    let ty = if type_name.starts_with("Gtk") {
        String::new()
    } else {
        format!("<{type_name}> ")
    };
    let mut name = w.css_name().to_string();
    for class in w.css_classes() {
        let _ = write!(name, ".{class}");
    }
    let id = w.widget_name();
    if !id.is_empty() && id != type_name {
        let _ = write!(name, "#{id}");
    }
    let bounds = match w.compute_bounds(frame.native) {
        Some(b) => format!(
            "{},{} {}x{}",
            num(frame.x + b.x() as f64),
            num(frame.y + b.y() as f64),
            num(b.width() as f64),
            num(b.height() as f64)
        ),
        None => "?".into(),
    };
    let detail = note.map(|n| format!("[{n}]")).or_else(|| detail(w));
    let _ = write!(out, "{indent}{ty}{name} {bounds}");
    if let Some(d) = detail {
        let _ = write!(out, " {d}");
    }
    out.push('\n');
    if let Some(b) = w.compute_bounds(frame.native) {
        let origin = (frame.x + b.x() as f64, frame.y + b.y() as f64);
        let items = crate::desktop::tree_items(w, origin);
        for line in items
            .into_iter()
            .chain(crate::browse::tree_items(w, origin))
            .chain(crate::change_icon::tree_items(w, origin))
            .chain(crate::desktop_items::tree_items(w, origin))
            .chain(crate::display_properties::tree_items(w, origin))
            .chain(crate::open_dialog::tree_items(w, origin))
            .chain(crate::open_with::tree_items(w, origin))
            .chain(crate::photo_lists::tree_items(w, origin))
        {
            let _ = writeln!(out, "{indent}  {line}");
        }
    }

    let mut child = w.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        if !c.is_mapped() {
            continue;
        }
        if let Some(popover) = c.downcast_ref::<gtk::Popover>() {
            let origin = popup_origin(popover, frame.origin);
            native(out, popover.upcast_ref(), origin, depth + 1, "popup");
        } else {
            widget(out, frame, &c, depth + 1, None);
        }
    }
}

/// What a widget shows: a label's text, an image's icon.
fn detail(w: &gtk::Widget) -> Option<String> {
    if let Some(label) = w.downcast_ref::<gtk::Label>() {
        return Some(format!("{:?}", label.text()));
    }
    if let Some(image) = w.downcast_ref::<gtk::Image>() {
        return image.icon_name().map(|n| format!("icon:{n}"));
    }
    None
}

/// Where the compositor put a layer surface, from its anchors and margins, inside the area
/// the other layer surfaces' exclusive zones leave (only the shell's own are known).
fn layer_origin(window: &gtk::Window, toplevels: &[gtk::Widget]) -> Option<(f64, f64)> {
    if !window.is_layer_window() {
        return None;
    }
    let surface = window.surface()?;
    let monitor = window
        .monitor()
        .or_else(|| surface.display().monitor_at_surface(&surface))?;
    let m = monitor.geometry();
    let (mut x0, mut y0, mut x1, mut y1) = (m.x(), m.y(), m.x() + m.width(), m.y() + m.height());
    if window.exclusive_zone() == 0 {
        for other in toplevels
            .iter()
            .filter_map(|w| w.downcast_ref::<gtk::Window>())
        {
            let zone = other.exclusive_zone();
            if other == window || !other.is_mapped() || !other.is_layer_window() || zone <= 0 {
                continue;
            }
            match exclusive_edge(other) {
                Some(Edge::Left) => x0 += zone + other.margin(Edge::Left),
                Some(Edge::Right) => x1 -= zone + other.margin(Edge::Right),
                Some(Edge::Top) => y0 += zone + other.margin(Edge::Top),
                Some(Edge::Bottom) => y1 -= zone + other.margin(Edge::Bottom),
                _ => {}
            }
        }
    }
    let axis = |start: Edge, end: Edge, pos: i32, len: i32, size: i32| {
        let (a, b) = (window.is_anchor(start), window.is_anchor(end));
        f64::from(if a && !b {
            pos + window.margin(start)
        } else if b && !a {
            pos + len - size - window.margin(end)
        } else {
            // Anchored to both edges or neither: centred between the margins.
            let (ma, mb) = (window.margin(start), window.margin(end));
            pos + ma + (len - ma - mb - size) / 2
        })
    };
    Some((
        axis(Edge::Left, Edge::Right, x0, x1 - x0, surface.width()),
        axis(Edge::Top, Edge::Bottom, y0, y1 - y0, surface.height()),
    ))
}

/// The edge a layer surface's exclusive zone applies to: the one it is anchored to alone, or
/// the middle one of three.
fn exclusive_edge(window: &gtk::Window) -> Option<Edge> {
    let [l, r, t, b] =
        [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom].map(|e| window.is_anchor(e));
    match (l, r, t, b) {
        (true, false, false, false) | (true, false, true, true) => Some(Edge::Left),
        (false, true, false, false) | (false, true, true, true) => Some(Edge::Right),
        (false, false, true, false) | (true, true, true, false) => Some(Edge::Top),
        (false, false, false, true) | (true, true, false, true) => Some(Edge::Bottom),
        _ => None,
    }
}

/// Where the compositor put a popover's surface: relative to its parent's surface.
fn popup_origin(popover: &gtk::Popover, parent: (f64, f64)) -> (f64, f64) {
    let Some(popup) = popover
        .surface()
        .and_then(|s| s.downcast::<gdk::Popup>().ok())
    else {
        return parent;
    };
    (
        parent.0 + f64::from(popup.position_x()),
        parent.1 + f64::from(popup.position_y()),
    )
}

fn num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v}")
    } else {
        format!("{v:.1}")
    }
}
