//! My Computer's drives and folders in groups, as shell32 and comctl32's list view have them in
//! every view but List (`xp.sh probe items`, scenes `open-dialog-computer-*`).
//!
//! As seen in XP:
//!
//! - They're by what they are, until a click on a column's title in Details groups them by that,
//!   which the other views keep too. The title gets no arrow, and a second click changes nothing.
//! - In a group they keep their order, in which List has them all.
//! - When a wider or narrower list has other columns, the focused one is brought into view.
//! - Keys go by where items are: an arrow to the nearest one within 45° of its way.

use std::cmp::Reverse;

use gtk::prelude::*;
use gtk::{cairo, gio, pango};

use crate::browse::{self, set_color};
use crate::desktop::Listed;
use crate::details::Column;
use crate::file_view::{Grid, Step};

/// What a drive is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drive {
    Fixed,
    Removable,
    Floppy,
    Cd,
    Network,
}

impl Drive {
    /// What one of My Computer's is, if it isn't a folder.
    pub fn of(listed: &Listed) -> Option<Drive> {
        if browse::is_plain_folder(&listed.icon) {
            return None;
        }
        let path = listed.file.path().unwrap_or_default();
        if path.parent().is_none() {
            return Some(Drive::Fixed);
        }
        let remote = "filesystem::remote";
        let info = (listed.file).query_filesystem_info(remote, gio::Cancellable::NONE);
        if info.is_ok_and(|info| info.boolean(remote)) {
            return Some(Drive::Network);
        }
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        Some(mounted(&mounts, &path.to_string_lossy(), is_removable))
    }

    /// What Details says of it.
    pub fn type_name(self) -> &'static str {
        match self {
            Drive::Fixed => "Local Disk",
            Drive::Removable => "Removable Disk",
            Drive::Floppy => "3½-Inch Floppy Disk",
            Drive::Cd => "CD Drive",
            Drive::Network => "Network Drive",
        }
    }
}

/// What's mounted at `path`, by the kernel's list. What isn't there is GVfs's own: a phone or a
/// camera. `removable` tells of a device, by its numbers.
fn mounted(mounts: &str, path: &str, removable: impl Fn(&str) -> bool) -> Drive {
    // The list has these four characters in octal.
    let escaped = path
        .replace('\\', "\\134")
        .replace(' ', "\\040")
        .replace('\t', "\\011")
        .replace('\n', "\\012");
    // The last is the one on top.
    let found = mounts.lines().rev().find_map(|line| {
        let (mount, source) = line.split_once(" - ")?;
        let mut mount = mount.split(' ').skip(2);
        let (device, at) = (mount.next()?, mount.nth(1)?);
        let (kind, source) = source.split_once(' ')?;
        (at == escaped).then_some((device, kind, source))
    });
    match found {
        Some((_, "iso9660" | "udf", _)) => Drive::Cd,
        Some((_, _, source)) if source.starts_with("/dev/sr") => Drive::Cd,
        Some((_, _, source)) if source.starts_with("/dev/fd") => Drive::Floppy,
        Some((device, _, _)) if !removable(device) => Drive::Fixed,
        _ => Drive::Removable,
    }
}

/// Whether the kernel says a device, or the one it's a partition of, can be taken out.
fn is_removable(device: &str) -> bool {
    ["removable", "../removable"].iter().any(|name| {
        let path = format!("/sys/dev/block/{device}/{name}");
        std::fs::read_to_string(path).is_ok_and(|removable| removable.trim() == "1")
    })
}

/// What a group is of, in the order they come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Folders,
    Disks,
    Devices,
    Network,
    /// A name that begins with no letter.
    OtherName,
    Letter(char),
    /// By which of SIZES it reaches.
    Size(usize),
    /// Percent, in tens.
    Free(u64),
    Unspecified,
    /// Comments', of which there are none, for drives and for folders.
    Uncommented(bool),
}

/// From how many bytes a drive is of a size: shell32's own.
const SIZES: [(u64, &str); 7] = [
    (0, "Zero"),
    (1, "Tiny"),
    (500_000_000, "Small"),
    (2_000_000_000, "Medium"),
    (10_000_000_000, "Large"),
    (25_000_000_000, "Huge"),
    (80_000_000_000, "Gigantic"),
];

