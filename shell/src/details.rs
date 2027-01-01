//! The Open dialog's Details: its columns, their header, and what they say of a file, as
//! comctl32's list view and header draw them and shell32 fills them (`xp.sh probe items`, scenes
//! `open-dialog-details*` and `open-dialog-recent*`).
//!
//! As seen in XP:
//!
//! - Clicking a column sorts by it, and again the other way, the exact reverse: the folders, first
//!   before, are last then. Files alike in it go by name, dates within 2 seconds being alike.
//! - My Recent Documents has names and dates alone, and is by date as it opens, the oldest first.
//! - A column's edge is caught from 8px before it to 7px after. Twice clicked, it fits its texts;
//!   a title clicked twice sorts once.
//! - Going elsewhere puts the columns back as they were.

use std::cmp::Ordering;

use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use gtk::{cairo, gio, glib, pango};

use crate::browse::{FACE, set_color};
use crate::desktop::Listed;
use crate::desktop_icon::Rect;
use crate::drives::Drive;
use crate::truncated::with_dots;
use crate::{clock, file_ops, file_types, file_view, luna};

/// The header's height, and a row's.
pub const HEADER: i32 = 20;
pub const ROW: i32 = 17;
/// Where a row's icon and its label are.
pub const ICON_X: i32 = 4;
pub const LABEL_X: i32 = 20;
/// Before a label's text, how much wider than that it is, and around a cell's.
const LABEL_PAD: i32 = 2;
const AROUND_LABEL: i32 = 8;
const CELL_PAD: i32 = 6;
/// What fitting a column leaves beside its text: a name's, with its icon, and a cell's.
const NAME_AROUND: i32 = 26;
const CELL_AROUND: i32 = 2 * CELL_PAD;
/// Where a title starts and how far before its column's end it must stop; the same beside the
/// sorted one's arrow.
const TITLE: (i32, i32) = (9, 6);
const TITLE_SORTED: (i32, i32) = (12, 20);
const TITLE_Y: i32 = 3;
/// The arrow's width, its first row, how far after the title it is, and the least before the
/// column's end.
const ARROW: i32 = 9;
const ARROW_Y: i32 = 7;
const ARROW_AFTER: i32 = 9;
const ARROW_END: i32 = 11;
const ARROW_COLOR: u32 = 0xac_a8_99;
/// Where an edge is caught, before and after it.
const EDGE: (i32, i32) = (8, 8);
/// The sorted column's ground.
pub const TINT: u32 = 0xf7_f7_f7;
/// The header's ground ([Header] of Luna, whose bitmap is this): its rows, but for the last three.
const GROUND: u32 = 0xee_ea_d8;
const GROUND_END: [u32; 3] = [0xe2_de_cd, 0xd6_d2_c2, 0xcb_c7_b8];
/// Its bitmap's states' size and SizingMargins, between which it's tiled.
const PART: i32 = 18;
const PART_X: (i32, i32) = (8, 8);
const PART_Y: (i32, i32) = (3, 4);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    Name,
    Size,
    Type,
    Modified,
    TotalSize,
    FreeSpace,
    Comments,
    Computer,
    Location,
}

impl Column {
    fn title(self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Size => "Size",
            Column::Type => "Type",
            Column::Modified => "Date Modified",
            Column::TotalSize => "Total Size",
            Column::FreeSpace => "Free Space",
            Column::Comments => "Comments",
            Column::Computer => "Computer",
            Column::Location => "Network Location",
        }
    }

    /// Whether its texts end at its right edge.
    fn at_right(self) -> bool {
        matches!(self, Column::Size | Column::TotalSize | Column::FreeSpace)
    }
}

/// How a column sorts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sort {
    pub column: usize,
    /// From the last to the first.
    pub down: bool,
}

/// What of the header is at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Title(usize),
    /// The right edge of a column.
    Edge(usize),
}

/// How the pointer has a title.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Hot(usize),
    Pressed(usize),
}

/// A folder's columns, and which it's sorted by.
#[derive(Clone, Debug)]
pub struct Columns {
    columns: Vec<(Column, i32)>,
    pub sort: Option<Sort>,
}

