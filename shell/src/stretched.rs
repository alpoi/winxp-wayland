//! An image stretched to fill the widget without smoothing, as XP stretches its theme bitmaps
//! (StretchBlt, nearest neighbour). CSS can't do this: GTK smooths scaled backgrounds, and when it
//! shrinks one it samples a half-size copy, blurring it vertically too.
//!
//! With slices set, only the columns between them stretch and the left and right ones stay as
//! they are, as XP stretches a bitmap within its SizingMargins.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene, gsk};

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Default)]
    pub struct Stretched {
        pub texture: RefCell<Option<gdk::Texture>>,
        /// Columns kept unscaled on the left and on the right.
        pub slices: Cell<(i32, i32)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stretched {
        const NAME: &'static str = "WinxpStretched";
        type Type = super::Stretched;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Stretched {}

    impl WidgetImpl for Stretched {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (width, height) = (widget.width(), widget.height());
            let Some(texture) = &*self.texture.borrow() else {
                return;
            };
            if width <= 0 || height <= 0 {
                return;
            }
            let (left, right) = self.slices.get();
            let (w, h) = (width as f32, height as f32);
            let draw = |x: f32, scaled_width: f32| {
                let bounds = graphene::Rect::new(x, 0.0, scaled_width, h);
                snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, &bounds);
            };
            if left == 0 && right == 0 {
                draw(0.0, w);
                return;
            }
            // Each part is the whole texture placed so that its slice lands on the part, clipped.
            let tw = texture.width() as f32;
            let (l, r) = (left as f32, right as f32);
            let clip = |x: f32, clip_width: f32, place: &dyn Fn()| {
                if clip_width > 0.0 {
                    snapshot.push_clip(&graphene::Rect::new(x, 0.0, clip_width, h));
                    place();
                    snapshot.pop();
                }
            };
            clip(0.0, l.min(w), &|| draw(0.0, tw));
            let middle = w - l - r;
            if middle > 0.0 {
                let scale = middle / (tw - l - r);
                clip(l, middle, &|| draw(l - l * scale, tw * scale));
            }
            clip((w - r).max(0.0), r.min(w), &|| draw(w - tw, tw));
        }
    }
}

glib::wrapper! {
    pub struct Stretched(ObjectSubclass<imp::Stretched>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Stretched {
    pub fn new(texture: gdk::Texture) -> Self {
        let widget: Self = glib::Object::new();
        widget.imp().texture.replace(Some(texture));
        widget
    }

    /// Keep `left` and `right` columns of the texture unscaled; only those between stretch.
    pub fn set_slices(&self, left: i32, right: i32) {
        self.imp().slices.set((left, right));
        self.queue_draw();
    }

    pub fn set_texture(&self, texture: &gdk::Texture) {
        let old = self.imp().texture.replace(Some(texture.clone()));
        if old.as_ref() != Some(texture) {
            self.queue_draw();
        }
    }
}