impl Group {
    /// The group one of My Computer's is in, by `column`.
    pub fn of(column: Column, listed: &Listed) -> Group {
        let drive = Drive::of(listed);
        match column {
            Column::Name => Group::of_name(&listed.name),
            Column::TotalSize | Column::FreeSpace => {
                let (size, free) = ("filesystem::size", "filesystem::free");
                let info = drive.and_then(|_| {
                    let (file, both) = (&listed.file, format!("{size},{free}"));
                    file.query_filesystem_info(&both, gio::Cancellable::NONE)
                        .ok()
                });
                let Some(info) = info else {
                    return Group::Unspecified;
                };
                let size = info.attribute_uint64(size);
                if column == Column::TotalSize {
                    Group::of_size(size)
                } else {
                    Group::of_free(info.attribute_uint64(free), size)
                }
            }
            Column::Comments => Group::Uncommented(drive.is_none()),
            _ => match drive {
                None => Group::Folders,
                Some(Drive::Fixed) => Group::Disks,
                Some(Drive::Network) => Group::Network,
                Some(_) => Group::Devices,
            },
        }
    }

    fn of_name(name: &str) -> Group {
        let first = name.chars().next().filter(|c| c.is_alphabetic());
        first
            .and_then(|c| c.to_uppercase().next())
            .map_or(Group::OtherName, Group::Letter)
    }

    fn of_size(bytes: u64) -> Group {
        Group::Size(SIZES.iter().rposition(|size| bytes >= size.0).unwrap_or(0))
    }

    fn of_free(free: u64, size: u64) -> Group {
        if size == 0 {
            return Group::Unspecified;
        }
        let percent = u128::from(free) * 100 / u128::from(size);
        Group::Free(percent as u64 / 10 * 10)
    }

    pub fn title(self) -> String {
        match self {
            Group::Folders => "Files Stored on This Computer".into(),
            Group::Disks => "Hard Disk Drives".into(),
            Group::Devices => "Devices with Removable Storage".into(),
            Group::Network => "Network Drives".into(),
            Group::OtherName => "Other".into(),
            Group::Letter(letter) => letter.into(),
            Group::Size(size) => SIZES[size].1.into(),
            Group::Free(percent) => format!("{percent}% free"),
            Group::Unspecified => "Unspecified".into(),
            Group::Uncommented(_) => String::new(),
        }
    }
}

/// Above a group's first row, its title and the line under it; and below its last.
const ABOVE: i32 = 31;
const BELOW: i32 = 12;
/// How much further right a grid is in groups, and how much of the list's width its columns can't
/// have: a scroll bar's too, whether it shows or not.
const RIGHT: i32 = 11;
const BESIDE: i32 = 46;
/// A row in Details, which are further apart than without groups, and what's left of `BELOW` there.
const DETAILS_ROW: i32 = 18;
const DETAILS_LESS: i32 = 8;
/// Where a title is, and its line: how long, and from which colour it fades to white.
const TITLE: (i32, i32) = (14, 3);
const LINE_Y: i32 = 18;
const LINE: i32 = 300;
const LINE_COLOR: [i32; 3] = [0x3d, 0x95, 0xff];

/// Where groups and what's in them are in a view, scrolled to 0.
pub struct Layout {
    /// The first item's corner in a group, from the group's.
    first: (i32, i32),
    pitch: (i32, i32),
    columns: usize,
    /// Each group's top, its first item, and how many it has.
    groups: Vec<(i32, usize, usize)>,
    height: i32,
}

impl Layout {
    /// Of groups of so many items, in `grid`, as many across as fit in a list `width` wide; or in Details.
    pub fn new(groups: &[(Group, usize)], grid: Option<&Grid>, width: i32) -> Layout {
        let (first, pitch, columns, less) = match grid {
            Some(grid) => {
                let (x, y) = grid.corner(0, 1);
                let columns = grid.columns(width - BESIDE);
                ((x + RIGHT, y + ABOVE), grid.pitch, columns, 0)
            }
            None => ((0, ABOVE), (1, DETAILS_ROW), 1, DETAILS_LESS),
        };
        let (mut top, mut item) = (0, 0);
        let groups = groups
            .iter()
            .map(|&(_, count)| {
                let group = (top, item, count);
                top += ABOVE + count.div_ceil(columns) as i32 * pitch.1 + BELOW;
                item += count;
                group
            })
            .collect();
        Layout {
            first,
            pitch,
            columns,
            groups,
            height: (top - less).max(0),
        }
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn tops(&self) -> impl Iterator<Item = i32> + '_ {
        self.groups.iter().map(|group| group.0)
    }

