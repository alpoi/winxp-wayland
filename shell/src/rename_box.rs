//! The box desktop icons are renamed in, drawn as XP's Edit: a text view that highlights a
//! selection line by line, each line's text only (GTK fills a wrapped line's selection out to
//! the box's edges), with XP's caret drawn over it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};

/// COLOR_HIGHLIGHT, which the selection is drawn on.
fn highlight() -> gdk::RGBA {
    gdk::RGBA::new(
        0x31 as f32 / 255.0,
        0x6a as f32 / 255.0,
        0xc5 as f32 / 255.0,
        1.0,
    )
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct RenameBox;

    #[glib::object_subclass]
    impl ObjectSubclass for RenameBox {
        const NAME: &'static str = "WinxpRenameBox";
        type Type = super::RenameBox;
        type ParentType = gtk::TextView;
    }

    impl ObjectImpl for RenameBox {}
    impl WidgetImpl for RenameBox {}

    impl TextViewImpl for RenameBox {
        /// Below the text, in buffer coordinates: the selection, each display line's selected
        /// characters (the spaces a line wraps after too). The style's own is transparent.
        fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
            if layer == gtk::TextViewLayer::BelowText {
                let view = self.obj();
                if let Some((start, end)) = view.buffer().selection_bounds() {
                    let mut line = start;
                    view.backward_display_line_start(&mut line);
                    loop {
                        let mut next = line;
                        let more = view.forward_display_line(&mut next) && next < end;
                        let from = if start > line { start } else { line };
                        let mut last = if more { next } else { end };
                        last.backward_char();
                        let (a, b) = (view.iter_location(&from), view.iter_location(&last));
                        if from <= last {
                            snapshot.append_color(
                                &highlight(),
                                &graphene::Rect::new(
                                    a.x() as f32,
                                    a.y() as f32,
                                    (b.x() + b.width() - a.x()) as f32,
                                    a.height() as f32,
                                ),
                            );
                        }
                        if !more {
                            break;
                        }
                        line = next;
                    }
                }
            }
            self.parent_snapshot_layer(layer, snapshot);
        }
    }
}

glib::wrapper! {
    pub struct RenameBox(ObjectSubclass<imp::RenameBox>)
        @extends gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleText, gtk::Buildable, gtk::ConstraintTarget,
            gtk::Scrollable;
}

impl RenameBox {
    pub fn new() -> Self {
        glib::Object::new()
    }
}

/// XP's caret blinks this often (GetCaretBlinkTime).
const CARET_BLINK: Duration = Duration::from_millis(530);

/// The rename box's caret, drawn over it as XP's Edit draws it: 1px wide, as high as the line,
/// blinking for as long as the box is open, and shown with a selection too (GTK's caret, which
/// hides then, is transparent). Typing or moving it shows it again at once.
pub fn caret(edit: &gtk::TextView) -> gtk::DrawingArea {
    let caret = gtk::DrawingArea::builder()
        .can_target(false)
        .visible(false)
        .build();
    edit.bind_property("visible", &caret, "visible")
        .sync_create()
        .build();
    let shown = Rc::new(Cell::new(true));
    caret.set_draw_func({
        let (edit, shown) = (edit.downgrade(), shown.clone());
        move |caret, cr, _, _| {
            let Some(edit) = edit.upgrade().filter(|_| shown.get()) else {
                return;
            };
            let buffer = edit.buffer();
            let at = edit.iter_location(&buffer.iter_at_mark(&buffer.get_insert()));
            let (x, y) = edit.buffer_to_window_coords(gtk::TextWindowType::Widget, at.x(), at.y());
            let Some(p) = edit.compute_point(caret, &gtk::graphene::Point::new(x as f32, y as f32))
            else {
                return;
            };
            cr.rectangle(p.x().into(), p.y().into(), 1.0, at.height().into());
            if let Err(e) = cr.fill() {
                eprintln!("winxp-shell: cannot draw the caret: {e}");
            }
        }
    });
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let restart = {
        let caret = caret.downgrade();
        move || {
            let Some(caret) = caret.upgrade() else {
                return;
            };
            if let Some(timer) = timer.take() {
                timer.remove();
            }
            shown.set(true);
            caret.queue_draw();
            if caret.is_visible() {
                let (shown, weak) = (shown.clone(), caret.downgrade());
                timer.replace(Some(glib::timeout_add_local(CARET_BLINK, move || {
                    let Some(caret) = weak.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    shown.set(!shown.get());
                    caret.queue_draw();
                    glib::ControlFlow::Continue
                })));
            }
        }
    };
    caret.connect_visible_notify({
        let restart = restart.clone();
        move |_| restart()
    });
    let buffer = edit.buffer();
    buffer.connect_changed({
        let restart = restart.clone();
        move |_| restart()
    });
    buffer.connect_mark_set(move |buffer, _, mark| {
        if *mark == buffer.get_insert() {
            restart();
        }
    });
    caret
}
