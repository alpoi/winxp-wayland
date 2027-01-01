//! One desktop icon as XP's desktop list view draws it (comctl32 6, large icons): its 32x32
//! icon, the label below it with a soft drop shadow, and their selected look. Measured with
//! `dev/vm/xp.sh probe items` on the desktop's SysListView32 and from XP's screenshots over
//! Bliss, which XP draws unscaled, so a pixel's shadow comes straight out of it.

use gtk::cairo;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::pango;

/// The grid: LVM_GETITEMSPACING. Icons fill each column from the top, then the next.
pub const CELL_WIDTH: i32 = 80;
pub const CELL_HEIGHT: i32 = 81;
pub const ICON_SIZE: i32 = 32;
/// The icon's place in its cell, centred.
pub const ICON_X: i32 = (CELL_WIDTH - ICON_SIZE) / 2;
pub const ICON_Y: i32 = 2;
/// Where clicks hit the icon: 8px either side of it, down to the label.
const HIT_X: i32 = ICON_X - 8;
const HIT_WIDTH: i32 = ICON_SIZE + 16;
/// What a rubber band must touch to select the icon: 4px either side of it, from 13px down the
/// cell to 40px; never the label. Measured by dragging bands up to each edge.
const MARQUEE_X: i32 = ICON_X - 4;
const MARQUEE_WIDTH: i32 = ICON_SIZE + 8;
const MARQUEE_TOP: i32 = 13;
const MARQUEE_BOTTOM: i32 = 40;
const LABEL_Y: i32 = 38;
/// DrawText wraps labels at this width, and cuts what's wider with "...".
const WRAP: i32 = 75;
/// The label's rectangle is its text's with 2px either side and 2px below.
const PAD_X: i32 = 2;
const PAD_BOTTOM: i32 = 2;
/// An unselected label shows two lines at most.
const LINES: usize = 2;
/// The rename box (an Edit over the label): the list view sizes it to its text wrapped at this
/// width, a too-wide word broken, with 1px of border and 5px of margin either side and 1px of
/// each above and below the lines. Measured with `xp.sh probe at` on the Edit.
const EDIT_WRAP: i32 = 71;
const EDIT_PAD_X: i32 = 6;
const EDIT_PAD_Y: i32 = 2;
const EDIT_MIN_WIDTH: i32 = 30;
const CUT_ALPHA: f64 = 0.5;
/// COLOR_HIGHLIGHT: a selected label's background, half of a selected icon's colour.
const HIGHLIGHT: [u8; 3] = [0x31, 0x6a, 0xc5];

/// The shadow: black, its alpha set by how many text pixels lie in the 4x5 box that reaches
/// 2px left and 3px up of it and 1px right and down. XP's levels for 0 to 11 pixels, about 16
/// a pixel; past those, that line (none of Tahoma 8pt's glyphs reaches 12).
const SHADOW: [u8; 21] = [
    0, 14, 30, 46, 62, 77, 94, 109, 126, 141, 157, 173, 189, 205, 220, 236, 252, 255, 255, 255, 255,
];
const SHADOW_LEFT: usize = 2;
const SHADOW_UP: usize = 3;

/// An icon's label, broken into lines as XP's desktop shows it.
pub struct Label {
    lines: Vec<(String, i32)>,
    /// The widest line's width, before it's cut.
    width: i32,
    line_height: i32,
}

impl Label {
    /// The label of an unselected icon (`full` false), at most two lines, the last ending in
    /// "..." when more text follows, a word too wide for a line cut with "..."; or of a
    /// selected one, all of it, a word too wide broken where the line ends.
    pub fn new(layout: &pango::Layout, text: &str, full: bool) -> Self {
        Self::wrapped(layout, text, full, WRAP)
    }

    /// The same, in lines `wrap` wide.
    pub fn wrapped(layout: &pango::Layout, text: &str, full: bool, wrap: i32) -> Self {
        let width_of = |s: &str| {
            layout.set_text(s);
            layout.pixel_size().0
        };
        let mut lines: Vec<String> = Vec::new();
        // What the lines take, by DrawText's DT_CALCRECT: before any is cut, which then has only
        // that much room.
        let mut width = 0;
        let mut rest = text;
        while !rest.is_empty() {
            let end = line_end(rest, &width_of, wrap, full);
            let line = rest[..end].trim_end_matches(' ');
            width = width.max(width_of(line).min(wrap));
            if !full && lines.len() == LINES - 1 && end < rest.len() {
                lines.push(crate::truncated::with_dots(layout, &rest[..end], width));
                break;
            }
            lines.push(if width_of(line) > wrap {
                crate::truncated::with_dots(layout, line, wrap)
            } else {
                line.to_owned()
            });
            rest = &rest[end..];
        }
        layout.set_text("Ag");
        let line_height = layout.pixel_size().1;
        let lines: Vec<(String, i32)> = lines
            .into_iter()
            .map(|l| {
                let w = width_of(&l);
                (l, w)
            })
            .collect();
        Label {
            lines,
            width,
            line_height,
        }
    }

