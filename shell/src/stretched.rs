//! An image stretched to fill the widget without smoothing, as XP stretches its theme bitmaps
//! (StretchBlt, nearest neighbour). CSS can't do this: GTK smooths scaled backgrounds, and when it
//! shrinks one it samples a half-size copy, blurring it vertically too.
//!
//! With slices set, only the columns and rows between them stretch and those at the edges stay
//! as they are, as XP stretches a bitmap within its SizingMargins.

use gtk::gdk_pixbuf::Pixbuf;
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
        /// Columns kept unscaled on the left and on the right, rows at the top and the bottom.
        pub slices: Cell<(i32, i32, i32, i32)>,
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
            let (left, right, top, bottom) = self.slices.get();
            let columns = parts(
                width as f32,
                texture.width() as f32,
                left as f32,
                right as f32,
            );
            let rows = parts(
                height as f32,
                texture.height() as f32,
                top as f32,
                bottom as f32,
            );
            for (cx, cw, px, pw) in &columns {
                for (cy, ch, py, ph) in &rows {
                    snapshot.push_clip(&graphene::Rect::new(*cx, *cy, *cw, *ch));
                    let bounds = graphene::Rect::new(*px, *py, *pw, *ph);
                    snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, &bounds);
                    snapshot.pop();
                }
            }
        }
    }
}

/// Along one axis of `size` pixels, the parts of a texture `texture` long with `lo` and `hi`
/// pixels unscaled at its ends: each part's clip (start, length) and where the whole texture is
/// placed for it (start, length), so that its slice lands on the part.
fn parts(size: f32, texture: f32, lo: f32, hi: f32) -> Vec<(f32, f32, f32, f32)> {
    if lo == 0.0 && hi == 0.0 {
        return vec![(0.0, size, 0.0, size)];
    }
    let middle = size - lo - hi;
    let scale = middle / (texture - lo - hi);
    [
        (0.0, lo.min(size), 0.0, texture),
        (lo, middle, lo - lo * scale, texture * scale),
        ((size - hi).max(0.0), hi.min(size), size - texture, texture),
    ]
    .into_iter()
    .filter(|part| part.1 > 0.0)
    .collect()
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
        let (_, _, top, bottom) = self.imp().slices.get();
        self.imp().slices.set((left, right, top, bottom));
        self.queue_draw();
    }

    /// Keep `top` and `bottom` rows of the texture unscaled; only those between stretch.
    pub fn set_row_slices(&self, top: i32, bottom: i32) {
        let (left, right, _, _) = self.imp().slices.get();
        self.imp().slices.set((left, right, top, bottom));
        self.queue_draw();
    }

    pub fn set_texture(&self, texture: &gdk::Texture) {
        let old = self.imp().texture.replace(Some(texture.clone()));
        if old.as_ref() != Some(texture) {
            self.queue_draw();
        }
    }
}

/// `part` of a picture (x, y, width, height) in another size without smoothing, each pixel the one
/// at its middle, as StretchBlt: for what's drawn by cairo, or must be exact (a GPU's sampling
/// may pick the pixel before).
pub fn stretched(
    picture: &Pixbuf,
    part: (i32, i32, i32, i32),
    (width, height): (i32, i32),
) -> Pixbuf {
    let (x0, y0, from_width, from_height) = part;
    let middle = |i: i32, from: i32, to: i32| (2 * i + 1) * from / (2 * to);
    let (from, channels) = (picture.read_pixel_bytes(), picture.n_channels());
    let mut pixels = Vec::with_capacity((width * height * channels) as usize);
    for y in 0..height {
        for x in 0..width {
            let from_x = x0 + middle(x, from_width, width);
            let from_y = y0 + middle(y, from_height, height);
            let at = (from_y * picture.rowstride() + from_x * channels) as usize;
            pixels.extend_from_slice(&from[at..at + channels as usize]);
        }
    }
    Pixbuf::from_bytes(
        &glib::Bytes::from_owned(pixels),
        picture.colorspace(),
        picture.has_alpha(),
        picture.bits_per_sample(),
        width,
        height,
        width * channels,
    )
}
