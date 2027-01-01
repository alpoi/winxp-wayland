//! The Open dialog's Thumbnails, Tiles and Icons, as comctl32's list view lays them out and draws
//! them (`xp.sh probe items`, scenes `open-dialog-thumbnails*`, `open-dialog-tiles*` and
//! `open-dialog-icons*`). All run across, then down, and scroll by pixels.

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{cairo, gio, pango};

use crate::browse::{FACE, HIGHLIGHT, WHITE, set_color};
use crate::desktop::Listed;
use crate::desktop_icon::{Label, Look, Rect, focus_rect, icon_surface};
use crate::truncated::with_dots;
use crate::{file_types, message_box, thumbnails};

/// How the dialog shows files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// Their pictures are thumbnails.rs's.
    Thumbnails,
    Tiles,
    Icons,
    List,
    /// In details.rs.
    Details,
}

/// How a view puts items in rows. The first row's top is the scroll position's 0 but for `first`.
pub struct Grid {
    /// From one item to the next, across and down.
    pub pitch: (i32, i32),
    first: (i32, i32),
    /// An item's size; its height without its label, for icons.
    size: (i32, i32),
    /// How far it scrolls beyond the first row and the last.
    above: i32,
    below: i32,
    /// What a line of the scroll bar scrolls: half of LVM_GETITEMSPACING's.
    pub line: i32,
    pub icon: i32,
    /// Where the image is in an item, and its size: the icon's own, but for a thumbnail, which has
    /// its icon in the middle.
    image_at: (i32, i32),
    image: i32,
}

pub const THUMBNAILS: Grid = Grid {
    pitch: (125, 139),
    first: (1, 0),
    size: (124, 102),
    above: 3,
    below: 0,
    line: 69,
    icon: 48,
    image_at: (14, 2),
    image: thumbnails::SIZE,
};
pub const TILES: Grid = Grid {
    pitch: (218, 56),
    first: (3, 2),
    size: (214, 52),
    above: 4,
    below: 4,
    line: 45,
    icon: 48,
    image_at: (2, 2),
    image: 48,
};
pub const ICONS: Grid = Grid {
    pitch: (75, 75),
    first: (1, 0),
    size: (74, 38),
    above: 3,
    below: 2,
    line: 37,
    icon: 32,
    image_at: (21, 2),
    image: 32,
};

/// How much narrower than its column an icon's label wraps.
const ICON_WRAP: i32 = 5;
/// The frame around a selected thumbnail.
const FRAME: i32 = 3;
/// How far either side of an icon clicks hit it.
const ICON_AROUND: i32 = 8;
/// Where a tile's text is, how wide it can be, and how many lines show.
const TILE_LABEL_X: i32 = 54;
const TILE_WRAP: i32 = 158;
const TILE_LINES: usize = 3;
const LINE: i32 = 13;
const SPACE: i32 = 3;
/// How much wider than its text the box to edit a name is.
const TILE_EDIT: i32 = 20;
const ICON_EDIT: i32 = 12;
/// What a tile says under the name: COLOR_GRAYTEXT's.
const GREY: u32 = 0x80_80_80;

/// What an item's label is for.
#[derive(Clone, Copy)]
pub struct State {
    pub selected: bool,
    /// Whether the list has the focus.
    pub active: bool,
    pub focused: bool,
    /// Whether the focus shows.
    pub cue: bool,
    /// While its name's being edited, its label isn't there.
    pub editing: bool,
}

