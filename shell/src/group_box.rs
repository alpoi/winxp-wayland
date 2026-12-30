//! XP's group box as it draws one on a tab's page ([Button.GroupBox]): an outline from 6px down,
//! broken where its label is, and the label on the page itself, as a gradient shows through
//! it. (The GTK theme's frame puts its label on a patch of the dialog's colour, which is how XP
//! draws it on a plain dialog.) With Luna's bitmap (22x20, SizingMargins 4, tiled, its middle
//! left out), its corners are its own pixels; its edges are one colour along their length.
//! Measured on Taskbar and Start Menu Properties: the label 9px in, at the top; the line stops
//! 7px in and starts again 2px after the label.

use std::cell::OnceCell;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene};

use crate::luna;

/// The look-alike's colour, the bitmap's edges'.
const EDGE: gdk::RGBA = gdk::RGBA::new(
    0xD0 as f32 / 255.0,
    0xD0 as f32 / 255.0,
    0xBF as f32 / 255.0,
    1.0,
);
const CORNER: usize = 4;
const LABEL_X: i32 = 9;
const LINE_DOWN: i32 = 6;
const PATCH_HEIGHT: f32 = 15.0;

/// The outline: each corner's 4x4 pixels, and the top, bottom, left and right edges' colours.
pub struct Pattern {
    corners: [[[Option<gdk::RGBA>; CORNER]; CORNER]; 4],
    edges: [gdk::RGBA; 4],
}

impl Pattern {
    fn luna() -> Option<Pattern> {
        let texture = luna::group_box()?;
        let (w, h) = (texture.width() as usize, texture.height() as usize);
        let mut downloader = gdk::TextureDownloader::new(&texture);
        downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
        let (bytes, stride) = downloader.download_bytes();
        let at = |x: usize, y: usize| {
            let p = &bytes[y * stride + x * 4..][..4];
            (p[3] > 0).then(|| {
                gdk::RGBA::new(
                    f32::from(p[0]) / 255.0,
                    f32::from(p[1]) / 255.0,
                    f32::from(p[2]) / 255.0,
                    f32::from(p[3]) / 255.0,
                )
            })
        };
        let corner = |x0: usize, y0: usize| {
            std::array::from_fn(|y| std::array::from_fn(|x| at(x0 + x, y0 + y)))
        };
        Some(Pattern {
            corners: [
                corner(0, 0),
                corner(w - CORNER, 0),
                corner(0, h - CORNER),
                corner(w - CORNER, h - CORNER),
            ],
            edges: [
                at(CORNER, 0)?,
                at(CORNER, h - 1)?,
                at(0, CORNER)?,
                at(w - 1, CORNER)?,
            ],
        })
    }