    /// The label's rectangle, the highlight a lit one is drawn on.
    pub fn size(&self) -> (i32, i32) {
        let lines = self.lines.len() as i32;
        (
            self.width + 2 * PAD_X,
            self.line_height * lines + PAD_BOTTOM,
        )
    }

    /// Its lines, and how wide each is.
    pub fn lines(&self) -> &[(String, i32)] {
        &self.lines
    }

    /// Draw the text in that rectangle from `x`,`y`, each line centred in the widest, as
    /// DrawText's DT_CENTER puts it.
    pub fn draw(&self, cr: &cairo::Context, layout: &pango::Layout, x: i32, y: i32) {
        for (i, (line, width)) in self.lines.iter().enumerate() {
            let x = x + PAD_X + (self.width - width) / 2;
            let y = y + self.line_height * i as i32;
            layout.set_text(line);
            cr.move_to(x.into(), y.into());
            pangocairo::functions::show_layout(cr, layout);
        }
    }
}

/// The rename box's text wrapped as the list view sizes the box: how many lines, and the widest,
/// without the spaces it wraps after. Spaces that end the text count; when they don't fit, they
/// go on a line of their own.
fn edit_text_size(layout: &pango::Layout, text: &str) -> (i32, i32) {
    let width_of = |s: &str| {
        layout.set_text(s);
        layout.pixel_size().0
    };
    let (mut lines, mut widest) = (0, 0);
    let mut rest = text;
    while !rest.is_empty() {
        let end = line_end(rest, &width_of, EDIT_WRAP, true);
        let line = rest[..end].trim_end_matches(' ');
        lines += 1;
        if end == rest.len() && width_of(rest) <= EDIT_WRAP {
            widest = widest.max(width_of(rest));
        } else {
            widest = widest.max(width_of(line));
            lines += i32::from(end == rest.len() && line.len() < end);
        }
        rest = &rest[end..];
    }
    (lines.max(1), widest)
}

/// Where XP keeps the rename box's middle as it widens it: half its width in, rounded up.
fn middle(width: i32) -> i32 {
    (width + 1) / 2
}

/// Where DrawText's DT_WORDBREAK ends the line that starts `text`, `wrap` wide: after the most
/// words that fit (spaces after them included), or after the first word, too wide, when
/// `break_words` is false, or after as much of it as fits (one character at least) when it's
/// true.
fn line_end(text: &str, width_of: &impl Fn(&str) -> i32, wrap: i32, break_words: bool) -> usize {
    let mut end = 0;
    let mut chars = text.char_indices().peekable();
    // Each word, then the spaces after it.
    while chars.peek().is_some() {
        let word_end = loop {
            match chars.peek() {
                Some(&(i, ' ')) => break i,
                Some(_) => {
                    chars.next();
                }
                None => break text.len(),
            }
        };
        if width_of(&text[..word_end]) > wrap {
            if end > 0 {
                return end;
            }
            if !break_words {
                return next_word(text, word_end);
            }
            return text[..word_end]
                .char_indices()
                .map(|(i, _)| i)
                .skip(1)
                .take_while(|&i| width_of(&text[..i]) <= wrap)
                .last()
                .unwrap_or_else(|| text.chars().next().map_or(0, char::len_utf8));
        }
        end = next_word(text, word_end);
        while chars.next_if(|&(i, _)| i < end).is_some() {}
    }
    end
}

/// Past the spaces from `i`.
fn next_word(text: &str, i: usize) -> usize {
    text[i..].find(|c| c != ' ').map_or(text.len(), |n| i + n)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    /// The icon tinted with the highlight.
    pub tinted: bool,
    /// The label on the highlight, without shadow.
    pub lit: bool,
    /// The whole label, as the focused icon shows it.
    pub full: bool,
    /// The icon at half opacity, untinted, as XP shows a cut file's (LVIS_CUT).
    pub cut: bool,
    /// The icon in a drag image, whose opacity is the caller's.
    pub dragged: bool,
    /// What's behind the label.
    pub ground: Ground,
}

