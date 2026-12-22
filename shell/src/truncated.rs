//! A one-line label that ends text too long for it with "...", as XP's DrawText does
//! (DT_END_ELLIPSIS): the longest start of the text that fits with the dots after it. Pango
//! ellipsizes with "…" instead, a different glyph.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Truncated {
        pub text: RefCell<String>,
        /// Pixels the text may run past the widget's right edge before it is cut.
        pub overhang: Cell<i32>,
        /// Where drawing stops, in pixels past the right edge, when sooner than the overhang.
        pub clip: Cell<Option<i32>>,
        /// The most the widget asks for, when not its text's width.
        pub max_width: Cell<Option<i32>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Truncated {
        const NAME: &'static str = "WinxpTruncated";
        type Type = super::Truncated;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("label");
        }
    }

    impl ObjectImpl for Truncated {}

    impl WidgetImpl for Truncated {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let layout = self.obj().create_pango_layout(Some(&self.text.borrow()));
            let (width, height) = layout.pixel_size();
            match orientation {
                gtk::Orientation::Horizontal => {
                    let max = self.max_width.get().unwrap_or(width);
                    (0, width.min(max), -1, -1)
                }
                _ => (height, height, -1, -1),
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let width = widget.width() + self.overhang.get();
            let text = fitted(&widget, &self.text.borrow(), width);
            let layout = widget.create_pango_layout(Some(&text));
            if let Some(clip) = self.clip.get() {
                let (w, h) = (widget.width() + clip, widget.height());
                snapshot.push_clip(&gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
                snapshot.append_layout(&layout, &widget.color());
                snapshot.pop();
            } else {
                snapshot.append_layout(&layout, &widget.color());
            }
        }
    }
}

glib::wrapper! {
    pub struct Truncated(ObjectSubclass<imp::Truncated>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Truncated {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Let the text run `pixels` past the right edge before cutting it, as XP's group menu
    /// does.
    pub fn set_overhang(&self, pixels: i32) {
        self.imp().overhang.set(pixels);
        self.queue_draw();
    }

    /// Stop drawing `pixels` past the right edge, though the text is fitted to the overhang,
    /// as XP's My Recent Documents does: its window cuts the items' text.
    pub fn set_clip(&self, pixels: i32) {
        self.imp().clip.set(Some(pixels));
        self.queue_draw();
    }

    /// Ask for no more than `pixels`, however long the text.
    pub fn set_max_width(&self, pixels: i32) {
        self.imp().max_width.set(Some(pixels));
        self.queue_resize();
    }

    pub fn set_text(&self, text: &str) {
        if *self.imp().text.borrow() != text {
            self.imp().text.replace(text.to_owned());
            self.update_property(&[gtk::accessible::Property::Label(text)]);
            self.queue_resize();
        }
    }
}

/// `text` if it fits in `width` pixels, else its longest start that fits with "..." after it.
fn fitted(widget: &Truncated, text: &str, width: i32) -> String {
    let layout = widget.create_pango_layout(Some(text));
    if layout.pixel_size().0 <= width {
        return text.to_owned();
    }
    with_dots(&layout, text, width)
}

/// The longest start of `text`, all of it included, that fits in `width` pixels with "..."
/// after it, as DrawText's DT_END_ELLIPSIS cuts text; nothing, if not even the dots fit.
/// `layout` measures it, and is left holding the last text it measured.
pub fn with_dots(layout: &gtk::pango::Layout, text: &str, width: i32) -> String {
    let ends: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    // The widths of the candidates grow with their length: find the longest that fits.
    let fits = |n: usize| {
        layout.set_text(&format!("{}...", &text[..ends[n]]));
        layout.pixel_size().0 <= width
    };
    let (mut lo, mut hi) = (0, ends.len() - 1);
    if !fits(0) {
        return String::new();
    }
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) { lo = mid } else { hi = mid - 1 }
    }
    format!("{}...", &text[..ends[lo]])
}
