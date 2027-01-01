//! XP's Color dialog (comdlg32's ChooseColor, opened in full), which a colour button's Other...
//! opens: 48 basic colours, 16 of the user's own, and any other by hue and saturation, by
//! luminance, or by number.
//!
//! Laid out as XP's, each control at its place in the 447x299 client area (`xp.sh probe windows`,
//! scenes `color-dialog*`), and does as it was seen to in XP:
//!
//! - It opens on the basic colour it's given, or else on the first. That one's ringed, or the custom
//!   colour it's given, until another is pressed or chosen with Space; the arrows only move the
//!   focus.
//! - Hue, saturation and luminance go to 240 (hue to 239), in whole numbers, and so do the colours
//!   made of them. The picture of them is in steps: 60 hues, 30 saturations, 31 luminances.
//! - A number too high becomes the highest. One deleted comes back once the focus leaves it, and at
//!   once, selected, when anything but a digit is typed.
//! - Add to Custom Colors puts the colour where the focus is, or last was, in the custom colours,
//!   then goes on down and right.
//! - Custom colours are kept whether it's closed with OK or not.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, gdk, glib};

use crate::background::surface;
use crate::browse::{COMMAND, FACE, WHITE};
use crate::color_button::{DARK, LIGHT, SHADOW, default_looks, edge, fill};
use crate::desktop_icon::{Rect, focus_rect};
use crate::{dialogs, message_box};

const COLUMNS: usize = 8;
/// From one colour to the next, and the focus rectangle round one.
const CELL: (i32, i32) = (25, 22);
const FOCUS: (i32, i32) = (26, 23);
const BASIC: [u32; 48] = [
    0xff_80_80, 0xff_ff_80, 0x80_ff_80, 0x00_ff_80, 0x80_ff_ff, 0x00_80_ff, 0xff_80_c0, 0xff_80_ff,
    0xff_00_00, 0xff_ff_00, 0x80_ff_00, 0x00_ff_40, 0x00_ff_ff, 0x00_80_c0, 0x80_80_c0, 0xff_00_ff,
    0x80_40_40, 0xff_80_40, 0x00_ff_00, 0x00_80_80, 0x00_40_80, 0x80_80_ff, 0x80_00_40, 0xff_00_80,
    0x80_00_00, 0xff_80_00, 0x00_80_00, 0x00_80_40, 0x00_00_ff, 0x00_00_a0, 0x80_00_80, 0x80_00_ff,
    0x40_00_00, 0x80_40_00, 0x00_40_00, 0x00_40_40, 0x00_00_80, 0x00_00_40, 0x40_00_40, 0x40_00_80,
    0x00_00_00, 0x80_80_00, 0x80_80_40, 0x80_80_80, 0x40_80_80, 0xc0_c0_c0, 0x40_00_40, 0xff_ff_ff,
];
const CUSTOM: usize = 16;

/// The picture of hues and saturations, and the height of the luminances' too.
const PICTURE: (i32, i32) = (175, 187);
const HUES: i32 = 60;
const SATURATIONS: i32 = 30;
/// The luminances' width, in an edge, and how far right of them a press still counts.
const BAR: i32 = 10;
const BAR_PRESS: i32 = 22;
/// How far above the bar's edge its area begins, for the arrow, whose tip is this far right.
const ABOVE: i32 = 7;
const ARROW_X: i32 = 13;

/// The most of hue, saturation, luminance, red, green and blue.
const MOST: [i32; 6] = [239, 240, 240, 255, 255, 255];

thread_local! {
    static OPEN: Cell<bool> = const { Cell::new(false) };
}

/// Hue, saturation and luminance.
type Hsl = [i32; 3];
type Rgb = [u8; 3];

/// As comdlg32 reckons it, in whole numbers up to 240.
fn to_rgb([hue, saturation, luminance]: Hsl) -> Rgb {
    if saturation == 0 {
        return [(luminance * 255 / 240) as u8; 3];
    }
    let high = if luminance <= 120 {
        (luminance * (240 + saturation) + 120) / 240
    } else {
        luminance + saturation - (luminance * saturation + 120) / 240
    };
    let low = 2 * luminance - high;
    [80, 0, -80].map(|off| {
        let hue = (hue + off).rem_euclid(240);
        let part = match hue {
            0..40 => low + ((high - low) * hue + 20) / 40,
            40..120 => high,
            120..160 => low + ((high - low) * (160 - hue) + 20) / 40,
            _ => low,
        };
        ((part * 255 + 120) / 240) as u8
    })
}