impl Columns {
    pub fn of_folder() -> Columns {
        Columns {
            columns: vec![
                (Column::Name, 180),
                (Column::Size, 96),
                (Column::Type, 120),
                (Column::Modified, 120),
            ],
            sort: Some(Sort {
                column: 0,
                down: false,
            }),
        }
    }

    pub fn of_recent() -> Columns {
        Columns {
            columns: vec![(Column::Name, 120), (Column::Modified, 120)],
            sort: Some(Sort {
                column: 1,
                down: false,
            }),
        }
    }

    /// My Computer's, which XP groups by (drives.rs) rather than sort.
    pub fn of_computer() -> Columns {
        Columns {
            columns: vec![
                (Column::Name, 120),
                (Column::Type, 150),
                (Column::TotalSize, 96),
                (Column::FreeSpace, 96),
                (Column::Comments, 120),
            ],
            sort: None,
        }
    }

    pub fn of_network() -> Columns {
        Columns {
            columns: vec![
                (Column::Name, 180),
                (Column::Comments, 180),
                (Column::Computer, 180),
                (Column::Location, 180),
            ],
            sort: Some(Sort {
                column: 0,
                down: false,
            }),
        }
    }

    pub fn kinds(&self) -> impl Iterator<Item = Column> + '_ {
        self.columns.iter().map(|column| column.0)
    }

    pub fn width(&self) -> i32 {
        self.columns.iter().map(|column| column.1).sum()
    }

    pub fn width_of(&self, column: usize) -> i32 {
        self.columns.get(column).map_or(0, |column| column.1)
    }

    pub fn set_width(&mut self, column: usize, width: i32) {
        if let Some(column) = self.columns.get_mut(column) {
            column.1 = width.max(0);
        }
    }

    /// Each column with its left edge and its width.
    pub fn placed(&self) -> impl Iterator<Item = (Column, i32, i32)> + '_ {
        self.columns.iter().scan(0, |left, &(column, width)| {
            let at = *left;
            *left += width;
            Some((column, at, width))
        })
    }

    /// What's at `x`. Of edges as near, the last is caught, so that a column of no width can be
    /// opened again.
    pub fn at(&self, x: i32) -> Option<Part> {
        let mut edges: Vec<(usize, i32)> = self
            .placed()
            .enumerate()
            .map(|(i, (_, left, width))| (i, left + width))
            .filter(|(_, edge)| (-EDGE.0..EDGE.1).contains(&(x - edge)))
            .collect();
        edges.reverse();
        if let Some((i, _)) = edges.iter().min_by_key(|(_, edge)| (x - edge).abs()) {
            return Some(Part::Edge(*i));
        }
        self.placed()
            .position(|(_, left, width)| (left..left + width).contains(&x))
            .map(Part::Title)
    }

    /// Sort by a column, or the other way if it's the one sorted by.
    pub fn sort_by(&mut self, column: usize) {
        let down = (self.sort).is_some_and(|sort| sort.column == column && !sort.down);
        self.sort = Some(Sort { column, down });
    }

    /// How wide a column is that fits `texts`.
    pub fn fitting(&self, column: usize, widest: i32) -> i32 {
        let around = match self.columns.get(column) {
            Some((Column::Name, _)) => NAME_AROUND,
            _ => CELL_AROUND,
        };
        widest + around
    }
}

/// What sorting and the columns need of a file's own: of a link, not of what it leads to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct About {
    pub size: u64,
    /// In seconds.
    pub modified: Option<i64>,
}

impl About {
    pub fn of(file: &gio::File) -> About {
        let info = file.query_info(
            "standard::size,time::modified",
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
        );
        info.map_or(About::default(), |info| About {
            size: info.size().max(0) as u64,
            modified: info.modification_date_time().map(|at| at.to_unix()),
        })
    }
}

/// What a file is to its folder, which comes before how it sorts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// One of the desktop's own places.
    Own,
    Folder,
    File,
}

/// What a column sorts by.
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Number(u64),
    Text(String),
    /// Nothing but the names, which are in order already.
    None,
}

