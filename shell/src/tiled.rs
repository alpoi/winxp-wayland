//! A bitmap drawn as XP draws a theme part with SizingType Tile: the corners as they are, and
//! the edges and the middle tiled between the SizingMargins, unscaled.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene};

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Default)]
    pub struct Tiled {
        pub texture: RefCell<Option<gdk::Texture>>,
        /// SizingMargins: left, right, top, bottom.
        pub margins: Cell<(i32, i32, i32, i32)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tiled {
        const NAME: &'static str = "WinxpTiled";
        type Type = super::Tiled;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Tiled {}

    impl WidgetImpl for Tiled {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(texture) = &*self.texture.borrow() else {
                return;
            };
            let widget = self.obj();
            let (w, h) = (widget.width(), widget.height());
            let (tw, th) = (texture.width(), texture.height());
            let (l, r, t, b) = self.margins.get();
            // (start, end) on the widget and in the texture, for each third of each axis.
            let xs = [(0, l, 0, l), (l, w - r, l, tw - r), (w - r, w, tw - r, tw)];
            let ys = [(0, t, 0, t), (t, h - b, t, th - b), (h - b, h, th - b, th)];
            let rect = |x: i32, y: i32, w: i32, h: i32| {
                graphene::Rect::new(x as f32, y as f32, w as f32, h as f32)
            };
            for &(x0, x1, sx0, sx1) in &xs {
                for &(y0, y1, sy0, sy1) in &ys {
                    if x1 <= x0 || y1 <= y0 || sx1 <= sx0 || sy1 <= sy0 {
                        continue;
                    }
                    // One tile: the texture's part, placed at the area's corner and repeated.
                    let tile = rect(x0, y0, sx1 - sx0, sy1 - sy0);
                    snapshot.push_repeat(&rect(x0, y0, x1 - x0, y1 - y0), Some(&tile));
                    snapshot.push_clip(&tile);
                    snapshot.append_texture(texture, &rect(x0 - sx0, y0 - sy0, tw, th));
                    snapshot.pop();
                    snapshot.pop();
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct Tiled(ObjectSubclass<imp::Tiled>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Tiled {
    /// `texture` with SizingMargins `left`, `right`, `top` and `bottom`, in XP's order.
    pub fn new(texture: gdk::Texture, left: i32, right: i32, top: i32, bottom: i32) -> Self {
        let widget: Self = glib::Object::new();
        widget.imp().texture.replace(Some(texture));
        widget.imp().margins.set((left, right, top, bottom));
        widget
    }
}