impl Grid {
    /// How a view puts items in rows, but List and Details.
    pub fn of(view: View) -> Option<&'static Grid> {
        match view {
            View::Thumbnails => Some(&THUMBNAILS),
            View::Tiles => Some(&TILES),
            View::Icons => Some(&ICONS),
            View::List | View::Details => None,
        }
    }

    pub fn columns(&self, width: i32) -> usize {
        (width / self.pitch.0).max(1) as usize
    }

    /// How many rows Page Up and Page Down go.
    fn page(&self, height: i32) -> usize {
        (height / self.pitch.1).max(1) as usize
    }

    pub fn width(&self) -> i32 {
        self.size.0
    }

    /// An item's corner, scrolled to 0.
    pub fn corner(&self, item: usize, columns: usize) -> (i32, i32) {
        (
            self.first.0 + (item % columns) as i32 * self.pitch.0,
            self.first.1 + (item / columns) as i32 * self.pitch.1,
        )
    }

    /// The item whose cell a point is in, scrolled to 0.
    pub fn cell(&self, x: i32, y: i32, columns: usize) -> Option<usize> {
        let column = usize::try_from((x - self.first.0).div_euclid(self.pitch.0)).ok()?;
        let row = usize::try_from((y - self.first.1).div_euclid(self.pitch.1)).ok()?;
        (column < columns).then_some(row * columns + column)
    }

    /// Where scrolling starts and ends, the last row being `height` high.
    pub fn extent(&self, items: usize, columns: usize, height: i32) -> (i32, i32) {
        let last = items.saturating_sub(1);
        let bottom = self.corner(last, columns).1 + height;
        (self.first.1 - self.above, bottom + self.below)
    }

    /// Where a key takes the focus from `at`, of `last + 1` items in a view `height` high.
    pub fn moved(&self, step: Step, at: usize, last: usize, columns: usize, height: i32) -> usize {
        let (row, column) = (at / columns, at % columns);
        let page = self.page(height);
        match step {
            Step::Up if row > 0 => at - columns,
            Step::Down if at + columns <= last => at + columns,
            Step::Left if column > 0 => at - 1,
            Step::Right if column + 1 < columns && at < last => at + 1,
            Step::PageUp => at - page.min(row) * columns,
            Step::PageDown => ((row + page).min(last / columns) * columns + column).min(last),
            _ => at,
        }
    }
}

/// Where a key goes. Home and End are the same in every view.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
}

/// An item's label in an item at 0,0.
pub struct Labelled {
    view: View,
    grid: &'static Grid,
    name: Label,
    /// What a tile says under it.
    more: Vec<(String, i32)>,
}

impl Labelled {
    /// `full` is for the focused item, whose whole name an icon shows.
    pub fn new(
        layout: &pango::Layout,
        view: View,
        name: &str,
        more: &[String],
        full: bool,
    ) -> Labelled {
        let grid = Grid::of(view).unwrap_or(&ICONS);
        if view != View::Tiles {
            return Labelled {
                view,
                grid,
                name: Label::wrapped(layout, name, full, grid.pitch.0 - ICON_WRAP),
                more: Vec::new(),
            };
        }
        let name = Label::wrapped(layout, name, false, TILE_WRAP);
        let room = TILE_LINES.saturating_sub(name.lines().len());
        let more = more.iter().take(room).map(|text| {
            layout.set_text(text);
            let width = layout.pixel_size().0;
            if width <= TILE_WRAP {
                return (text.clone(), width);
            }
            let text = with_dots(layout, text, TILE_WRAP);
            layout.set_text(&text);
            (text, layout.pixel_size().0)
        });
        let more = more.collect();
        Labelled {
            view,
            grid,
            name,
            more,
        }
    }

    /// The label's rectangle.
    pub fn rect(&self) -> Rect {
        let (width, height) = self.name.size();
        if self.view != View::Tiles {
            return Rect {
                x: self.grid.pitch.0 / 2 - width / 2,
                y: self.grid.size.1,
                width,
                height,
            };
        }
        let lines = self.name.lines().iter().chain(&self.more);
        let widest = lines.clone().map(|line| line.1).max().unwrap_or(0);
        // The space a line wraps after counts.
        let space = if self.name.lines().len() > 1 {
            SPACE
        } else {
            0
        };
        let height = lines.count() as i32 * LINE;
        Rect {
            x: TILE_LABEL_X,
            y: (TILES.size.1 - 2 - height) / 2,
            width: widest + space + 2,
            height,
        }
    }

    /// The item's height with it.
    pub fn height(&self) -> i32 {
        match self.view {
            View::Tiles => TILES.size.1,
            _ => self.grid.size.1 + self.name.size().1,
        }
    }

    /// Where the box to edit the name is and how wide, in the item: for a name whose text was
    /// `was` wide, and is `text` wide now. An icon's stays about the middle it opened with.
    pub fn edit(&self, was: i32, text: i32) -> (i32, i32, i32) {
        if self.view == View::Tiles {
            let top = (TILES.size.1 - 2 - LINE) / 2;
            return (TILE_LABEL_X - 2, top, text + TILE_EDIT);
        }
        let (was, width) = (was + ICON_EDIT, text + ICON_EDIT);
        let left = self.grid.pitch.0 / 2 - (was - ICON_EDIT) / 2 - ICON_EDIT / 2 + 1;
        (left + (was - width) / 2, self.grid.size.1 - 1, width)
    }