fn to_hsl(rgb: Rgb) -> Hsl {
    let [r, g, b] = rgb.map(i32::from);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (sum, span) = (most + least, most - least);
    let luminance = (sum * 240 + 255) / 510;
    if span == 0 {
        // A grey's hue.
        return [160, 0, luminance];
    }
    let of = if luminance <= 120 { sum } else { 510 - sum };
    let saturation = (span * 240 + of / 2) / of;
    let [r_off, g_off, b_off] = [r, g, b].map(|part| ((most - part) * 40 + span / 2) / span);
    let hue = if r == most {
        b_off - g_off
    } else if g == most {
        80 + r_off - b_off
    } else {
        160 + g_off - r_off
    };
    [hue.rem_euclid(240), saturation, luminance]
}

fn number([r, g, b]: Rgb) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

fn parts(color: u32) -> Rgb {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b]
}

/// Which of `count` steps over `size` pixels one is in.
fn step(at: i32, count: i32, size: i32) -> i32 {
    ((at + 1) * count - 1) / size
}

/// The luminance drawn at a height of the bar, its ends' half as high as the others.
fn bar_luminance(y: i32) -> i32 {
    let i = match y {
        ..4 => 0,
        183.. => 30,
        _ => 1 + step(y - 4, SATURATIONS, PICTURE.1).min(28),
    };
    240 - 8 * i
}

/// The user's own colours.
fn kept() -> Vec<u32> {
    let text = std::fs::read_to_string(crate::state_path("custom-colors")).unwrap_or_default();
    let kept = text.lines().map(|c| u32::from_str_radix(c, 16));
    kept.map(|color| color.unwrap_or(WHITE) & WHITE)
        .chain(std::iter::repeat(WHITE))
        .take(CUSTOM)
        .collect()
}

fn keep(colors: &[u32]) {
    let text: String = colors.iter().map(|c| format!("{c:06x}\n")).collect();
    crate::save_state(&crate::state_path("custom-colors"), &text);
}

/// Rows of colours to choose from.
struct Swatches {
    area: gtk::DrawingArea,
    colors: RefCell<Vec<u32>>,
    focused: Cell<usize>,
    /// The one ringed.
    chosen: Cell<Option<usize>>,
}

impl Swatches {
    fn new(colors: Vec<u32>) -> Rc<Self> {
        let rows = (colors.len() / COLUMNS) as i32;
        let area = gtk::DrawingArea::builder()
            .focusable(true)
            .content_width(CELL.0 * (COLUMNS as i32 - 1) + FOCUS.0)
            .content_height(CELL.1 * (rows - 1) + FOCUS.1)
            .build();
        let this = Rc::new(Self {
            area,
            colors: RefCell::new(colors),
            focused: Cell::new(0),
            chosen: Cell::new(None),
        });
        let weak = Rc::downgrade(&this);
        this.area.set_draw_func(move |_, cr, _, _| {
            if let Some(this) = weak.upgrade()
                && let Err(e) = this.draw(cr)
            {
                log!("cannot draw the colours: {e}");
            }
        });
        (this.area).connect_has_focus_notify(|area| area.queue_draw());
        this
    }

    fn draw(&self, cr: &cairo::Context) -> Result<(), cairo::Error> {
        // For the focus rectangle to invert.
        fill(
            cr,
            FACE,
            (0, 0, self.area.content_width(), self.area.content_height()),
        );
        for (i, color) in self.colors.borrow().iter().enumerate() {
            let (x, y) = place(i);
            if self.chosen.get() == Some(i) {
                fill(cr, 0, (x + 2, y + 2, 22, 19));
            }
            edge(cr, (x + 3, y + 3, 20, 17), SHADOW, WHITE);
            edge(cr, (x + 4, y + 4, 18, 15), DARK, LIGHT);
            fill(cr, *color, (x + 5, y + 5, 16, 13));
        }
        if self.area.has_focus() {
            let (x, y) = place(self.focused.get());
            let (width, height) = FOCUS;
            // Its dots are where the window's pixels, not the area's, have them.
            cr.translate(1.0, 0.0);
            let x = x - 1;
            focus_rect(
                cr,
                Rect {
                    x,
                    y,
                    width,
                    height,
                },
            )?;
        }
        Ok(())
    }

