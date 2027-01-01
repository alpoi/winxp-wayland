//! Display Properties' Settings tab: the resolution (outputs.rs), for the screen the dialog is on.
//! As in XP, a new one is set first and then asked about (`message_box::ask_keep_settings`), and
//! put back unless it's to be kept.
//!
//! Laid out as XP's (scene `display-settings`), for one screen. Its monitor shows the desktop that
//! is drawn on its bitmap, whose window and Recycle Bin get smaller as the resolution gets larger.
//! Every Wayland screen here has 32-bit colour, so that's the one colour quality there is.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, glib};

use crate::background::PREVIEW;
use crate::browse::set_color;
use crate::display_properties::{SCREEN, button};
use crate::group_box::GroupBox;
use crate::outputs::{self, Mode, Screen};
use crate::slider::Slider;
use crate::stretched::stretched;
use crate::{dialogs, display_properties, luna, message_box};

/// The resolution the monitor's bitmap is drawn at, and how much of its screen is above the
/// taskbar, which doesn't shrink.
const DRAWN: (i32, i32) = (800, 600);
const DESKTOP_HEIGHT: i32 = 104;
/// The colours, in their edge.
const COLORS: (i32, i32) = (155, 15);

pub struct Settings {
    /// None if labwc doesn't tell.
    screen: RefCell<Option<Screen>>,
    sizes: Vec<(i32, i32)>,
    slider: Rc<Slider>,
    size: gtk::Label,
    monitor: gtk::DrawingArea,
    /// Whether the slider has been moved since the last Apply.
    moved: Cell<bool>,
}

impl Settings {
    /// Lay the tab out on its page; `changed` is called as the slider moves.
    pub fn new(page: &gtk::Fixed, changed: impl Fn() + 'static) -> Rc<Self> {
        let connector = message_box::monitor().and_then(|m| m.connector());
        let screen = outputs::screen(connector.as_deref());
        let sizes = screen.as_ref().map_or(vec![DRAWN], |s| s.sizes.clone());
        let at = at(&sizes, screen.as_ref());

        let monitor = display_properties::monitor(page);
        let put = |text: &str, x: i32, y: i32| {
            let label = gtk::Label::new(Some(text));
            page.put(&label, x.into(), y.into());
            label
        };
        put("Display:", 11, 202);
        let name = put(&screen.as_ref().map_or(String::new(), name), 11, 218);
        name.set_wrap(true);
        name.set_lines(2);
        name.set_xalign(0.0);
        name.set_max_width_chars(1);
        name.set_size_request(357, -1);

        let group = |title: &str, x: i32, width: i32| {
            let group = GroupBox::new(title);
            group.set_size_request(width, 70);
            page.put(&group, x.into(), 245.0);
            group
        };
        let resolution = group("_Screen resolution", 11, 173);
        put("Less", 20, 262);
        put("More", 146, 262);
        let slider = Slider::new(87, 28, sizes.len(), at);
        slider.area.set_sensitive(screen.is_some());
        page.put(&slider.area, 48.0, 262.0);
        resolution.label().set_mnemonic_widget(Some(&slider.area));
        let size = put("", 21, 294);
        size.set_size_request(150, -1);

        let quality = group("_Color quality", 194, 174);
        let qualities = gtk::DropDown::from_strings(&["Highest (32 bit)"]);
        qualities.set_size_request(155, 21);
        dialogs::combo_keys(&qualities);
        page.put(&qualities, 203.0, 262.0);
        quality.label().set_mnemonic_widget(Some(&qualities));
        let colors = gtk::DrawingArea::builder()
            .content_width(COLORS.0)
            .content_height(COLORS.1)
            .build();
        let picture = luna::display_colors();
        colors.set_draw_func(move |_, cr, _, _| {
            if let Err(e) = draw_colors(cr, picture.as_ref()) {
                log!("cannot draw the colour quality: {e}");
            }
        });
        page.put(&colors, 203.0, 291.0);

        button(page, "_Troubleshoot...", 189, 323, 89).set_sensitive(false);
        button(page, "Ad_vanced", 284, 323, 84).set_sensitive(false);

        let settings = Rc::new(Self {
            screen: RefCell::new(screen),
            sizes,
            slider,
            size,
            monitor,
            moved: Cell::new(false),
        });
        settings.show();
        let weak = Rc::downgrade(&settings);
        settings.slider.connect_moved(move |_| {
            if let Some(settings) = weak.upgrade() {
                settings.moved.set(true);
                settings.show();
                changed();
            }
        });
        let drawn = luna::display_screen();
        let weak = Rc::downgrade(&settings);
        settings.monitor.set_draw_func(move |_, cr, _, _| {
            let (Some(settings), Some(drawn)) = (weak.upgrade(), &drawn) else {
                return;
            };
            if let Err(e) = draw_screen(cr, drawn, settings.chosen()) {
                log!("cannot draw the resolution's preview: {e}");
            }
        });
        settings
    }