    /// Whether a click at a point hits the item.
    pub fn hit(&self, x: i32, y: i32) -> bool {
        let label = self.rect();
        let icon = if self.view == View::Tiles {
            return (0..label.x + label.width).contains(&x) && (0..TILES.size.1).contains(&y);
        } else {
            Rect {
                x: self.grid.image_at.0 - ICON_AROUND,
                y: 0,
                width: self.grid.image + 2 * ICON_AROUND,
                height: self.grid.size.1,
            }
        };
        [icon, label].iter().any(|r| r.contains(x.into(), y.into()))
    }

    /// Draw the item with its corner at `x`,`y`: its image, a shortcut's arrow over that, and its
    /// label.
    pub fn draw(
        &self,
        cr: &cairo::Context,
        layout: &pango::Layout,
        (image, arrow): (Option<&Pixbuf>, Option<&Pixbuf>),
        (x, y): (i32, i32),
        state: State,
    ) -> Result<(), cairo::Error> {
        let (left, top) = (x + self.grid.image_at.0, y + self.grid.image_at.1);
        if self.view == View::Thumbnails {
            draw_thumbnail(cr, image, arrow, (left, top), state)?;
        } else {
            let look = Look {
                tinted: state.selected && state.active,
                ..Look::NORMAL
            };
            for icon in image.iter().chain(&arrow) {
                cr.set_source_surface(icon_surface(icon, look)?, left.into(), top.into())?;
                cr.paint()?;
            }
        }
        if state.editing {
            return Ok(());
        }
        let rect = self.rect();
        let rect = Rect {
            x: rect.x + x,
            y: rect.y + y,
            ..rect
        };
        if state.selected {
            set_color(cr, if state.active { HIGHLIGHT } else { FACE });
            // A tile's focus rectangle goes around it.
            let around = if self.view == View::Tiles { 1 } else { 0 };
            cr.rectangle(
                (rect.x + around).into(),
                rect.y.into(),
                (rect.width - 2 * around).into(),
                rect.height.into(),
            );
            cr.fill()?;
        }
        let lit = state.selected && state.active;
        set_color(cr, if lit { WHITE } else { 0 });
        if self.view == View::Tiles {
            let names = self.name.lines();
            for (i, (line, _)) in names.iter().chain(&self.more).enumerate() {
                if i == names.len() && !lit {
                    set_color(cr, GREY);
                }
                layout.set_text(line);
                cr.move_to((rect.x + 1).into(), (rect.y + i as i32 * LINE).into());
                pangocairo::functions::show_layout(cr, layout);
            }
        } else {
            self.name.draw(cr, layout, rect.x, rect.y);
        }
        if state.active && state.focused && state.cue {
            // XP's dots go by the view's own pixels, in Icons from one further left.
            let over = if self.view == View::Tiles { 0 } else { 1 };
            cr.save()?;
            cr.translate((-over).into(), 0.0);
            let rect = Rect {
                x: rect.x + over,
                ..rect
            };
            focus_rect(cr, rect)?;
            cr.restore()?;
        }
        Ok(())
    }
}

/// Draw a thumbnail, or an icon, in the middle of its square, in a frame which a selected one has
/// around it; and in its corner a shortcut's arrow.
fn draw_thumbnail(
    cr: &cairo::Context,
    image: Option<&Pixbuf>,
    arrow: Option<&Pixbuf>,
    (x, y): (i32, i32),
    state: State,
) -> Result<(), cairo::Error> {
    let size = thumbnails::SIZE;
    let put = |image: &Pixbuf, x: i32, y: i32| {
        cr.set_source_surface(icon_surface(image, Look::NORMAL)?, x.into(), y.into())?;
        cr.paint()
    };
    if let Some(image) = image {
        let (left, top) = ((size - image.width()) / 2, (size - image.height()) / 2);
        put(image, x + left, y + top)?;
    }
    if let Some(arrow) = arrow {
        put(arrow, x, y + size - arrow.height())?;
    }
    let lit = state.selected && state.active;
    set_color(cr, if lit { HIGHLIGHT } else { FACE });
    // Around its square, or the square's outermost pixels.
    let (out, width) = if state.selected {
        (FRAME, FRAME)
    } else {
        (0, 1)
    };
    let (x, y, size) = (x - out, y - out, size + 2 * out);
    cr.set_fill_rule(cairo::FillRule::EvenOdd);
    for inset in [0, width] {
        let size = size - 2 * inset;
        cr.rectangle(
            (x + inset).into(),
            (y + inset).into(),
            size.into(),
            size.into(),
        );
    }
    cr.fill()
}