    /// The colour at a point.
    fn at(&self, x: f64, y: f64) -> Option<usize> {
        let (x, y) = (x as i32, y as i32);
        (0..self.colors.borrow().len()).find(|&i| {
            let (left, top) = place(i);
            (left + 3..left + 23).contains(&x) && (top + 3..top + 20).contains(&y)
        })
    }

    /// Where an arrow key goes: nowhere past an edge.
    fn moved(&self, key: gdk::Key) -> Option<usize> {
        use gdk::Key;
        let (at, count) = (self.focused.get(), self.colors.borrow().len());
        let column = at % COLUMNS;
        Some(match key {
            Key::Left | Key::KP_Left if column > 0 => at - 1,
            Key::Right | Key::KP_Right if column < COLUMNS - 1 => at + 1,
            Key::Up | Key::KP_Up if at >= COLUMNS => at - COLUMNS,
            Key::Down | Key::KP_Down if at + COLUMNS < count => at + COLUMNS,
            Key::Left | Key::KP_Left | Key::Right | Key::KP_Right => at,
            Key::Up | Key::KP_Up | Key::Down | Key::KP_Down => at,
            _ => return None,
        })
    }

    fn focus(&self, i: usize) {
        self.focused.set(i);
        self.area.queue_draw();
    }

    /// Have `chosen` told of the colour pressed, or chosen with Space.
    fn connect(self: &Rc<Self>, chosen: impl Fn(usize) + Clone + 'static) {
        let press = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed({
            let chosen = chosen.clone();
            move |_, _, x, y| {
                if let Some(this) = weak.upgrade()
                    && let Some(i) = this.at(x, y)
                {
                    this.area.grab_focus();
                    this.focus(i);
                    chosen(i);
                }
            }
        });
        self.area.add_controller(press);

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let Some(this) = weak.upgrade().filter(|_| !mods.intersects(COMMAND)) else {
                return glib::Propagation::Proceed;
            };
            if matches!(key, gdk::Key::space | gdk::Key::KP_Space) {
                chosen(this.focused.get());
            } else if let Some(to) = this.moved(key) {
                this.focus(to);
            } else {
                return glib::Propagation::Proceed;
            }
            glib::Propagation::Stop
        });
        self.area.add_controller(keys);
    }
}

/// Where a colour's focus rectangle begins.
fn place(i: usize) -> (i32, i32) {
    let (row, column) = ((i / COLUMNS) as i32, (i % COLUMNS) as i32);
    (column * CELL.0, row * CELL.1)
}

struct ColorDialog {
    basic: Rc<Swatches>,
    custom: Rc<Swatches>,
    picture: gtk::DrawingArea,
    bar: gtk::DrawingArea,
    solid: gtk::DrawingArea,
    /// Hue, saturation, luminance, red, green and blue.
    edits: [gtk::Entry; 6],
    hsl: Cell<Hsl>,
    rgb: Cell<Rgb>,
    /// Where the cross is in the picture, and the arrow beside the bar: where they were put, or
    /// else where the numbers are.
    cross: Cell<(i32, i32)>,
    arrow: Cell<i32>,
    /// Whether the edits are being filled in, not typed in.
    filling: Cell<bool>,
}

/// Whether it's open.
pub fn is_open() -> bool {
    OPEN.get()
}

