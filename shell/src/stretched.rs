//! An image stretched to fill the widget without smoothing, as XP stretches its theme bitmaps
//! (StretchBlt, nearest neighbour). CSS can't do this: GTK smooths scaled backgrounds, and when it
//! shrinks one it samples a half-size copy, blurring it vertically too.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene, gsk};

mod imp {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    pub struct Stretched {
        pub texture: RefCell<Option<gdk::Texture>>,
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
            if let (Some(texture), true) = (&*self.texture.borrow(), width > 0 && height > 0) {
                let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
                snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, &bounds);
            }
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
}
