//! Display Properties' Appearance tab: a preview of the style's windows, its three lists, each with
//! what there is, and Effects... (effects.rs).
//!
//! Laid out as XP's (`xp.sh probe windows`, scene `display-appearance`). XP draws the preview with
//! the theme, as it does windows, so it's put together here from the bitmaps labwc draws frames
//! with: two windows with the frame's 4px border and 30px caption, and a message box with a
//! dialog's, 3px and 29px, where the caption's bitmap isn't stretched.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::cairo;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::pango;
use gtk::prelude::*;

use crate::background::Background;
use crate::browse::{FACE, WHITE, set_color};
use crate::color_button::{DARK, LIGHT, SHADOW, edge, fill, rgb};
use crate::display_properties::button;
use crate::effects::{self, Effects};
use crate::{dialogs, luna, notifications};

/// The preview, its sunken edge 2px wide inside a 1px one of the page's.
const PREVIEW: (i32, i32) = (353, 191);
/// Its windows, in it.
const INACTIVE: Frame = Frame::new((11, 11, 314, 137), 4, "inactive");
const ACTIVE: Frame = Frame::new((21, 33, 321, 135), 4, "active");
const MESSAGE: Frame = Frame::new((101, 61, 150, 100), 3, "active");
/// Their caption buttons, the last first.
const BUTTONS: [&str; 3] = ["close", "max", "iconify"];
const CAPTION_TEXT: u32 = 0xff_ff_ff;
const CAPTION_SHADOW: u32 = 0x0a_18_83;
const INACTIVE_TEXT: u32 = 0xd8_e4_f8;

pub struct Frame {
    rect: (i32, i32, i32, i32),
    border: i32,
    state: &'static str,
}

pub struct AppearanceTab {
    preview: gtk::DrawingArea,
    /// The desktop's colour, as the Desktop tab has it, applied or not.
    desktop: Cell<u32>,
    effects: Cell<Effects>,
}

impl AppearanceTab {
    /// Lay the tab out on its page; `changed` is called as anything on it is.
    pub fn new(page: &gtk::Fixed, changed: impl Fn() + 'static) -> Rc<Self> {
        let preview = gtk::DrawingArea::builder()
            .content_width(PREVIEW.0)
            .content_height(PREVIEW.1)
            .build();
        page.put(&preview, 13.0, 10.0);

        for (text, name, y) in [
            ("_Windows and buttons:", "Windows XP style", 213),
            ("_Color scheme:", "Default (blue)", 258),
            ("_Font size:", "Normal", 306),
        ] {
            let list = gtk::DropDown::from_strings(&[name]);
            list.set_size_request(197, 21);
            notifications::without_scroll_bar(&list);
            dialogs::combo_keys(&list);
            let label = gtk::Label::with_mnemonic(text);
            label.set_mnemonic_widget(Some(&list));
            page.put(&label, 11.0, y.into());
            let below = if y == 258 { 17 } else { 16 };
            page.put(&list, 11.0, (y + below).into());
        }
        let effects = button(page, "_Effects...", 285, 293, 83);
        button(page, "A_dvanced", 285, 322, 83).set_sensitive(false);

        let tab = Rc::new(Self {
            preview,
            desktop: Cell::new(rgb(Background::kept().color)),
            effects: Cell::new(effects::set()),
        });
        let weak = Rc::downgrade(&tab);
        tab.preview.set_draw_func(move |area, cr, _, _| {
            if let Some(tab) = weak.upgrade()
                && let Err(e) = draw(area, cr, tab.desktop.get())
            {
                log!("cannot draw the appearance's preview: {e}");
            }
        });
        let changed = Rc::new(changed);
        let weak = Rc::downgrade(&tab);
        effects.connect_clicked(move |button| {
            let window = button.root().and_downcast::<gtk::Window>();
            let (Some(tab), Some(window)) = (weak.upgrade(), window) else {
                return;
            };
            let (weak, changed) = (weak.clone(), changed.clone());
            effects::open(&window, tab.effects.get(), move |effects| {
                if let Some(tab) = weak.upgrade() {
                    tab.effects.set(effects);
                    changed();
                }
            });
        });
        tab
    }

    /// Another colour was picked for the desktop.
    pub fn show_desktop(&self, color: [u8; 3]) {
        self.desktop.set(rgb(color));
        self.preview.queue_draw();
    }