/// What `column` sorts a file by.
pub fn key(column: Column, listed: &Listed, rank: Rank, about: About) -> Key {
    match column {
        Column::Size => Key::Number(if rank == Rank::File { about.size } else { 0 }),
        // By twos, as an item ID's DOS time has them.
        Column::Modified => Key::Number(about.modified.unwrap_or(0).max(0) as u64 / 2),
        Column::Type => Key::Text(type_text(listed, rank).to_lowercase()),
        _ => Key::None,
    }
}

/// The order of `items`, each with its rank and key, in order by name: their places.
pub fn sorted(items: &[(Rank, Key)], down: bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| {
        let ((rank_a, a), (rank_b, b)) = (&items[a], &items[b]);
        rank_a.cmp(rank_b).then_with(|| match (a, b) {
            (Key::Number(a), Key::Number(b)) => a.cmp(b),
            (Key::Text(a), Key::Text(b)) => a.cmp(b),
            _ => Ordering::Equal,
        })
    });
    if down {
        order.reverse();
    }
    order
}

fn type_text(listed: &Listed, rank: Rank) -> String {
    match rank {
        Rank::Own => "System Folder".into(),
        _ if listed.shortcut => "Shortcut".into(),
        Rank::Folder => "File Folder".into(),
        Rank::File => file_types::type_name(&listed.file),
    }
}

/// What `column` says of a file.
pub fn text(column: Column, listed: &Listed, rank: Rank, about: About) -> String {
    match column {
        Column::Name => listed.name.clone(),
        Column::Size if rank == Rank::File => file_view::size_text(about.size),
        Column::Type => type_text(listed, rank),
        Column::Modified if rank != Rank::Own => (about.modified)
            .and_then(|at| glib::DateTime::from_unix_local(at).ok())
            .map_or_else(String::new, |at| clock::short_date_and_time(&at)),
        _ => String::new(),
    }
}

/// The same of what My Computer has: its drives, and its folders, which are no `drive`.
pub fn computer_text(column: Column, listed: &Listed, drive: Option<Drive>) -> String {
    let space = |attribute: &str| {
        let info = (listed.file).query_filesystem_info(attribute, gio::Cancellable::NONE);
        info.map_or_else(
            |_| String::new(),
            |info| file_ops::size_text(info.attribute_uint64(attribute)),
        )
    };
    match column {
        Column::Name => listed.name.clone(),
        Column::Type => drive.map_or("File Folder", Drive::type_name).into(),
        Column::TotalSize if drive.is_some() => space("filesystem::size"),
        Column::FreeSpace if drive.is_some() => space("filesystem::free"),
        _ => String::new(),
    }
}

/// `text` as it shows in `room`: cut, with dots, or where not even they fit, as it is, to be
/// clipped.
fn cut(layout: &pango::Layout, text: &str, room: i32) -> (String, i32) {
    layout.set_text(text);
    let width = layout.pixel_size().0;
    if width <= room {
        return (text.to_owned(), width);
    }
    let dotted = with_dots(layout, text, room);
    if dotted.is_empty() {
        return (text.to_owned(), room.max(0));
    }
    layout.set_text(&dotted);
    let width = layout.pixel_size().0;
    (dotted, width)
}

/// A name's label in a row at 0,0, in a column `width` wide: what it shows, and where.
pub fn label(layout: &pango::Layout, name: &str, width: i32) -> (String, Rect) {
    let room = (width - LABEL_X).max(0);
    let (text, wide) = cut(layout, name, room - 2 * LABEL_PAD);
    let rect = Rect {
        x: LABEL_X,
        y: 0,
        width: (wide + AROUND_LABEL).min(room),
        height: ROW,
    };
    (text, rect)
}