/// Open it for `owner`, at a colour. `picked` gets the one picked.
pub fn open(owner: &gtk::Window, color: Rgb, picked: impl Fn(Rgb) + 'static) {
    let window = gtk::ApplicationWindow::builder()
        .title("Color")
        .resizable(false)
        .build();
    window.add_css_class("color-dialog");
    window.set_application(owner.application().as_ref());
    let keyboard = message_box::by_keyboard();
    dialogs::keep_access_keys(&window, keyboard);
    dialogs::keep_focus(&window, keyboard);
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(447, 299);
    let put = |widget: &gtk::Widget, x: i32, y: i32| fixed.put(widget, x.into(), y.into());
    let button = |text: &str, x: i32, y: i32, width: i32| {
        let button = gtk::Button::with_mnemonic(text);
        button.set_size_request(width, 23);
        put(button.upcast_ref(), x, y);
        button
    };
    let label = |text: &str, (x, y): (i32, i32), width: i32, of: Option<&gtk::Widget>| {
        let label = gtk::Label::with_mnemonic(text);
        label.set_mnemonic_widget(of);
        if width > 0 {
            label.set_width_request(width);
            label.set_xalign(1.0);
        }
        put(label.upcast_ref(), x, y);
    };
    let area = |(x, y): (i32, i32), (width, height): (i32, i32)| {
        let area = gtk::DrawingArea::builder()
            .content_width(width)
            .content_height(height)
            .build();
        put(area.upcast_ref(), x, y);
        area
    };

    let basic = Swatches::new(BASIC.to_vec());
    label("_Basic colors:", (6, 7), 0, Some(basic.area.upcast_ref()));
    put(basic.area.upcast_ref(), 6, 23);
    let custom = Swatches::new(kept());
    let of = custom.area.upcast_ref();
    label("_Custom colors:", (6, 172), 0, Some(of));
    put(of, 6, 189);
    button("_Define Custom Colors >>", 6, 244, 210).set_sensitive(false);
    let ok = button("OK", 6, 270, 66);
    let cancel = button("Cancel", 78, 270, 66);
    let picture = area((228, 7), (PICTURE.0 + 2, PICTURE.1 + 2));
    let bar = area((420, 7 - ABOVE), (24, PICTURE.1 + 2 + 2 * ABOVE));
    let solid = area((228, 202), (60, 42));
    label("Color", (228, 245), 30, None);
    label("|S_olid", (258, 245), 0, None);
    let edits = [
        ("Hu_e:", 291, 205, 30),
        ("_Sat:", 291, 228, 30),
        ("_Lum:", 291, 250, 30),
        ("_Red:", 365, 205, 36),
        ("_Green:", 365, 228, 36),
        ("Bl_ue:", 365, 250, 36),
    ]
    .map(|(text, x, y, width)| {
        let entry = gtk::Entry::builder()
            .max_length(3)
            .width_chars(1)
            .max_width_chars(3)
            .activates_default(true)
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        entry.set_size_request(27, 20);
        label(text, (x, y), width, Some(entry.upcast_ref()));
        // Each is 3px above its label, but the middle ones 4.
        let up = if y == 228 { 4 } else { 3 };
        put(entry.upcast_ref(), x + width + 3, y - up);
        entry
    });
    let add = button("_Add to Custom Colors", 228, 270, 213);

    let own = number(color);
    let of = |swatches: &Swatches| swatches.colors.borrow().iter().position(|c| *c == own);
    match (of(&basic), of(&custom)) {
        (None, Some(i)) => {
            custom.focused.set(i);
            custom.chosen.set(Some(i));
        }
        (i, _) => {
            basic.focused.set(i.unwrap_or(0));
            basic.chosen.set(Some(i.unwrap_or(0)));
        }
    }

    let dialog = Rc::new(ColorDialog {
        basic,
        custom,
        picture,
        bar,
        solid,
        edits,
        hsl: Cell::default(),
        rgb: Cell::default(),
        cross: Cell::default(),
        arrow: Cell::default(),
        filling: Cell::new(false),
    });
    dialog.set_rgb(color);
    dialog.connect();

    let weak = Rc::downgrade(&dialog);
    add.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.add();
        }
    });
    // At once: GTK would take 250 ms, and not the key again meanwhile.
    add.connect_mnemonic_activate(|add, _| {
        add.emit_clicked();
        glib::Propagation::Stop
    });
    let weak = Rc::downgrade(&dialog);
    ok.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let (Some(dialog), Some(window)) = (weak.upgrade(), window.upgrade()) {
                picked(dialog.rgb.get());
                window.close();
            }
        }
    });
    let weak = window.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
    dialogs::close_on_escape(&window);
    let [h, s, l, red, green, blue] = dialog.edits.each_ref().map(|edit| edit.upcast_ref());
    tab_goes(
        &window,
        &[
            dialog.basic.area.upcast_ref(),
            dialog.custom.area.upcast_ref(),
            ok.upcast_ref(),
            cancel.upcast_ref(),
            h,
            s,
            l,
            red,
            green,
            blue,
            add.upcast_ref(),
        ],
    );
    window.connect_unmap({
        let owner = owner.downgrade();
        move |_| {
            OPEN.set(false);
            if let Some(owner) = owner.upgrade() {
                default_looks(&owner, true);
                message_box::give_keyboard(&owner);
            }
        }
    });

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    dialogs::default_follows_focus(&window, &ok);
    dialog.basic.area.grab_focus();
    // The window holds it, until it closes.
    window.connect_close_request({
        let dialog = Cell::new(Some(dialog));
        move |_| {
            dialog.take();
            glib::Propagation::Proceed
        }
    });
    message_box::over(window.upcast_ref(), owner);
    window.present();
    OPEN.set(true);
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-color");
    }
}