    fn chosen(&self) -> (i32, i32) {
        self.sizes[self.slider.at()]
    }

    fn show(&self) {
        let (width, height) = self.chosen();
        self.size.set_label(&format!("{width} by {height} pixels"));
        self.monitor.queue_draw();
    }

    /// Set the resolution chosen, if it's another, and keep it if the user does; `done` is called
    /// once that's settled.
    pub fn apply(self: &Rc<Self>, window: &gtk::Window, done: impl FnOnce() + 'static) {
        let (settings, window) = (self.clone(), window.clone());
        let screen = self.screen.borrow().clone();
        let size = self.chosen();
        let screen = screen.filter(|s| self.moved.take() && s.mode.size != size);
        let Some(screen) = screen else {
            return done();
        };
        glib::spawn_future_local(async move {
            let new = Mode { size, refresh: 0 };
            if !set(&screen.name, new).await {
                message_box::told(
                    &window,
                    "Change Settings",
                    "The display control panel is unable to change the display settings.  The \
                     graphics driver returned an unexpected error",
                    "dialog-warning",
                )
                .await;
            } else if message_box::ask_keep_settings(&window).await {
                outputs::keep(&screen.name);
            } else if !set(&screen.name, screen.mode).await {
                log!("cannot put {} back to {:?}", screen.name, screen.mode);
            }
            settings.reset(&screen.name);
            done();
        });
    }

    /// Show the resolution the screen has now.
    fn reset(&self, name: &str) {
        let screen = outputs::screen(Some(name));
        self.slider.set(at(&self.sizes, screen.as_ref()));
        self.screen.replace(screen);
        self.show();
    }
}

/// Where a screen's size is among `sizes`.
fn at(sizes: &[(i32, i32)], screen: Option<&Screen>) -> usize {
    let is = |size: &(i32, i32)| screen.is_some_and(|s| s.mode.size == *size);
    sizes.iter().position(is).unwrap_or(0)
}

async fn set(name: &str, mode: Mode) -> bool {
    let (answered, wait) = message_box::answer_later();
    outputs::set(name, mode, answered);
    wait.await
}

/// As XP names a display: the monitor, on the graphics adapter.
fn name(screen: &Screen) -> String {
    let monitor = match screen.model.as_str() {
        "" | "Unknown" => "Default Monitor",
        model => model,
    };
    match adapter(&screen.name) {
        Some(adapter) => format!("{monitor} on {adapter}"),
        None => monitor.to_owned(),
    }
}