    pub fn corner(&self, item: usize) -> (i32, i32) {
        let group = self.groups.iter().rfind(|group| group.1 <= item);
        let &(top, first, _) = group.unwrap_or(&(0, 0, 0));
        let at = item - first;
        (
            self.first.0 + (at % self.columns) as i32 * self.pitch.0,
            top + self.first.1 + (at / self.columns) as i32 * self.pitch.1,
        )
    }

    fn items(&self) -> usize {
        self.groups.last().map_or(0, |group| group.1 + group.2)
    }

    /// The item whose cell a point is in; in Details, whose row.
    pub fn cell(&self, x: i32, y: i32) -> Option<usize> {
        (0..self.items()).find(|&item| {
            let (left, top) = self.corner(item);
            let across = self.columns == 1 || (left..left + self.pitch.0).contains(&x);
            across && (top..top + self.pitch.1).contains(&y)
        })
    }

    /// What to scroll to, from `top`, for an item `height` high to be in a view of `page`: for one
    /// of the first row, all the way up.
    pub fn bring_in(&self, item: usize, height: i32, top: i32, page: i32) -> i32 {
        let y = self.corner(item).1;
        if y <= self.first.1 {
            return 0;
        }
        top.max(y + height - page).min(y)
    }

    /// Where a key takes the focus from `at`. A page is the furthest in the same column that's
    /// within a view `page` high.
    pub fn moved(&self, step: Step, at: usize, page: i32) -> usize {
        let (x, y) = self.corner(at);
        let others = (0..self.items()).filter(|&item| item != at).map(|item| {
            let (left, top) = self.corner(item);
            (item, left - x, top - y)
        });
        let near = |&(_, dx, dy): &(usize, i32, i32)| dx * dx + dy * dy;
        let found = match step {
            Step::Up => (others.filter(|&(_, dx, dy)| dy < 0 && dx.abs() <= -dy)).min_by_key(near),
            Step::Down => (others.filter(|&(_, dx, dy)| dy > 0 && dx.abs() <= dy)).min_by_key(near),
            Step::Left => {
                (others.filter(|&(_, dx, dy)| dx < 0 && dy.abs() <= -dx)).min_by_key(near)
            }
            Step::Right => {
                (others.filter(|&(_, dx, dy)| dx > 0 && dy.abs() <= dx)).min_by_key(near)
            }
            Step::PageUp => others
                .filter(|&(_, dx, dy)| dx == 0 && (-page..0).contains(&dy))
                .min_by_key(|&(_, _, dy)| dy),
            Step::PageDown => others
                .filter(|&(_, dx, dy)| dx == 0 && (1..=page).contains(&dy))
                .min_by_key(|&(_, _, dy)| Reverse(dy)),
        };
        found.map_or(at, |(item, _, _)| item)
    }

    /// Scroll Details by a page: a view's height, and the 8px its end leaves out.
    pub fn details_page(height: i32) -> i32 {
        height + DETAILS_LESS
    }
}