/// Draw a cell's text in its column, from `left` and `width` wide, in the row at `y`.
pub fn draw_cell(
    cr: &cairo::Context,
    layout: &pango::Layout,
    column: Column,
    text: &str,
    (left, width): (i32, i32),
    y: i32,
) -> Result<(), cairo::Error> {
    let (text, wide) = cut(layout, text, width - 2 * CELL_PAD);
    if text.is_empty() {
        return Ok(());
    }
    let x = if column.at_right() {
        left + width - CELL_PAD - wide
    } else {
        left + CELL_PAD
    };
    cr.save()?;
    cr.rectangle(left.into(), y.into(), width.into(), ROW.into());
    cr.clip();
    layout.set_text(&text);
    cr.move_to(x.into(), (y + LABEL_PAD).into());
    pangocairo::functions::show_layout(cr, layout);
    cr.restore()
}

/// Draw the header, `width` wide, its columns scrolled by `scrolled`.
pub fn draw_header(
    cr: &cairo::Context,
    layout: &pango::Layout,
    columns: &Columns,
    touch: Option<Touch>,
    scrolled: i32,
    width: i32,
) -> Result<(), cairo::Error> {
    set_color(cr, GROUND);
    cr.paint()?;
    for (row, color) in GROUND_END.into_iter().enumerate() {
        set_color(cr, color);
        let y = HEADER - GROUND_END.len() as i32 + row as i32;
        cr.rectangle(0.0, y.into(), width.into(), 1.0);
        cr.fill()?;
    }
    let bitmap = luna::list_header();
    for (i, (column, left, wide)) in columns.placed().enumerate() {
        let left = left - scrolled;
        if wide == 0 || left + wide <= 0 || left >= width {
            continue;
        }
        let state = match touch {
            Some(Touch::Pressed(at)) if at == i => 2,
            Some(Touch::Hot(at)) if at == i => 1,
            _ => 0,
        };
        match bitmap.as_ref().and_then(|bitmap| part(bitmap, state, wide)) {
            Some(part) => {
                // Where it's clear, the dialog shows, not the header.
                set_color(cr, FACE);
                cr.rectangle(left.into(), 0.0, wide.into(), HEADER.into());
                cr.fill()?;
                cr.set_source_pixbuf(&part, left.into(), 0.0);
                cr.paint()?;
            }
            None => plain(cr, state, left, wide)?,
        }
        let down = i32::from(state == 2);
        let sort = columns.sort.filter(|sort| sort.column == i);
        draw_title(cr, layout, column, sort, (left, wide), down)?;
    }
    Ok(())
}

/// A column's title, `down` and right by 1 while it's pressed, and its arrow if it's sorted by,
/// which stays.
fn draw_title(
    cr: &cairo::Context,
    layout: &pango::Layout,
    column: Column,
    sort: Option<Sort>,
    (left, width): (i32, i32),
    down: i32,
) -> Result<(), cairo::Error> {
    let (start, end) = if sort.is_some() { TITLE_SORTED } else { TITLE };
    layout.set_text(column.title());
    let mut text = column.title().to_owned();
    let mut wide = layout.pixel_size().0;
    let room = width - start - end;
    if wide > room {
        text = with_dots(layout, &text, room);
        layout.set_text(&text);
        wide = layout.pixel_size().0;
    }
    let x = if column.at_right() {
        (width - end - wide).max(start)
    } else {
        start
    };
    set_color(cr, 0);
    layout.set_text(&text);
    cr.move_to((left + x + down).into(), (TITLE_Y + down).into());
    pangocairo::functions::show_layout(cr, layout);
    let Some(sort) = sort else {
        return Ok(());
    };
    let arrow = left + (x + wide + ARROW_AFTER).min(width - ARROW_END);
    set_color(cr, ARROW_COLOR);
    for row in 0..=ARROW / 2 {
        let inset = if sort.down { row } else { ARROW / 2 - row };
        cr.rectangle(
            (arrow + inset).into(),
            (ARROW_Y + row).into(),
            (ARROW - 2 * inset).into(),
            1.0,
        );
    }
    cr.fill()
}