/// What a label not selected is on, which decides its colour.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Ground {
    /// A picture: white, with a shadow.
    #[default]
    Picture,
    /// A dark colour: white, without one.
    Dark,
    /// A light colour, or a window's list: black, without one.
    Light,
}

impl Ground {
    /// A plain colour. XP's desktop goes by this sum, as seen with each of Display Properties'
    /// twenty colours.
    pub fn of([r, g, b]: [u8; 3]) -> Self {
        if 2 * u32::from(r) + 5 * u32::from(g) + u32::from(b) > 1024 {
            Self::Light
        } else {
            Self::Dark
        }
    }
}

impl Look {
    pub const NORMAL: Look = Look {
        tinted: false,
        lit: false,
        full: false,
        cut: false,
        dragged: false,
        ground: Ground::Picture,
    };
    /// A selected icon; only the focused one shows its whole label.
    pub const SELECTED: Look = Look {
        tinted: true,
        lit: true,
        full: true,
        cut: false,
        dragged: false,
        ground: Ground::Picture,
    };
    /// The icon a drag would drop into (LVIS_DROPHILITED): lit, its label as unselected.
    pub const DROP_TARGET: Look = Look {
        tinted: true,
        lit: true,
        full: false,
        cut: false,
        dragged: false,
        ground: Ground::Picture,
    };
    /// XP's drag image, before its opacity: the label as selected, the icon not; only the
    /// focused icon's label whole.
    pub const DRAGGED: Look = Look {
        tinted: false,
        lit: true,
        full: true,
        cut: false,
        dragged: true,
        ground: Ground::Picture,
    };
}

/// An icon at its place, with the rectangles XP gives it (LVM_GETITEMRECT).
pub struct Placed {
    /// Its top-left corner, its cell's with Align to Grid on.
    pub x: i32,
    pub y: i32,
    pub label: Label,
    /// The selected look's label: the whole text.
    pub full: Label,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    /// The rectangle between two points, as XP's rubber band spans them: from the smaller
    /// coordinate up to the larger, which it leaves out.
    pub fn spanning((x0, y0): (i32, i32), (x1, y1): (i32, i32)) -> Self {
        Rect {
            x: x0.min(x1),
            y: y0.min(y1),
            width: (x1 - x0).abs(),
            height: (y1 - y0).abs(),
        }
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x)
            && y >= f64::from(self.y)
            && x < f64::from(self.x + self.width)
            && y < f64::from(self.y + self.height)
    }
}

impl Placed {
    /// Where its menu opens from the keyboard: the middle of the list view's icon rect
    /// (`LVIR_ICON`, the cell's width by the space above the label), as XP's.
    pub fn menu_point(&self) -> (i32, i32) {
        (self.x + CELL_WIDTH / 2, self.y + (LABEL_Y - 2) / 2)
    }

    /// The item's bounds, `LVIR_BOUNDS`: the cell's width, down to the label's bottom.
    pub fn bounds(&self, full: bool) -> Rect {
        let label = self.label_rect(full);
        Rect {
            x: self.x,
            y: self.y,
            width: CELL_WIDTH,
            height: label.y + label.height - self.y,
        }
    }

    pub fn icon_rect(&self) -> Rect {
        Rect {
            x: self.x + ICON_X,
            y: self.y + ICON_Y,
            width: ICON_SIZE,
            height: ICON_SIZE,
        }
    }

    /// The label's rectangle, the highlight a lit one is drawn on: the whole label's, or the
    /// unselected one's.
    pub fn label_rect(&self, full: bool) -> Rect {
        let label = if full { &self.full } else { &self.label };
        let (width, height) = label.size();
        Rect {
            x: self.x + CELL_WIDTH / 2 - label.width / 2 - PAD_X,
            y: self.y + LABEL_Y,
            width,
            height,
        }
    }

    /// The rename box for `text` as XP's list view opens it: its text 1px right of the label's,
    /// its top 1px above the label's, at least `EDIT_MIN_WIDTH` wide (widened about its `middle`).
    pub fn edit_rect(&self, layout: &pango::Layout, text: &str) -> Rect {
        let (lines, widest) = edit_text_size(layout, text);
        let width = widest + 2 * EDIT_PAD_X;
        let x = self.x + CELL_WIDTH / 2 - widest / 2 - EDIT_PAD_X + 1;
        let wide = width.max(EDIT_MIN_WIDTH);
        Rect {
            x: x + middle(width) - middle(wide),
            y: self.y + LABEL_Y - 1,
            width: wide,
            height: lines * self.label.line_height + 2 * EDIT_PAD_Y,
        }
    }