impl ColorDialog {
    fn set_rgb(&self, rgb: Rgb) {
        self.show(to_hsl(rgb), rgb, None);
    }

    /// Show a colour in all of it but the edit typed in.
    fn show(&self, hsl: Hsl, rgb: Rgb, but: Option<usize>) {
        self.hsl.set(hsl);
        self.rgb.set(rgb);
        let [hue, saturation, luminance] = hsl;
        let bottom = PICTURE.1 - 1;
        // XP's furthest hue is a pixel outside.
        self.cross
            .set((hue * PICTURE.0 / 239, (240 - saturation) * bottom / 240));
        self.arrow.set((240 - luminance) * bottom / 240);
        self.fill_in(but);
        self.redraw();
    }

    fn redraw(&self) {
        for area in [&self.picture, &self.bar, &self.solid] {
            area.queue_draw();
        }
    }

    fn numbers(&self) -> [i32; 6] {
        let ([h, s, l], [r, g, b]) = (self.hsl.get(), self.rgb.get().map(i32::from));
        [h, s, l, r, g, b]
    }

    fn fill_in(&self, but: Option<usize>) {
        self.filling.set(true);
        for (i, number) in self.numbers().into_iter().enumerate() {
            let text = number.to_string();
            if but != Some(i) && self.edits[i].text() != text {
                self.edits[i].set_text(&text);
            }
        }
        self.filling.set(false);
    }

    /// A number was typed.
    fn typed(self: &Rc<Self>, i: usize) {
        if self.filling.get() {
            return;
        }
        let text = self.edits[i].text();
        let mut numbers = self.numbers();
        if text.contains(|c: char| !c.is_ascii_digit()) {
            self.write(i, numbers[i], true);
            return;
        }
        let Ok(typed) = text.parse::<i32>() else {
            return;
        };
        let number = typed.min(MOST[i]);
        if number != typed {
            self.write(i, number, false);
        }
        numbers[i] = number;
        let [h, s, l, r, g, b] = numbers;
        if i < 3 {
            self.show([h, s, l], to_rgb([h, s, l]), Some(i));
        } else {
            let rgb = [r, g, b].map(|part| part as u8);
            self.show(to_hsl(rgb), rgb, Some(i));
        }
    }

    /// Put something else in the edit being typed in, once GTK is done with that.
    fn write(self: &Rc<Self>, i: usize, number: i32, selected: bool) {
        let this = self.clone();
        glib::idle_add_local_once(move || {
            this.filling.set(true);
            this.edits[i].set_text(&number.to_string());
            this.filling.set(false);
            if selected {
                this.edits[i].select_region(0, -1);
            }
        });
    }

    /// A colour was chosen in one of the two, `from`.
    fn choose(&self, from: &Swatches, other: &Swatches, i: usize) {
        from.chosen.set(Some(i));
        other.chosen.set(None);
        from.area.queue_draw();
        other.area.queue_draw();
        let color = from.colors.borrow()[i];
        self.set_rgb(parts(color));
    }

    fn add(&self) {
        let at = self.custom.focused.get();
        let mut colors = self.custom.colors.borrow_mut();
        colors[at] = number(self.rgb.get());
        keep(&colors);
        // Down, then to the next column's top.
        let next = if at < COLUMNS {
            at + COLUMNS
        } else {
            (at - COLUMNS + 1) % COLUMNS
        };
        self.custom.focus(next);
    }

    /// Point at a hue and saturation.
    fn point(&self, x: f64, y: f64) {
        let (right, bottom) = (PICTURE.0 - 1, PICTURE.1 - 1);
        let (x, y) = (
            (x as i32 - 1).clamp(0, right),
            (y as i32 - 1).clamp(0, bottom),
        );
        let [_, _, luminance] = self.hsl.get();
        let arrow = self.arrow.get();
        let hsl = [x * 239 / right, 240 - y * 240 / bottom, luminance];
        self.show(hsl, to_rgb(hsl), None);
        self.cross.set((x, y));
        self.arrow.set(arrow);
    }