    /// Keep what's been chosen.
    pub fn apply(&self) {
        let effects = self.effects.get();
        if effects != effects::set() {
            effects.keep();
        }
    }
}

thread_local! {
    /// The bitmaps, as they're read.
    static IMAGES: RefCell<std::collections::HashMap<String, Option<Pixbuf>>> = RefCell::default();
}

fn image(name: &str) -> Option<Pixbuf> {
    IMAGES.with_borrow_mut(|images| {
        (images.entry(name.to_owned()))
            .or_insert_with(|| luna::frame_part(name))
            .clone()
    })
}

/// Draw `from` of a bitmap (x, y, width, height) over `to`, stretched if that's larger.
fn part(
    cr: &cairo::Context,
    image: &Pixbuf,
    from: (i32, i32, i32, i32),
    to: (i32, i32, i32, i32),
) -> Result<(), cairo::Error> {
    if to.2 <= 0 || to.3 <= 0 {
        return Ok(());
    }
    let from = image.new_subpixbuf(from.0, from.1, from.2, from.3);
    cr.save()?;
    cr.rectangle(to.0.into(), to.1.into(), to.2.into(), to.3.into());
    cr.clip();
    cr.translate(to.0.into(), to.1.into());
    cr.scale(
        f64::from(to.2) / f64::from(from.width()),
        f64::from(to.3) / f64::from(from.height()),
    );
    cr.set_source_pixbuf(&from, 0.0, 0.0);
    cr.source().set_filter(cairo::Filter::Nearest);
    cr.paint()?;
    cr.restore()
}

fn whole(cr: &cairo::Context, name: &str, (x, y): (i32, i32)) -> Result<(), cairo::Error> {
    if let Some(image) = image(name) {
        let size = (image.width(), image.height());
        part(cr, &image, (0, 0, size.0, size.1), (x, y, size.0, size.1))?;
    }
    Ok(())
}

impl Frame {
    pub const fn new(rect: (i32, i32, i32, i32), border: i32, state: &'static str) -> Self {
        Self {
            rect,
            border,
            state,
        }
    }

    /// Its caption's height, with the border above it.
    fn caption(&self) -> i32 {
        26 + self.border
    }

    /// Draw it, its inside in `color`, with its title and its caption buttons, the last first.
    fn draw(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
        color: u32,
        title: &str,
        buttons: &[&str],
    ) -> Result<(), cairo::Error> {
        let (x, y, w, h) = self.rect;
        let (b, caption, state) = (self.border, self.caption(), self.state);
        fill(cr, color, (x + b, y + caption, w - 2 * b, h - caption - b));
        // The pieces are fitted to labwc's frame: the caption repeats row 10, which a dialog's
        // doesn't, and a dialog's sides and bottom leave out a column and a row more.
        let rows: &[(i32, i32)] = if b == 4 {
            &[(0, 30)]
        } else {
            &[(0, 11), (12, 18)]
        };
        for (piece, px, pw) in [
            ("top-left", x, 28),
            ("top", x + 28, w - 63),
            ("top-right", x + w - 35, 35),
        ] {
            if let Some(image) = image(&format!("frame-{piece}-{state}")) {
                let mut down = y;
                for &(row, count) in rows {
                    let from = (0, row, image.width(), count);
                    part(cr, &image, from, (px, down, pw, count))?;
                    down += count;
                }
            }
        }
        for (piece, px) in [("left", x), ("right", x + w - b)] {
            if let Some(image) = image(&format!("frame-{piece}-{state}")) {
                let from = (4 - b, 0, b, image.height());
                part(cr, &image, from, (px, y + caption, b, h - caption - b))?;
            }
        }
        let rows: &[i32] = if b == 4 { &[0, 1, 2, 3] } else { &[0, 2, 3] };
        for (piece, px, pw) in [
            ("bottom-left", x, 5),
            ("bottom", x + 5, w - 10),
            ("bottom-right", x + w - 5, 5),
        ] {
            if let Some(image) = image(&format!("frame-{piece}-{state}")) {
                for (i, &row) in (0..).zip(rows) {
                    let from = (0, row, image.width(), 1);
                    part(cr, &image, from, (px, y + h - b + i, pw, 1))?;
                }
            }
        }
        for (i, name) in (0..).zip(buttons) {
            let at = (x + w - b - 23 - 23 * i, y + b + 2);
            whole(cr, &format!("{name}-{state}"), at)?;
        }

        let layout = area.create_pango_layout(Some(title));
        let mut font = pango::FontDescription::from_string("Trebuchet MS Bold");
        font.set_absolute_size(f64::from(13 * pango::SCALE));
        layout.set_font_description(Some(&font));
        let (tx, ty) = (x + b + 4, y + b + 4);
        if state == "active" {
            text(cr, &layout, CAPTION_SHADOW, (tx + 1, ty + 1));
            text(cr, &layout, CAPTION_TEXT, (tx, ty));
        } else {
            text(cr, &layout, INACTIVE_TEXT, (tx, ty));
        }
        Ok(())
    }
}