    /// The rename box that opened as `opened` once its text is `text`: XP's list view fits it to
    /// the text as it's typed, keeping it about the middle it opened with.
    pub fn typed_edit_rect(&self, layout: &pango::Layout, text: &str, opened: Rect) -> Rect {
        let (lines, widest) = edit_text_size(layout, text);
        let width = (widest + 2 * EDIT_PAD_X).max(EDIT_MIN_WIDTH);
        Rect {
            x: opened.x + (opened.width - width) / 2,
            y: opened.y,
            width,
            height: lines * self.label.line_height + 2 * EDIT_PAD_Y,
        }
    }

    /// What a rubber band selects the icon by touching.
    pub fn marquee_rect(&self) -> Rect {
        Rect {
            x: self.x + MARQUEE_X,
            y: self.y + MARQUEE_TOP,
            width: MARQUEE_WIDTH,
            height: MARQUEE_BOTTOM - MARQUEE_TOP,
        }
    }

    pub fn hit(&self, x: f64, y: f64, selected: bool) -> bool {
        let icon = Rect {
            x: self.x + HIT_X,
            y: self.y,
            width: HIT_WIDTH,
            height: LABEL_Y,
        };
        icon.contains(x, y) || self.label_rect(selected).contains(x, y)
    }

    /// Draw the icon, with a shortcut's arrow over it (which XP never tints or
    /// fades), and the label.
    pub fn draw(
        &self,
        cr: &cairo::Context,
        layout: &pango::Layout,
        (icon, arrow): (Option<&Pixbuf>, Option<&Pixbuf>),
        look: Look,
    ) -> Result<(), cairo::Error> {
        let r = self.icon_rect();
        for (pixbuf, look) in [(icon, look), (arrow, Look::NORMAL)] {
            let Some(pixbuf) = pixbuf else {
                continue;
            };
            cr.set_source_surface(icon_surface(pixbuf, look)?, r.x.into(), r.y.into())?;
            cr.paint_with_alpha(if look.cut { CUT_ALPHA } else { 1.0 })?;
        }
        let rect = self.label_rect(look.full);
        let label = if look.full { &self.full } else { &self.label };
        if look.lit {
            let [r, g, b] = HIGHLIGHT.map(|c| f64::from(c) / 255.0);
            cr.set_source_rgb(r, g, b);
            cr.rectangle(
                rect.x.into(),
                rect.y.into(),
                rect.width.into(),
                rect.height.into(),
            );
            cr.fill()?;
        }
        // The text in a surface of its own, with room for its shadow around it.
        let margin = 4;
        let mut text = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            rect.width + 2 * margin,
            rect.height + 2 * margin,
        )?;
        {
            let tc = cairo::Context::new(&text)?;
            let black = look.ground == Ground::Light && !look.lit;
            let white = if black { 0.0 } else { 1.0 };
            tc.set_source_rgb(white, white, white);
            label.draw(&tc, layout, margin, margin);
        }
        if !look.lit && look.ground == Ground::Picture {
            add_shadow(&mut text)?;
        }
        cr.set_source_surface(&text, (rect.x - margin).into(), (rect.y - margin).into())?;
        cr.paint()
    }
}

/// XP's insert mark, where icons dragged with Auto Arrange on would go, at the top of the cell
/// at `x`,`y`: a white line 2px high across the cell, from rows `y` and `y`+1, ended by bars
/// 6px high and 2px wide, their outer column 2px past the line above and below.
pub fn insert_mark(cr: &cairo::Context, x: i32, y: i32) -> Result<(), cairo::Error> {
    let rect = |x: i32, y: i32, w: i32, h: i32| {
        cr.rectangle(x.into(), y.into(), w.into(), h.into());
    };
    rect(x, y, CELL_WIDTH, 2);
    for (outer, inner) in [(x, x + 1), (x + CELL_WIDTH - 1, x + CELL_WIDTH - 2)] {
        rect(outer, y - 2, 1, 6);
        rect(inner, y - 1, 1, 4);
    }
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.fill()
}