    /// Point at a luminance.
    fn light(&self, y: f64) {
        let bottom = PICTURE.1 - 1;
        let y = (y as i32 - ABOVE - 1).clamp(0, bottom);
        let [hue, saturation, _] = self.hsl.get();
        let cross = self.cross.get();
        let hsl = [hue, saturation, 240 - y * 240 / bottom];
        self.show(hsl, to_rgb(hsl), None);
        self.cross.set(cross);
        self.arrow.set(y);
    }

    fn connect(self: &Rc<Self>) {
        let (weak, own) = (Rc::downgrade(self), self.clone());
        own.basic.connect({
            let weak = weak.clone();
            move |i| {
                if let Some(this) = weak.upgrade() {
                    this.choose(&this.basic, &this.custom, i);
                }
            }
        });
        own.custom.connect({
            let weak = weak.clone();
            move |i| {
                if let Some(this) = weak.upgrade() {
                    this.choose(&this.custom, &this.basic, i);
                }
            }
        });
        for (i, edit) in self.edits.iter().enumerate() {
            edit.connect_changed({
                let weak = weak.clone();
                move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.typed(i);
                    }
                }
            });
            let focus = gtk::EventControllerFocus::new();
            focus.connect_leave({
                let weak = weak.clone();
                move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.fill_in(None);
                    }
                }
            });
            edit.add_controller(focus);
        }

        let inside = |x: f64, y: f64, width: i32| {
            (1..=width).contains(&(x as i32)) && (1..=PICTURE.1).contains(&(y as i32))
        };
        follow(&self.picture, move |x, y| inside(x, y, PICTURE.0), {
            let weak = weak.clone();
            move |x, y| {
                if let Some(this) = weak.upgrade() {
                    this.point(x, y);
                }
            }
        });
        follow(
            &self.bar,
            move |x, y| inside(x, y - f64::from(ABOVE), BAR_PRESS),
            {
                let weak = weak.clone();
                move |_, y| {
                    if let Some(this) = weak.upgrade() {
                        this.light(y);
                    }
                }
            },
        );

        let drawn = surface(PICTURE, |x, y| {
            to_rgb([
                4 * step(x, HUES, PICTURE.0),
                240 - 8 * step(y, SATURATIONS, PICTURE.1),
                120,
            ])
        });
        self.picture.set_draw_func({
            let weak = weak.clone();
            move |_, cr, _, _| {
                let drawn = drawn.as_ref().map_err(|e| *e);
                if let Some(this) = weak.upgrade()
                    && let Err(e) = drawn.and_then(|drawn| this.draw_picture(cr, drawn))
                {
                    log!("cannot draw the colours: {e}");
                }
            }
        });
        self.bar.set_draw_func({
            let weak = weak.clone();
            move |_, cr, _, _| {
                if let Some(this) = weak.upgrade() {
                    this.draw_bar(cr);
                }
            }
        });
        self.solid.set_draw_func(move |_, cr, _, _| {
            if let Some(this) = weak.upgrade() {
                edge(cr, (0, 0, 60, 42), SHADOW, WHITE);
                fill(cr, number(this.rgb.get()), (1, 1, 58, 40));
            }
        });
    }

    fn draw_picture(
        &self,
        cr: &cairo::Context,
        drawn: &cairo::ImageSurface,
    ) -> Result<(), cairo::Error> {
        let (w, h) = PICTURE;
        edge(cr, (0, 0, w + 2, h + 2), SHADOW, WHITE);
        cr.rectangle(1.0, 1.0, w.into(), h.into());
        cr.clip();
        cr.set_source_surface(drawn, 1.0, 1.0)?;
        cr.paint()?;
        let (x, y) = self.cross.get();
        let (x, y) = (x + 1, y + 1);
        for off in [-9, 5] {
            // XP's left arm doesn't reach the first column.
            let from = (x + off).max(2);
            fill(cr, 0, (from, y - 1, (x + off + 5 - from).max(0), 3));
            fill(cr, 0, (x - 1, y + off, 3, 5));
        }
        Ok(())
    }

    fn draw_bar(&self, cr: &cairo::Context) {
        let [hue, saturation, _] = self.hsl.get();
        fill(cr, FACE, (0, 0, 24, PICTURE.1 + 2 + 2 * ABOVE));
        edge(cr, (0, ABOVE, BAR + 2, PICTURE.1 + 2), SHADOW, WHITE);
        for y in 0..PICTURE.1 {
            let color = number(to_rgb([hue, saturation, bar_luminance(y)]));
            fill(cr, color, (1, ABOVE + 1 + y, BAR, 1));
        }
        let tip = ABOVE + 1 + self.arrow.get();
        for i in 0..8 {
            fill(cr, 0, (ARROW_X + i, tip - i, 1, 2 * i + 1));
        }
    }
}