/// What a tile says of a file under its name: its type and size; a picture's dimensions and type;
/// of a sound, which XP gives its artist and album, and of folders and drives nothing. `recent`
/// says it's one of My Recent Documents, whose shortcuts XP has as files.
pub fn tile_lines(listed: &Listed, recent: bool) -> Vec<String> {
    if listed.folder {
        return Vec::new();
    }
    if listed.shortcut {
        let size = if recent { 1 } else { size(&listed.file) };
        return vec!["Shortcut".into(), size_text(size)];
    }
    let kind = file_types::kind(&listed.file);
    let name = file_types::type_name(&listed.file);
    if kind.starts_with("audio/") {
        return Vec::new();
    }
    if kind.starts_with("image/")
        && let Some((_, width, height)) = listed.file.path().and_then(Pixbuf::file_info)
    {
        return vec![format!("{width} x {height}"), name];
    }
    vec![name, size_text(size(&listed.file))]
}

/// A file's own size: of a link, not of what it leads to.
fn size(file: &gio::File) -> u64 {
    file.query_info(
        "standard::size",
        gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
        gio::Cancellable::NONE,
    )
    .map_or(0, |info| info.size().max(0) as u64)
}

/// A size in whole KB, rounded up, as shlwapi's StrFormatKBSize gives it.
pub fn size_text(bytes: u64) -> String {
    format!("{} KB", message_box::thousands(bytes.div_ceil(1024)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// XP's list, 446px wide, or 429px beside its scroll bar.
    #[test]
    fn grids_are_xps() {
        assert_eq!((TILES.columns(446), TILES.columns(429)), (2, 1));
        assert_eq!((ICONS.columns(446), ICONS.columns(429)), (5, 5));
        assert_eq!((THUMBNAILS.columns(446), THUMBNAILS.columns(429)), (3, 3));
        assert_eq!(THUMBNAILS.corner(15, 3), (1, 695));
        // 16 items scroll to 533.
        assert_eq!(THUMBNAILS.extent(16, 3, 117), (-3, 533 + 279));
        assert_eq!(TILES.corner(26, 1), (3, 1458));
        assert_eq!(ICONS.corner(26, 5), (76, 375));
        // 27 items scroll from -2 to 1235, or from -3 to 151, in a view 279px high.
        assert_eq!(TILES.extent(27, 1, 52), (-2, 1235 + 279));
        assert_eq!(ICONS.extent(27, 5, 53), (-3, 151 + 279));
        assert_eq!(ICONS.cell(76, 80, 5), Some(6));
        assert_eq!(ICONS.cell(376, 80, 5), None);
    }

    #[test]
    fn keys_go_as_in_xp() {
        let icons = |step, at| ICONS.moved(step, at, 26, 5, 279);
        for (step, at, to) in [
            (Step::Right, 3, 4),
            (Step::Right, 4, 4),
            (Step::Left, 5, 5),
            (Step::Down, 16, 21),
            (Step::Down, 23, 23),
            (Step::Up, 2, 2),
            (Step::PageDown, 0, 15),
            (Step::PageDown, 15, 25),
            (Step::PageDown, 23, 26),
            (Step::PageUp, 25, 10),
            (Step::PageUp, 10, 0),
        ] {
            assert_eq!(icons(step, at), to, "{step:?} from {at}");
        }
        assert_eq!(TILES.moved(Step::PageDown, 1, 26, 1, 279), 5);
        assert_eq!(TILES.moved(Step::PageUp, 26, 26, 1, 279), 22);
    }

    #[test]
    fn sizes_are_whole() {
        for (bytes, text) in [
            (0, "0 KB"),
            (3, "1 KB"),
            (3000, "3 KB"),
            (1_234_567, "1,206 KB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
    }
}