/// The name of the adapter that has this connector, from udev's database of PCI devices.
fn adapter(connector: &str) -> Option<String> {
    let cards = std::fs::read_dir("/sys/class/drm").ok()?.flatten();
    let named = |card: &std::ffi::OsStr| {
        let card = card.to_str()?;
        let (number, name) = card.strip_prefix("card")?.split_once('-')?;
        (name == connector).then(|| format!("/sys/class/drm/card{number}/device"))
    };
    let device = cards
        .filter_map(|card| named(&card.file_name()))
        .find_map(|device| std::fs::canonicalize(Path::new(&device)).ok())?;
    let id = device.file_name()?.to_str()?;
    let about = std::fs::read_to_string(format!("/run/udev/data/+pci:{id}")).ok()?;
    about
        .lines()
        .find_map(|line| line.strip_prefix("E:ID_MODEL_FROM_DATABASE="))
        .map(|model| product(model).to_owned())
}

/// What an adapter is sold as, which the database gives in brackets after its chip, if at all.
fn product(model: &str) -> &str {
    model
        .strip_suffix(']')
        .and_then(|model| model.split_once('['))
        .map_or(model, |(_, product)| product)
}

/// A side of the drawn desktop at a resolution, as MulDiv rounds.
fn shrunk(length: i32, drawn: i32, wanted: i32) -> i32 {
    (length * drawn * 2 + wanted) / (wanted * 2)
}

/// The monitor's screen at a resolution: its desktop, shrunk to the corner, over its colour.
fn draw_screen(cr: &cairo::Context, drawn: &Pixbuf, size: (i32, i32)) -> Result<(), cairo::Error> {
    let desktop = (
        shrunk(PREVIEW.0, DRAWN.0, size.0),
        shrunk(DESKTOP_HEIGHT, DRAWN.1, size.1),
    );
    cr.set_source_pixbuf(drawn, (-SCREEN.0).into(), (-SCREEN.1).into());
    cr.paint()?;
    cr.rectangle(0.0, 0.0, PREVIEW.0.into(), DESKTOP_HEIGHT.into());
    cr.clip();
    let first = drawn.read_pixel_bytes();
    let at = (SCREEN.1 * drawn.rowstride() + SCREEN.0 * drawn.n_channels()) as usize;
    let [r, g, b] = [0, 1, 2].map(|i| u32::from(first[at + i]));
    set_color(cr, r << 16 | g << 8 | b);
    cr.paint()?;
    let part = (SCREEN.0, SCREEN.1, PREVIEW.0, DESKTOP_HEIGHT);
    cr.set_source_pixbuf(&stretched(drawn, part, desktop), 0.0, 0.0);
    cr.paint()
}

/// The colours there are, in a 1px sunken edge.
fn draw_colors(cr: &cairo::Context, colors: Option<&Pixbuf>) -> Result<(), cairo::Error> {
    let (width, height) = (f64::from(COLORS.0), f64::from(COLORS.1));
    set_color(cr, 0xFFFFFF);
    cr.paint()?;
    set_color(cr, 0xACA899);
    cr.rectangle(0.0, 0.0, width - 1.0, 1.0);
    cr.rectangle(0.0, 0.0, 1.0, height - 1.0);
    cr.fill()?;
    if let Some(colors) = colors {
        let whole = (0, 0, colors.width(), colors.height());
        let inside = stretched(colors, whole, (COLORS.0 - 2, COLORS.1 - 2));
        cr.set_source_pixbuf(&inside, 1.0, 1.0);
        cr.paint()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As measured in XP.
    #[test]
    fn shrinks_the_desktop() {
        let at = |(w, h)| {
            (
                shrunk(PREVIEW.0, DRAWN.0, w),
                shrunk(DESKTOP_HEIGHT, DRAWN.1, h),
            )
        };
        assert_eq!(at((800, 600)), (152, 104));
        assert_eq!(at((1024, 768)), (119, 81));
        assert_eq!(at((1280, 1024)), (95, 61));
    }

    #[test]
    fn names_adapters() {
        assert_eq!(product("AD104 [GeForce RTX 4070]"), "GeForce RTX 4070");
        assert_eq!(product("Virtio 1.0 GPU (QEMU)"), "Virtio 1.0 GPU (QEMU)");
    }
}