/// Have Tab go through these in this order, where GTK's goes by where they are.
fn tab_goes(window: &gtk::ApplicationWindow, stops: &[&gtk::Widget]) {
    let stops: Vec<_> = stops.iter().map(|stop| stop.downgrade()).collect();
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        let by = match key {
            gdk::Key::Tab => 1,
            gdk::Key::ISO_Left_Tab => stops.len() - 1,
            _ => return glib::Propagation::Proceed,
        };
        let stops: Vec<_> = stops.iter().filter_map(glib::WeakRef::upgrade).collect();
        // An edit's focus is its text's, in it.
        let at = stops
            .iter()
            .position(|stop| stop.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN));
        if let (Some(window), Some(at)) = (weak.upgrade(), at) {
            stops[(at + by) % stops.len()].grab_focus();
            gtk::prelude::GtkWindowExt::set_focus_visible(&window, true);
        }
        glib::Propagation::Stop
    });
    window.add_controller(keys);
}

/// Have `moved` told where the pointer is, from a press in the area that `begins` takes until it's
/// let go, wherever that is.
fn follow(
    area: &gtk::DrawingArea,
    begins: impl Fn(f64, f64) -> bool + 'static,
    moved: impl Fn(f64, f64) + Clone + 'static,
) {
    let drag = gtk::GestureDrag::new();
    drag.connect_drag_begin({
        let moved = moved.clone();
        move |drag, x, y| {
            if begins(x, y) {
                moved(x, y);
            } else {
                drag.set_state(gtk::EventSequenceState::Denied);
            }
        }
    });
    drag.connect_drag_update(move |drag, across, down| {
        if let Some((x, y)) = drag.start_point() {
            moved(x + across, y + down);
        }
    });
    area.add_controller(drag);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers XP's gave, scene `color-dialog`.
    #[test]
    fn reckons_as_xp() {
        for (hsl, rgb) in [
            ([139, 240, 72], [0, 78, 152]),
            ([40, 240, 120], [255, 255, 0]),
            ([60, 240, 120], [128, 255, 0]),
            ([160, 0, 240], [255, 255, 255]),
            ([183, 237, 67], [82, 1, 141]),
            ([20, 240, 120], [255, 128, 0]),
        ] {
            assert_eq!(to_hsl(rgb), hsl);
        }
        for (hsl, rgb) in [
            ([54, 105, 105], [126, 160, 63]),
            ([133, 64, 221], [230, 237, 240]),
            ([133, 64, 105], [82, 122, 141]),
            ([239, 0, 195], [207, 207, 207]),
        ] {
            assert_eq!(to_rgb(hsl), rgb);
        }
    }

    #[test]
    fn steps_as_xp() {
        let starts = |of: &dyn Fn(i32) -> i32, size: i32| -> Vec<i32> {
            (1..size).filter(|y| of(*y) != of(y - 1)).collect()
        };
        let hues = starts(&|x| step(x, HUES, PICTURE.0), PICTURE.0);
        assert_eq!(hues[..6], [2, 5, 8, 11, 14, 17]);
        assert_eq!(hues.len(), 59);
        let saturations = starts(&|y| step(y, SATURATIONS, PICTURE.1), PICTURE.1);
        assert_eq!(saturations[..6], [6, 12, 18, 24, 31, 37]);
        let bar = [
            4, 10, 16, 22, 28, 35, 41, 47, 53, 60, 66, 72, 78, 85, 91, 97, 103, 109, 116, 122, 128,
            134, 141, 147, 153, 159, 166, 172, 178, 183,
        ];
        assert_eq!(starts(&bar_luminance, PICTURE.1), bar);
    }
}
