//! A menu's items, in as many columns as it takes to fit them on the screen, laid out as XP lays
//! out a menu (measured against its screen):
//!
//! - Every column is as wide as the widest item. An item fits in a column while the column's
//!   items reach no lower than `max_height`.
//! - Columns are 8px apart, a 1px line in the gap's first pixel, from 2px below the top to 2px
//!   above the bottom.
//! - XP counts each gap as 6px when it sizes the menu, so the last column loses 2px per gap,
//!   clipped by the menu's edge.

use std::cell::Cell;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};

/// The line between columns: Luna's button shadow.
const LINE: gdk::RGBA = gdk::RGBA::new(172.0 / 255.0, 168.0 / 255.0, 153.0 / 255.0, 1.0);
const GAP: i32 = 8;
/// The width XP gives a gap when it sizes the menu.
const GAP_COUNTED: i32 = 6;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Columns {
        pub max_height: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Columns {
        const NAME: &'static str = "WinxpColumns";
        type Type = super::Columns;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Columns {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Columns {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let layout = self.obj().layout();
            let size = match orientation {
                gtk::Orientation::Horizontal => layout.width,
                _ => layout.height,
            };
            (size, size, -1, -1)
        }

        fn size_allocate(&self, _width: i32, _height: i32, _baseline: i32) {
            let layout = self.obj().layout();
            for (child, (x, y, height)) in self.obj().children().zip(layout.places) {
                child.size_allocate(&gtk::Allocation::new(x, y, layout.column, height), -1);
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let layout = self.obj().layout();
            let height = self.obj().height();
            for k in 1..layout.columns {
                let x = k * (layout.column + GAP) - GAP;
                let line = graphene::Rect::new(x as f32, 2.0, 1.0, (height - 4).max(0) as f32);
                snapshot.append_color(&LINE, &line);
            }
            for child in self.obj().children() {
                self.obj().snapshot_child(&child, snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct Columns(ObjectSubclass<imp::Columns>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

struct Layout {
    /// Each child's x, y and height.
    places: Vec<(i32, i32, i32)>,
    columns: i32,
    column: i32,
    width: i32,
    height: i32,
}

impl Columns {
    /// Columns no taller than `max_height`.
    pub fn new(max_height: i32) -> Self {
        let columns: Self = glib::Object::new();
        columns.imp().max_height.set(max_height);
        columns.set_overflow(gtk::Overflow::Hidden);
        columns
    }

    pub fn append(&self, child: &impl IsA<gtk::Widget>) {
        child.set_parent(self);
    }

    fn children(&self) -> impl Iterator<Item = gtk::Widget> {
        std::iter::successors(self.first_child(), |c| c.next_sibling())
    }

    fn layout(&self) -> Layout {
        let sizes: Vec<(i32, i32)> = self
            .children()
            .map(|c| {
                let width = c.measure(gtk::Orientation::Horizontal, -1).1;
                (width, c.measure(gtk::Orientation::Vertical, width).1)
            })
            .collect();
        let column = sizes.iter().map(|s| s.0).max().unwrap_or(0);
        let max_height = self.imp().max_height.get();
        let (mut places, mut columns, mut y, mut height) = (Vec::new(), 1, 0, 0);
        for (i, &(_, h)) in sizes.iter().enumerate() {
            if i > 0 && y + h > max_height {
                columns += 1;
                y = 0;
            }
            places.push(((columns - 1) * (column + GAP), y, h));
            y += h;
            height = height.max(y);
        }
        Layout {
            places,
            columns,
            column,
            width: columns * column + (columns - 1) * GAP_COUNTED,
            height,
        }
    }
}
