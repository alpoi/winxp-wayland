//! The box desktop icons are renamed in, drawn as XP's Edit: a text view that highlights a
//! selection line by line, each line's text only (GTK fills a wrapped line's selection out to
//! the box's edges), centres each line with the space it wraps after, which Pango leaves out,
//! and draws XP's caret over the text.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

/// COLOR_HIGHLIGHT, which the selection is drawn on.
fn highlight() -> gdk::RGBA {
    gdk::RGBA::new(
        0x31 as f32 / 255.0,
        0x6a as f32 / 255.0,
        0xc5 as f32 / 255.0,
        1.0,
    )
}

/// XP's caret blinks this often (GetCaretBlinkTime).
const CARET_BLINK: Duration = Duration::from_millis(530);

/// A display line, in buffer coordinates.
struct Line {
    y: i32,
    height: i32,
    /// How far left of Pango's place XP draws it.
    shift: i32,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct RenameBox {
        /// Whether the caret shows, as it blinks.
        pub caret: Cell<bool>,
        pub blink: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RenameBox {
        const NAME: &'static str = "WinxpRenameBox";
        type Type = super::RenameBox;
        type ParentType = gtk::TextView;
    }

    impl ObjectImpl for RenameBox {
        fn constructed(&self) {
            self.parent_constructed();
            let view = self.obj();
            view.connect_visible_notify(|view| view.restart_caret());
            let buffer = view.buffer();
            buffer.connect_changed({
                let view = view.downgrade();
                move |_| {
                    if let Some(view) = view.upgrade() {
                        view.restart_caret();
                    }
                }
            });
            buffer.connect_mark_set({
                let view = view.downgrade();
                move |buffer, _, mark| {
                    if let Some(view) = view.upgrade()
                        && *mark == buffer.get_insert()
                    {
                        view.restart_caret();
                    }
                }
            });
        }
    }

    impl WidgetImpl for RenameBox {
        /// The lines where XP's Edit draws them, then its caret: 1px wide, as high as the line,
        /// shown with a selection too (GTK's, which hides then, is transparent), in the inverse
        /// of the colours under it.
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let view = self.obj();
            let lines = view.lines();
            let caret = self.caret.get().then(|| {
                let buffer = view.buffer();
                let at = view.iter_location(&buffer.iter_at_mark(&buffer.get_insert()));
                let shift = lines.iter().find(|l| l.y == at.y()).map_or(0, |l| l.shift);
                let (x, y) =
                    view.buffer_to_window_coords(gtk::TextWindowType::Widget, at.x(), at.y());
                graphene::Rect::new((x - shift) as f32, y as f32, 1.0, at.height() as f32)
            });
            if caret.is_some() {
                snapshot.push_blend(gsk::BlendMode::Difference);
            }
            if lines.iter().all(|l| l.shift == 0) {
                self.parent_snapshot(snapshot);
            } else {
                // The whole view for each line, moved by its shift and cut to its rows.
                for (i, line) in lines.iter().enumerate() {
                    let top = |line: &Line| {
                        view.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, line.y)
                            .1
                    };
                    let from = if i == 0 { 0 } else { top(line) };
                    let to = if i + 1 == lines.len() {
                        view.height()
                    } else {
                        top(line) + line.height
                    };
                    snapshot.push_clip(&graphene::Rect::new(
                        0.0,
                        from as f32,
                        view.width() as f32,
                        (to - from) as f32,
                    ));
                    snapshot.save();
                    snapshot.translate(&graphene::Point::new(-line.shift as f32, 0.0));
                    self.parent_snapshot(snapshot);
                    snapshot.restore();
                    snapshot.pop();
                }
            }
            if let Some(caret) = caret {
                snapshot.pop();
                snapshot.append_color(&gdk::RGBA::WHITE, &caret);
                snapshot.pop();
            }
        }
    }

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
                        if from <= last {
                            let a = view.iter_location(&from);
                            snapshot.append_color(
                                &highlight(),
                                &graphene::Rect::new(
                                    a.x() as f32,
                                    a.y() as f32,
                                    (view.right_of(&last) - a.x()) as f32,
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

    /// The right edge of the character at `at`: Pango gives the space a line wraps after no
    /// width, but XP's Edit does.
    fn right_of(&self, at: &gtk::TextIter) -> i32 {
        let place = self.iter_location(at);
        let width = if place.width() == 0 && at.char() == ' ' {
            self.create_pango_layout(Some(" ")).pixel_size().0
        } else {
            place.width()
        };
        place.x() + width
    }

    /// The display lines. Pango centres one without the space it wraps after; XP's Edit with
    /// it, from the left margin on when that's too wide.
    fn lines(&self) -> Vec<Line> {
        let room = self.width() - self.left_margin() - self.right_margin();
        let mut lines = Vec::new();
        let mut start = self.buffer().start_iter();
        loop {
            let mut next = start;
            let more = self.forward_display_line(&mut next);
            let first = self.iter_location(&start);
            let mut last = next;
            let shift = if more && last.backward_char() && last >= start {
                let place = self.iter_location(&last);
                let inside = |width: i32| ((room - width) / 2).max(0);
                inside(place.x() + place.width() - first.x())
                    - inside(self.right_of(&last) - first.x())
            } else {
                0
            };
            lines.push(Line {
                y: first.y(),
                height: first.height(),
                shift,
            });
            if !more || next.is_end() {
                return lines;
            }
            start = next;
        }
    }

    /// Show the caret, and blink it for as long as the box is open: typing or moving it shows
    /// it at once.
    fn restart_caret(&self) {
        let imp = self.imp();
        if let Some(blink) = imp.blink.take() {
            blink.remove();
        }
        imp.caret.set(true);
        self.queue_draw();
        if self.is_visible() {
            let view = self.downgrade();
            imp.blink
                .replace(Some(glib::timeout_add_local(CARET_BLINK, move || {
                    let Some(view) = view.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    let caret = &view.imp().caret;
                    caret.set(!caret.get());
                    view.queue_draw();
                    glib::ControlFlow::Continue
                })));
        }
    }
}