fn text(cr: &cairo::Context, layout: &pango::Layout, color: u32, (x, y): (i32, i32)) {
    set_color(cr, color);
    cr.move_to(x.into(), y.into());
    pangocairo::functions::show_layout(cr, layout);
}

/// Text in "MS Shell Dlg", 11px.
fn message(area: &gtk::DrawingArea, words: &str) -> pango::Layout {
    let layout = area.create_pango_layout(Some(words));
    let mut font = pango::FontDescription::from_string("Microsoft Sans Serif");
    font.set_absolute_size(f64::from(11 * pango::SCALE));
    layout.set_font_description(Some(&font));
    layout
}

fn draw(area: &gtk::DrawingArea, cr: &cairo::Context, desktop: u32) -> Result<(), cairo::Error> {
    let (w, h) = PREVIEW;
    fill(cr, FACE, (0, 0, w, h));
    edge(cr, (1, 1, w - 2, h - 2), SHADOW, WHITE);
    edge(cr, (2, 2, w - 4, h - 4), DARK, LIGHT);
    fill(cr, desktop, (3, 3, w - 6, h - 6));

    INACTIVE.draw(area, cr, WHITE, "Inactive Window", &BUTTONS)?;
    window(area, cr, &ACTIVE)?;

    MESSAGE.draw(area, cr, FACE, "Message Box", &["close"])?;
    let (x, y, ..) = MESSAGE.rect;
    let (bx, by, bw, bh) = (x + 35, y + 48, 80, 30);
    // Its frame of a default button, 20x23, whose margins are 8 and 9.
    if let Some(button) = image("button") {
        let cols = [
            (0, bx, 8, 8),
            (8, bx + 8, 4, bw - 16),
            (12, bx + bw - 8, 8, 8),
        ];
        let rows = [
            (92, by, 9, 9),
            (101, by + 9, 5, bh - 18),
            (106, by + bh - 9, 9, 9),
        ];
        for (sx, dx, sw, dw) in cols {
            for (sy, dy, sh, dh) in rows {
                part(cr, &button, (sx, sy, sw, sh), (dx, dy, dw, dh))?;
            }
        }
    }
    let ok = message(area, "OK");
    let (tw, th) = ok.pixel_size();
    text(cr, &ok, 0, (bx + (bw - tw) / 2, by + (bh - th) / 2));
    Ok(())
}

/// Draw the active window, with its text and scroll bar, in the Themes tab's sample too.
pub fn window(
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
    frame: &Frame,
) -> Result<(), cairo::Error> {
    frame.draw(area, cr, WHITE, "Active Window", &BUTTONS)?;
    let ((x, y, w, h), b) = (frame.rect, frame.border);
    let (top, height) = (y + frame.caption(), h - frame.caption() - b);
    text(cr, &message(area, "Window Text"), 0, (x + b, top));
    let bar = x + w - b - 17;
    if let Some(shaft) = image("scroll-shaft-vertical-normal") {
        part(cr, &shaft, (0, 0, 17, 1), (bar, top, 17, height))?;
    }
    whole(cr, "scroll-up-normal", (bar, top))?;
    whole(cr, "scroll-down-normal", (bar, top + height - 17))?;
    whole(cr, "scroll-thumb-vertical-normal-start", (bar, top + 17))?;
    if let Some(middle) = image("scroll-thumb-vertical-normal-middle") {
        part(cr, &middle, (0, 0, 17, 7), (bar, top + 22, 17, 7))?;
    }
    whole(cr, "scroll-thumb-vertical-normal-end", (bar, top + 29))?;
    whole(cr, "scroll-gripper-vertical-normal", (bar + 4, top + 21))?;
    Ok(())
}