/// A title's ground from Luna's bitmap, its states below each other.
fn part(bitmap: &Pixbuf, state: i32, width: i32) -> Option<Pixbuf> {
    if bitmap.width() != PART || bitmap.height() < (state + 1) * PART || !bitmap.has_alpha() {
        return None;
    }
    let (stride, bytes) = (bitmap.rowstride() as usize, bitmap.read_pixel_bytes());
    let mut pixels = Vec::with_capacity((width * HEADER * 4) as usize);
    for y in 0..HEADER {
        let row = (state * PART + tiled(y, HEADER, PART_Y)) as usize * stride;
        for x in 0..width {
            let at = row + tiled(x, width, PART_X) as usize * 4;
            pixels.extend_from_slice(bytes.get(at..at + 4)?);
        }
    }
    let pixels = glib::Bytes::from_owned(pixels);
    Some(Pixbuf::from_bytes(
        &pixels,
        Colorspace::Rgb,
        true,
        8,
        width,
        HEADER,
        width * 4,
    ))
}

/// Which pixel of a part's comes at `at` of `size`, the middle tiled between the margins.
fn tiled(at: i32, size: i32, (before, after): (i32, i32)) -> i32 {
    if at < before.min(size - after) {
        at
    } else if at >= size - after {
        (PART - (size - at)).max(0)
    } else {
        before + (at - before) % (PART - before - after)
    }
}

/// A title's ground without Luna's bitmap.
fn plain(cr: &cairo::Context, state: i32, left: i32, width: i32) -> Result<(), cairo::Error> {
    let fill = |color: u32, x: i32, y: i32, width: i32, height: i32| {
        set_color(cr, color);
        cr.rectangle(x.into(), y.into(), width.into(), height.into());
        cr.fill()
    };
    match state {
        0 => {
            fill(0xeb_ea_db, left, 0, width, HEADER - 3)?;
            fill(0xc7_c5_b2, left + width - 2, 3, 1, HEADER - 7)?;
            fill(0xff_ff_ff, left + width - 1, 3, 1, HEADER - 7)
        }
        1 => {
            fill(0xfa_f9_f4, left, 0, width, HEADER - 3)?;
            fill(0xf9_b1_19, left, HEADER - 3, width, 3)
        }
        _ => {
            fill(0xa5_a5_97, left, 0, width, HEADER)?;
            fill(0xde_df_d8, left + 1, 0, width - 2, HEADER - 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_caught_as_in_xp() {
        let mut columns = Columns::of_folder();
        for (x, part) in [
            (171, Some(Part::Title(0))),
            (172, Some(Part::Edge(0))),
            (187, Some(Part::Edge(0))),
            (188, Some(Part::Title(1))),
            (600, None),
        ] {
            assert_eq!(columns.at(x), part, "{x}");
        }
        // Closed, Size can be opened again.
        columns.set_width(1, -20);
        assert_eq!(columns.width(), 420);
        assert_eq!(columns.at(182), Some(Part::Edge(1)));
    }

    #[test]
    fn columns_sort_both_ways() {
        let mut columns = Columns::of_folder();
        let mut by = |column| {
            columns.sort_by(column);
            columns.sort.map(|sort| (sort.column, sort.down))
        };
        assert_eq!(by(0), Some((0, true)));
        assert_eq!(by(1), Some((1, false)));
        assert_eq!(by(1), Some((1, true)));
        assert_eq!(by(1), Some((1, false)));
    }

    /// Folders first, then by size, then by name; down, the exact reverse.
    #[test]
    fn order_is_xps() {
        let items = [
            (Rank::Folder, Key::Number(0)),
            (Rank::File, Key::Number(3)),
            (Rank::File, Key::Number(0)),
            (Rank::File, Key::Number(3)),
            (Rank::Own, Key::Number(0)),
        ];
        assert_eq!(sorted(&items, false), [4, 0, 2, 1, 3]);
        assert_eq!(sorted(&items, true), [3, 1, 2, 0, 4]);
    }

    /// Luna's 18px tiled to a header's 20: the rows after its margin again before the last four.
    #[test]
    fn parts_are_tiled() {
        let rows: Vec<i32> = (0..HEADER).map(|y| tiled(y, HEADER, PART_Y)).collect();
        assert_eq!(rows[..4], [0, 1, 2, 3]);
        assert_eq!(rows[13..], [13, 3, 4, 14, 15, 16, 17]);
    }
}