/// Draw a group's title and the line under it, the group's corner at `x`,`y`.
pub fn draw_title(
    cr: &cairo::Context,
    layout: &pango::Layout,
    group: Group,
    (x, y): (i32, i32),
) -> Result<(), cairo::Error> {
    let bold = pango::AttrList::new();
    bold.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
    layout.set_attributes(Some(&bold));
    layout.set_text(&group.title());
    set_color(cr, 0);
    cr.move_to((x + TITLE.0).into(), (y + TITLE.1).into());
    pangocairo::functions::show_layout(cr, layout);
    layout.set_attributes(None);
    // By whole colours, as GDI's GradientFill goes.
    for at in 0..LINE {
        let color = LINE_COLOR.iter().fold(0, |color, &part| {
            color << 8 | (part + (0xff - part) * at / LINE) as u32
        });
        set_color(cr, color);
        cr.rectangle((x + at).into(), (y + LINE_Y).into(), 1.0, 1.0);
        cr.fill()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_view::{ICONS, THUMBNAILS, TILES};

    /// XP's: two folders, a disk, and three devices.
    const XPS: [(Group, usize); 3] = [(Group::Folders, 2), (Group::Disks, 1), (Group::Devices, 3)];

    fn corners(layout: &Layout) -> Vec<(i32, i32)> {
        (0..layout.items())
            .map(|item| layout.corner(item))
            .collect()
    }

    #[test]
    fn groups_are_laid_out_as_in_xp() {
        let icons = Layout::new(&XPS, Some(&ICONS), 446);
        let row = [(12, 267), (87, 267), (162, 267)];
        assert_eq!(corners(&icons)[..3], [(12, 31), (87, 31), (12, 149)]);
        assert_eq!(corners(&icons)[3..], row);
        assert_eq!(icons.height(), 354);
        let tiles = Layout::new(&XPS, Some(&TILES), 446);
        let tops = [33, 89, 188, 287, 343, 399];
        assert_eq!(corners(&tiles), tops.map(|top| (14, top)));
        // A second column of tiles takes 36px more.
        let wider = |width| Layout::new(&XPS, Some(&TILES), width).corner(1);
        assert_eq!([wider(481), wider(482)], [(14, 89), (232, 33)]);
        let details = Layout::new(&XPS, None, 446);
        let tops = [31, 49, 110, 171, 189, 207];
        assert_eq!(corners(&details), tops.map(|top| (0, top)));
        // By Total Size, it scrolls by 30 in a view 242px high.
        let by_size = [1, 1, 1, 3].map(|count| (Group::Unspecified, count));
        assert_eq!(Layout::new(&by_size, None, 446).height() - 242, 30);
    }

    #[test]
    fn keys_go_as_in_xp() {
        let icons = Layout::new(&XPS, Some(&ICONS), 446);
        for (step, at, to) in [
            (Step::Down, 0, 2),
            (Step::Down, 1, 2),
            (Step::Down, 2, 3),
            (Step::Up, 5, 1),
            (Step::Up, 1, 1),
            (Step::Right, 1, 1),
            (Step::Right, 3, 4),
            (Step::Left, 2, 2),
            (Step::PageUp, 4, 1),
            (Step::PageDown, 0, 3),
            (Step::PageDown, 3, 3),
        ] {
            assert_eq!(icons.moved(step, at, 279), to, "{step:?} from {at}");
        }
        let thumbnails = Layout::new(&XPS, Some(&THUMBNAILS), 446);
        assert_eq!(thumbnails.moved(Step::PageDown, 0, 279), 2);
        assert_eq!(thumbnails.moved(Step::PageDown, 1, 279), 1);
        let tiles = Layout::new(&XPS, Some(&TILES), 446);
        assert_eq!(tiles.moved(Step::PageDown, 0, 279), 3);
        assert_eq!(tiles.moved(Step::PageUp, 5, 279), 2);
        // By name in Details, six groups of one.
        let names = Layout::new(&[(Group::OtherName, 1); 6], None, 446);
        let page = Layout::details_page(242);
        assert_eq!(names.moved(Step::PageDown, 0, page), 4);
        assert_eq!(names.moved(Step::PageDown, 4, page), 5);
        assert_eq!(names.moved(Step::PageUp, 5, page), 1);
        assert_eq!(names.bring_in(4, 17, 0, 242), 50);
        assert_eq!(names.bring_in(0, 17, 25, 242), 0);
    }

    #[test]
    fn sizes_are_xps() {
        let size = |bytes| Group::of_size(bytes).title();
        assert_eq!(size(0), "Zero");
        assert_eq!(size(430_000), "Tiny");
        assert_eq!(size(617_000_000), "Small");
        assert_eq!(size(10_715_000_000), "Large");
        assert_eq!(size(80_000_000_000), "Gigantic");
        assert_eq!(Group::of_free(594, 998).title(), "50% free");
        assert_eq!(Group::of_free(0, 10).title(), "0% free");
        assert_eq!(Group::of_free(0, 0), Group::Unspecified);
        assert_eq!(Group::of_name("a b"), Group::Letter('A'));
        assert_eq!(Group::of_name("3½ Floppy (A:)"), Group::OtherName);
    }

    #[test]
    fn drives_are_told_apart() {
        let mounts = "\
            36 75 8:17 / /run/media/me/a\\040stick rw shared:1 - vfat /dev/sdb1 rw\n\
            37 75 8:33 / /run/media/me/disk rw - ext4 /dev/sdc1 rw\n\
            38 75 11:0 / /run/media/me/cd ro - iso9660 /dev/sr0 ro\n\
            39 75 2:0 / /media/floppy rw - vfat /dev/fd0 rw";
        let of = |path| mounted(mounts, path, |device| device == "8:17");
        assert_eq!(of("/run/media/me/a stick"), Drive::Removable);
        assert_eq!(of("/run/media/me/disk"), Drive::Fixed);
        assert_eq!(of("/run/media/me/cd"), Drive::Cd);
        assert_eq!(of("/media/floppy"), Drive::Floppy);
        assert_eq!(of("/run/user/1000/gvfs/mtp:host=phone"), Drive::Removable);
    }
}