    /// A 1px chamfer at each corner, as the GTK theme's frame.
    fn look_alike() -> Pattern {
        let mut corner = [[None; CORNER]; CORNER];
        for (x, y) in [(2, 0), (3, 0), (1, 1), (0, 2), (0, 3)] {
            corner[y][x] = Some(EDGE);
        }
        let flip_x = |c: [[Option<gdk::RGBA>; CORNER]; CORNER]| {
            c.map(|mut row| {
                row.reverse();
                row
            })
        };
        let flip_y = |mut c: [[Option<gdk::RGBA>; CORNER]; CORNER]| {
            c.reverse();
            c
        };
        Pattern {
            corners: [
                corner,
                flip_x(corner),
                flip_y(corner),
                flip_y(flip_x(corner)),
            ],
            edges: [EDGE; 4],
        }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct GroupBox {
        pub label: OnceCell<gtk::Label>,
        pub pattern: OnceCell<Pattern>,
        pub page: OnceCell<Option<gdk::Texture>>,
    }

    impl GroupBox {
        /// The label's patch, the line's gap and 15 rows down: XP paints it with the page's
        /// bitmap again, its rows where the page's are but its columns 13px further right
        /// (measured on both of Taskbar and Start Menu Properties' boxes, 9px into the page).
        fn patch(&self, snapshot: &gtk::Snapshot, x: i32, width: i32) {
            let Some(texture) = self.page.get_or_init(luna::tab_body) else {
                return;
            };
            let widget = self.obj();
            let Some(at) = widget
                .parent()
                .and_then(|page| widget.compute_point(&page, &graphene::Point::zero()))
            else {
                return;
            };
            let (tw, th) = (texture.width() as f32, texture.height() as f32);
            let origin_x = 13.0 - at.x();
            let first = ((x as f32 - origin_x) / tw).floor();
            snapshot.push_clip(&graphene::Rect::new(
                x as f32,
                0.0,
                width as f32,
                PATCH_HEIGHT,
            ));
            let mut left = origin_x + first * tw;
            while left < (x + width) as f32 {
                snapshot.append_texture(texture, &graphene::Rect::new(left, -at.y(), tw, th));
                left += tw;
            }
            snapshot.pop();
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GroupBox {
        const NAME: &'static str = "WinxpGroupBox";
        type Type = super::GroupBox;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for GroupBox {
        fn dispose(&self) {
            if let Some(label) = self.label.get() {
                label.unparent();
            }
        }
    }

    impl WidgetImpl for GroupBox {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            match self.label.get() {
                Some(label) => label.measure(orientation, for_size),
                None => (0, 0, -1, -1),
            }
        }

        fn size_allocate(&self, _width: i32, _height: i32, _baseline: i32) {
            if let Some(label) = self.label.get() {
                let (_, width, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
                let (_, height, _, _) = label.measure(gtk::Orientation::Vertical, width);
                let at = gtk::gsk::Transform::new()
                    .translate(&graphene::Point::new(LABEL_X as f32, 0.0));
                label.allocate(width, height, -1, Some(at));
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (w, h) = (widget.width(), widget.height() - LINE_DOWN);
            let Some(pattern) = self.pattern.get() else {
                return;
            };
            let c = CORNER as i32;
            if w < 2 * c || h < 2 * c {
                return;
            }
            let rect = |x: i32, y: i32, width: i32, height: i32, color: &gdk::RGBA| {
                if width > 0 && height > 0 {
                    let bounds = graphene::Rect::new(
                        x as f32,
                        (LINE_DOWN + y) as f32,
                        width as f32,
                        height as f32,
                    );
                    snapshot.append_color(color, &bounds);
                }
            };
            let origins = [(0, 0), (w - c, 0), (0, h - c), (w - c, h - c)];
            for (corner, (x0, y0)) in pattern.corners.iter().zip(origins) {
                for (y, row) in corner.iter().enumerate() {
                    for (x, color) in row.iter().enumerate() {
                        if let Some(color) = color {
                            rect(x0 + x as i32, y0 + y as i32, 1, 1, color);
                        }
                    }
                }
            }
            let [top, bottom, left, right] = &pattern.edges;
            // The top, broken from 7px in to 2px after the label.
            let label_width = self.label.get().map_or(0, |l| l.width());
            if label_width > 0 {
                let (gap, resume) = (LABEL_X - 2, LABEL_X + label_width + 2);
                self.patch(snapshot, gap, resume - gap);
                rect(c, 0, gap - c, 1, top);
                rect(resume, 0, w - c - resume, 1, top);
            } else {
                rect(c, 0, w - 2 * c, 1, top);
            }
            rect(c, h - 1, w - 2 * c, 1, bottom);
            rect(0, c, 1, h - 2 * c, left);
            rect(w - 1, c, 1, h - 2 * c, right);
            if let Some(label) = self.label.get() {
                widget.snapshot_child(label, snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct GroupBox(ObjectSubclass<imp::GroupBox>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl GroupBox {
    /// On a tab's page.
    pub fn new(title: &str) -> Self {
        Self::with_label(gtk::Label::new(Some(title)))
    }

    /// On a dialog, whose plain colour is behind its label, which has an access key.
    pub fn on_dialog(title: &str) -> Self {
        let widget = Self::with_label(gtk::Label::with_mnemonic(title));
        let _ = widget.imp().page.set(None);
        widget
    }

    pub fn label(&self) -> &gtk::Label {
        self.imp().label.get().expect("set when it was made")
    }

    fn with_label(label: gtk::Label) -> Self {
        let widget: Self = glib::Object::new();
        widget.add_css_class("group-box");
        label.set_parent(&widget);
        let imp = widget.imp();
        let _ = imp.label.set(label);
        let _ = imp
            .pattern
            .set(Pattern::luna().unwrap_or_else(Pattern::look_alike));
        widget
    }
}