/// Draw a rectangle's edge as XP's DrawFocusRect does, for the focused icon's label and the
/// rubber band: every other pixel inverted, those where x + y is odd in the context's user
/// space (the screen's, on the desktop).
pub fn focus_rect(cr: &cairo::Context, r: Rect) -> Result<(), cairo::Error> {
    if r.width <= 0 || r.height <= 0 {
        return Ok(());
    }
    let mut checker = cairo::ImageSurface::create(cairo::Format::ARgb32, 2, 2)?;
    {
        let stride = checker.stride() as usize;
        let mut data = checker.data().map_err(|_| cairo::Error::SurfaceFinished)?;
        for (x, y) in [(1, 0), (0, 1)] {
            data[y * stride + x * 4..][..4].copy_from_slice(&u32::MAX.to_ne_bytes());
        }
    }
    let pattern = cairo::SurfacePattern::create(&checker);
    pattern.set_extend(cairo::Extend::Repeat);
    pattern.set_filter(cairo::Filter::Nearest);
    cr.save()?;
    // White's difference with a pixel is its inverse; the checker's clear pixels change nothing.
    cr.set_source(&pattern)?;
    cr.set_operator(cairo::Operator::Difference);
    cr.set_fill_rule(cairo::FillRule::EvenOdd);
    cr.rectangle(r.x.into(), r.y.into(), r.width.into(), r.height.into());
    if r.width > 2 && r.height > 2 {
        cr.rectangle(
            (r.x + 1).into(),
            (r.y + 1).into(),
            (r.width - 2).into(),
            (r.height - 2).into(),
        );
    }
    cr.fill()?;
    cr.restore()
}

/// Put the shadow under the white text in `surface`.
fn add_shadow(surface: &mut cairo::ImageSurface) -> Result<(), cairo::Error> {
    let (width, height) = (surface.width() as usize, surface.height() as usize);
    let stride = surface.stride() as usize;
    let mut data = surface.data().map_err(|_| cairo::Error::SurfaceFinished)?;
    // ARGB32 is native-endian: alpha is the high byte.
    let alpha = |data: &[u8], x: usize, y: usize| {
        u32::from_ne_bytes(data[y * stride + x * 4..][..4].try_into().unwrap()) >> 24
    };
    let ink: Vec<bool> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| alpha(&data, x, y) >= 128)
        .collect();
    for y in 0..height {
        for x in 0..width {
            let mut n = 0;
            for sy in y.saturating_sub(SHADOW_UP)..=(y + 1).min(height - 1) {
                for sx in x.saturating_sub(SHADOW_LEFT)..=(x + 1).min(width - 1) {
                    n += usize::from(ink[sy * width + sx]);
                }
            }
            let shadow = u32::from(SHADOW[n]);
            if shadow == 0 {
                continue;
            }
            // The text over the shadow, both premultiplied: white text of alpha t over black
            // of alpha s.
            let pixel = &mut data[y * stride + x * 4..][..4];
            let p = u32::from_ne_bytes((&*pixel).try_into().unwrap());
            let t = p >> 24;
            let a = t + (shadow * (255 - t) + 127) / 255;
            pixel.copy_from_slice(&((a << 24) | (p & 0x00ff_ffff)).to_ne_bytes());
        }
    }
    Ok(())
}

/// The icon as a premultiplied surface. A selected icon is half the highlight colour where
/// it's more than half opaque (premultiplied: (colour × alpha + highlight) / 2, which can
/// outshine its alpha, as XP's does); elsewhere it's as drawn unselected. A cut icon and a drag
/// image's, never tinted, have their colour premultiplied twice, as XP's (their see-through edges
/// darker), to be drawn see-through.
pub fn icon_surface(pixbuf: &Pixbuf, look: Look) -> Result<cairo::ImageSurface, cairo::Error> {
    let selected = look.tinted && !look.cut;
    let (width, height) = (pixbuf.width(), pixbuf.height());
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
    let stride = surface.stride() as usize;
    let channels = pixbuf.n_channels() as usize;
    let src_stride = pixbuf.rowstride() as usize;
    let bytes = pixbuf.read_pixel_bytes();
    {
        let mut data = surface.data().map_err(|_| cairo::Error::SurfaceFinished)?;
        for y in 0..height as usize {
            for x in 0..width as usize {
                let s = &bytes[y * src_stride + x * channels..][..channels];
                let a = if channels == 4 { u32::from(s[3]) } else { 255 };
                let mut rgb = [0; 3];
                for (c, out) in rgb.iter_mut().enumerate() {
                    let premul = u32::from(s[c]) * a;
                    *out = if selected && a > 128 {
                        (premul + 255 * u32::from(HIGHLIGHT[c]) + 255) / 510
                    } else if look.cut || look.dragged {
                        (premul * a + 255 * 255 / 2) / (255 * 255)
                    } else {
                        (premul + 127) / 255
                    };
                }
                let pixel =
                    (a << 24) | (rgb[0].min(255) << 16) | (rgb[1].min(255) << 8) | rgb[2].min(255);
                data[y * stride + x * 4..][..4].copy_from_slice(&pixel.to_ne_bytes());
            }
        }
    }
    Ok(surface)
}
