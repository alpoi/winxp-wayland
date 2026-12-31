//! Where the desktop's icons sit, as XP's desktop list view places them. With Auto Arrange off
//! (its default, no `LVS_AUTOARRANGE`), each icon stays where it was put, and new icons take the
//! first free cell of the grid. With Align to Grid on (its default, `LVS_EX_SNAPTOGRID`), moved
//! icons snap to the nearest cell; with it off, they go where they're dropped, to the pixel, over
//! others or partly off the screen. With Auto Arrange on, the icons fill the cells in an order,
//! and a drop puts icons in it at the insert mark. Measured by dragging icons on XP's desktop and
//! reading their places with `dev/vm/xp.sh probe items`.

use std::collections::HashMap;

use crate::desktop_icon::{CELL_HEIGHT, CELL_WIDTH, Rect};

/// A cell: its column and row.
pub type Cell = (i32, i32);

/// An icon's place: its top-left pixel, a cell's with Align to Grid on.
pub type Place = (i32, i32);

/// The cells that fit on the desktop, whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub cols: i32,
    pub rows: i32,
}

impl Grid {
    pub fn new(width: i32, height: i32) -> Self {
        Grid {
            cols: (width / CELL_WIDTH).max(1),
            rows: (height / CELL_HEIGHT).max(1),
        }
    }

    /// Cells are filled down each column, then the next column.
    fn index(&self, (col, row): Cell) -> i32 {
        col * self.rows + row
    }

    fn cell(&self, index: i32) -> Cell {
        (index / self.rows, index % self.rows)
    }

    /// The cell nearest an icon's top-left corner at `x`,`y`, halves rounding up, kept on the
    /// screen.
    pub fn snap(&self, x: i32, y: i32) -> Cell {
        let near = |v: i32, size: i32| (f64::from(v) / f64::from(size)).round() as i32;
        (
            near(x, CELL_WIDTH).clamp(0, self.cols - 1),
            near(y, CELL_HEIGHT).clamp(0, self.rows - 1),
        )
    }

    /// The first cell that none of the icons with the bounds `taken` reach into.
    pub fn first_free(&self, taken: &[Rect]) -> Option<Cell> {
        (0..self.cols * self.rows)
            .map(|i| self.cell(i))
            .find(|&c| !taken.iter().any(|r| r.intersects(&bounds(c))))
    }
}

/// The top-left pixel of a cell.
pub fn origin((col, row): Cell) -> Place {
    (col * CELL_WIDTH, row * CELL_HEIGHT)
}

pub fn origins(cells: &[Cell]) -> Vec<Place> {
    cells.iter().map(|&c| origin(c)).collect()
}

/// A cell's pixels.
pub fn bounds(cell: Cell) -> Rect {
    let (x, y) = origin(cell);
    Rect {
        x,
        y,
        width: CELL_WIDTH,
        height: CELL_HEIGHT,
    }
}

/// The places of `icons`, by their keys and heights: each where `known` has it, the rest in the
/// first free cells, in order. On a desktop with none known, that fills the columns in order. When
/// they `snap`, one that isn't on the grid, or is where an earlier one is, is placed anew.
pub fn place(
    grid: Grid,
    snap: bool,
    icons: &[(&str, i32)],
    known: &HashMap<String, Place>,
) -> Vec<Place> {
    let mut places: Vec<Option<Place>> = Vec::with_capacity(icons.len());
    let mut taken = Vec::with_capacity(icons.len());
    for &(key, height) in icons {
        let place = known.get(key).copied().filter(|at| {
            let cell = grid.snap(at.0, at.1);
            !snap || (origin(cell) == *at && !places.contains(&Some(*at)))
        });
        taken.extend(place.map(|(x, y)| Rect {
            x,
            y,
            width: CELL_WIDTH,
            height,
        }));
        places.push(place);
    }
    // Past a full grid, icons pile up in its last cell.
    let last = grid.cell(grid.cols * grid.rows - 1);
    places
        .into_iter()
        .map(|place| {
            place.unwrap_or_else(|| {
                let cell = grid.first_free(&taken).unwrap_or(last);
                taken.push(bounds(cell));
                origin(cell)
            })
        })
        .collect()
}

/// The cells of icons whose top-left corners are at `at`, some of them just dropped or pasted, the
/// others in their cells. As XP does, down the columns: each icon goes in the cell nearest it,
/// off the screen in the one nearest that, or in the next after the icon before it, if that's
/// further. In a column the higher goes first, by the pixel, and of two as high the one earlier in
/// the list; `new` ones are last in it. Where that runs past the last cell, icons move back.
pub fn settle(grid: Grid, at: &[(i32, i32)], new: &[usize]) -> Vec<Cell> {
    let near: Vec<Cell> = at.iter().map(|&(x, y)| grid.snap(x, y)).collect();
    let mut order: Vec<usize> = (0..at.len()).collect();
    order.sort_by_key(|&i| (near[i].0, at[i].1, new.contains(&i), i));
    let mut indices = Vec::with_capacity(at.len());
    let mut next = 0;
    for &i in &order {
        let index = grid.index(near[i]).max(next);
        indices.push(index);
        next = index + 1;
    }
    let mut cells = vec![(0, 0); at.len()];
    let mut end = grid.cols * grid.rows;
    for (&i, index) in order.iter().zip(indices).rev() {
        // More icons than cells pile up in the first.
        end = index.min(end - 1).max(0);
        cells[i] = grid.cell(end);
    }
    cells
}

/// The icons in the order Auto Arrange keeps them: down the columns, as XP orders them when it's
/// turned on, each in the column its left edge is in (off the screen, the first), by the pixel;
/// icons without a place after, in order.
fn auto_order(keys: &[&str], known: &HashMap<String, Place>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by_key(|&i| {
        known
            .get(keys[i])
            .map_or((i32::MAX, i32::MAX), |&(x, y)| (x.max(0) / CELL_WIDTH, y))
    });
    order
}

/// Icons in `order` fill the cells from the first, down the columns.
fn fill(grid: Grid, order: &[usize]) -> Vec<Cell> {
    let last = grid.cols * grid.rows - 1;
    let mut cells = vec![(0, 0); order.len()];
    for (n, &i) in order.iter().enumerate() {
        cells[i] = grid.cell((n as i32).min(last));
    }
    cells
}

/// The cells of icons `keys` with Auto Arrange on: in their order, with no gaps, so new icons
/// come last.
pub fn auto_place(grid: Grid, keys: &[&str], known: &HashMap<String, Place>) -> Vec<Cell> {
    fill(grid, &auto_order(keys, known))
}

/// Where icons dragged with Auto Arrange on go, as XP's insert mark shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Insert {
    Before(usize),
    After(usize),
    /// Dropped where no icon is: after the last.
    End,
}

/// The cells the icons `moved` give the others, with Auto Arrange on, put together at
/// `at`, in their order; the others keep theirs. None when that changes nothing, where XP
/// shows no insert mark, or when `at` is one of them.
pub fn insert(grid: Grid, cells: &[Cell], moved: &[usize], at: Insert) -> Option<Vec<Cell>> {
    if let Insert::Before(j) | Insert::After(j) = at
        && moved.contains(&j)
    {
        return None;
    }
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by_key(|&i| cells[i]);
    let (mut going, mut staying): (Vec<usize>, Vec<usize>) =
        order.iter().partition(|i| moved.contains(i));
    let n = match at {
        Insert::Before(j) => staying.iter().position(|&i| i == j)?,
        Insert::After(j) => staying.iter().position(|&i| i == j)? + 1,
        Insert::End => staying.len(),
    };
    let tail = staying.split_off(n);
    staying.append(&mut going);
    staying.extend(tail);
    (staying != order).then(|| fill(grid, &staying))
}

/// The icons Shift+click selects from icon `from` to `to`, by their bounds, as XP's list view does.
/// Of the two, the one earlier in the list starts the range and the other ends it: icons are in it
/// whose middle is between the first's top and the last's bottom, but in the first's row not those
/// to its left, and in the last's not those to its right. So it's only `to` when the one earlier
/// in the list is lower, or to the right in the same row.
pub fn range(bounds: &[Rect], from: usize, to: usize) -> Vec<usize> {
    let (first, last) = (bounds[from.min(to)], bounds[from.max(to)]);
    let within = |r: &Rect| {
        let middle = r.y + r.height / 2;
        (first.y..last.y + last.height).contains(&middle)
            && (middle >= first.y + first.height || r.x >= first.x)
            && (middle < last.y || r.x <= last.x)
    };
    (0..bounds.len())
        .filter(|&i| i == to || within(&bounds[i]))
        .collect()
}

/// The icon an arrow key goes to from icon `i`, as XP's list view does: the nearest of those at
/// most 45 degrees off the way it points, `way` being a pixel that way.
pub fn nearest(places: &[Place], i: usize, way: (i32, i32)) -> Option<usize> {
    let far = |j: usize| {
        let (dx, dy) = (places[j].0 - places[i].0, places[j].1 - places[i].1);
        let along = dx * way.0 + dy * way.1;
        let across = dx * way.1 + dy * way.0;
        (along > 0 && along >= across.abs()).then_some((dx * dx + dy * dy, j))
    };
    (0..places.len()).filter_map(far).min().map(|(_, j)| j)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// XP's desktop at 800x600: 10 columns of 7.
    const GRID: Grid = Grid { cols: 10, rows: 7 };

    #[test]
    fn snaps_to_the_nearest_cell() {
        // Recycle Bin dragged from 0,0 by 100,30; then by 119,39 and by 41,41.
        assert_eq!(GRID.snap(100, 30), (1, 0));
        assert_eq!(GRID.snap(199, 39), (2, 0));
        assert_eq!(GRID.snap(201, 41), (3, 1));
        // Halves round up.
        assert_eq!(GRID.snap(280, 122), (4, 2));
        assert_eq!(GRID.snap(360, 202), (5, 2));
        // Kept on the screen.
        assert_eq!(GRID.snap(755, 547), (9, 6));
        assert_eq!(GRID.snap(783, 486), (9, 6));
        assert_eq!(GRID.snap(720, -52), (9, 0));
    }

    fn known(places: &[(&str, Place)]) -> HashMap<String, Place> {
        places.iter().map(|&(k, p)| (k.to_owned(), p)).collect()
    }

    #[test]
    fn places_new_icons_in_free_cells() {
        let on = |icons: &[&str], places: &[(&str, Place)]| {
            let icons: Vec<_> = icons.iter().map(|&k| (k, 53)).collect();
            place(GRID, true, &icons, &known(places))
        };
        assert_eq!(
            on(&["a", "b", "c", "d"], &[("a", (0, 81)), ("c", (0, 0))]),
            [(0, 81), (0, 162), (0, 0), (0, 243)]
        );
        // Off the grid, or taken by an earlier icon: placed anew.
        assert_eq!(
            on(&["c", "b", "a"], &[("a", (960, 0)), ("b", (0, 0))]),
            [(0, 81), (0, 0), (0, 162)]
        );
    }

    /// With Align to Grid off, new icons take the first cell no other reaches into, by the pixels
    /// it covers: My Documents, 53px high, was at 30,30 and at 0,25.
    #[test]
    fn places_new_icons_beside_others_as_xp() {
        let places = [
            ("D", (30, 30)),
            ("M", (0, 81)),
            ("R", (260, 152)),
            ("A", (0, 243)),
            ("l", (0, 324)),
            ("ll", (0, 405)),
            ("L", (0, 486)),
        ];
        let icons = ["D", "M", "R", "A", "l", "ll", "L", "N1", "N2", "N3"].map(|k| (k, 53));
        assert_eq!(
            place(GRID, false, &icons, &known(&places))[7..],
            [(0, 162), (80, 162), (80, 243)]
        );
        let places = [("D", (0, 25)), ("N1", (80, 0))];
        let icons = ["D", "N1", "N4"].map(|k| (k, 53));
        assert_eq!(place(GRID, false, &icons, &known(&places))[2], (0, 81));
    }

    /// Align to Grid turned on with icons scattered, over one another and off the screen.
    #[test]
    fn aligns_as_xp() {
        let at = [
            (0, 25),
            (600, 385),
            (0, 162),
            (0, 243),
            (0, 324),
            (0, 405),
            (0, 486),
            (313, 428),
            (180, 272),
            (80, 243),
            (80, 324),
            (0, 81),
            (429, 215),
            (376, 58),
            (376, -23),
            (80, 0),
            (80, 405),
            (596, 38),
            (363, -147),
        ];
        assert_eq!(
            origins(&settle(GRID, &at, &[])),
            [
                (0, 0),
                (640, 405),
                (0, 162),
                (0, 243),
                (0, 324),
                (0, 405),
                (0, 486),
                (320, 405),
                (160, 243),
                (80, 243),
                (80, 324),
                (0, 81),
                (400, 243),
                (400, 162),
                (400, 81),
                (80, 0),
                (80, 405),
                (560, 0),
                (400, 0)
            ]
        );
    }

    /// Auto Arrange turned on with icons scattered.
    #[test]
    fn auto_arranges_scattered_as_xp() {
        let at = [
            (290, 75),
            (640, 405),
            (130, 175),
            (0, 243),
            (0, 324),
            (20, 145),
            (0, 486),
            (320, 405),
            (160, 243),
            (80, 243),
            (80, 324),
            (0, 81),
            (400, 243),
            (400, 162),
            (400, 81),
            (460, 245),
            (80, 405),
            (560, 0),
            (400, 0),
        ];
        let keys: Vec<String> = (0..at.len()).map(|i| i.to_string()).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let places: Vec<_> = keys.iter().copied().zip(at).collect();
        assert_eq!(
            origins(&auto_place(GRID, &keys, &known(&places))),
            [
                (80, 243),
                (160, 324),
                (0, 405),
                (0, 162),
                (0, 243),
                (0, 81),
                (0, 324),
                (80, 324),
                (80, 162),
                (0, 486),
                (80, 0),
                (0, 0),
                (160, 81),
                (160, 0),
                (80, 486),
                (160, 162),
                (80, 81),
                (160, 243),
                (80, 405)
            ]
        );
        // Partly off the left edge: in the first column.
        let places = [("a", (0, 81)), ("b", (-25, 215)), ("c", (0, 243))];
        assert_eq!(
            auto_place(GRID, &["a", "b", "c"], &known(&places)),
            [(0, 0), (0, 1), (0, 2)]
        );
    }

    /// XP's desktop, nine icons in order: seven down the first column, two down the next.
    const ARRANGED: [Cell; 9] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (0, 3),
        (0, 4),
        (0, 5),
        (0, 6),
        (1, 0),
        (1, 1),
    ];

    /// `cells` once the icons `moved` are dropped as far as the first goes from its cell to `to`,
    /// and `dy` pixels below it.
    fn dropped(cells: &[Cell], moved: &[usize], to: Cell, dy: i32) -> Vec<Cell> {
        let mut at: Vec<(i32, i32)> = cells.iter().map(|&c| origin(c)).collect();
        let (from, to) = (at[moved[0]], origin(to));
        for &i in moved {
            at[i] = (at[i].0 + to.0 - from.0, at[i].1 + to.1 - from.1 + dy);
        }
        settle(GRID, &at, &[])
    }

    /// `ARRANGED` but for some icons.
    fn arranged(but: &[(usize, Cell)]) -> Vec<Cell> {
        let mut cells = ARRANGED.to_vec();
        for &(i, cell) in but {
            cells[i] = cell;
        }
        cells
    }

    #[test]
    fn drops_one_as_xp() {
        // Onto an icon, wherever each was: the one earlier in the list keeps the cell.
        let cells = arranged(&[(3, (5, 2))]);
        assert_eq!(
            dropped(&cells, &[3], (1, 0), 0),
            arranged(&[(3, (1, 0)), (7, (1, 1)), (8, (1, 2))])
        );
        // But a little lower, the one there does; and a little higher, a later one takes it.
        assert_eq!(
            dropped(&cells, &[3], (1, 0), 15),
            arranged(&[(3, (1, 1)), (8, (1, 2))])
        );
        assert_eq!(
            dropped(&ARRANGED, &[8], (0, 4), -15),
            arranged(&[
                (4, (0, 5)),
                (5, (0, 6)),
                (6, (1, 0)),
                (7, (1, 1)),
                (8, (0, 4))
            ])
        );
        // At the last cell, those there move back.
        let cells = arranged(&[(1, (9, 6))]);
        let cells = dropped(&cells, &[2], (9, 6), 0);
        assert_eq!(cells, arranged(&[(1, (9, 5)), (2, (9, 6))]));
        let cells = dropped(&cells, &[3, 4], (9, 6), 0);
        assert_eq!(
            cells,
            arranged(&[(1, (9, 3)), (2, (9, 4)), (3, (9, 5)), (4, (9, 6))])
        );
    }

    #[test]
    fn drops_several_as_xp() {
        assert_eq!(
            dropped(&ARRANGED, &[8, 7], (0, 4), 0),
            arranged(&[
                (3, (0, 3)),
                (4, (0, 5)),
                (5, (1, 0)),
                (6, (1, 1)),
                (7, (0, 4)),
                (8, (0, 6))
            ])
        );
        assert_eq!(
            dropped(&ARRANGED, &[0, 7], (0, 3), 0),
            arranged(&[
                (0, (0, 3)),
                (3, (0, 4)),
                (4, (0, 5)),
                (5, (0, 6)),
                (6, (1, 0)),
                (7, (1, 3))
            ])
        );
        // One cell up, nothing moves.
        assert_eq!(dropped(&ARRANGED, &[1, 2], (0, 0), 0), ARRANGED);
        // Off the bottom, right, left and top.
        assert_eq!(
            dropped(&ARRANGED, &[5, 6], (5, 6), 0),
            arranged(&[(5, (5, 6)), (6, (6, 0))])
        );
        assert_eq!(
            dropped(&ARRANGED, &[0, 7, 8], (9, 2), 0),
            arranged(&[(0, (9, 2)), (7, (9, 3)), (8, (9, 4))])
        );
        assert_eq!(
            dropped(&ARRANGED, &[7, 0], (0, 5), 0),
            arranged(&[(0, (0, 5)), (5, (0, 6)), (6, (1, 1)), (8, (1, 2))])
        );
        let cells = arranged(&[(1, (3, 4)), (8, (3, 1))]);
        assert_eq!(
            dropped(&cells, &[1, 8], (5, 0), 0),
            arranged(&[(1, (5, 1)), (8, (5, 0))])
        );
    }

    /// Wxyz and New Folder, from (1, 1) and (5, 5), pasted with the menu at (7, 1).
    #[test]
    fn pastes_as_xp() {
        let at = [(1, 1), (5, 5), (7, 1), (11, 5)].map(origin);
        assert_eq!(settle(GRID, &at, &[2, 3]), [(1, 1), (5, 5), (7, 1), (9, 5)]);
        // Seven from a window without places, the menu at (5, 3), and at (5, 1).
        for (top, rows) in [(3, [3, 4, 5, 6, 4, 5, 6]), (1, [1, 2, 3, 4, 4, 5, 6])] {
            let at: Vec<(i32, i32)> = (0..7).map(|n| origin((5 + n, top + n))).collect();
            let xps: Vec<Cell> = [5, 6, 7, 8, 9, 9, 9].into_iter().zip(rows).collect();
            assert_eq!(settle(GRID, &at, &[0, 1, 2, 3, 4, 5, 6]), xps);
        }
        // A copy dropped just where its original is goes after it.
        let at = [(1, 3), (1, 3)].map(origin);
        assert_eq!(settle(GRID, &at, &[0]), [(1, 4), (1, 3)]);
    }

    /// XP's desktop with Auto Arrange: the icons in XP's order, My Documents, My Computer,
    /// Recycle Bin, Adir, Zdir, a, b, c.
    #[test]
    fn auto_arranges_as_xp() {
        let keys = ["D", "M", "R", "Adir", "Zdir", "a", "b", "c"];
        let scattered = [
            (0, 0),
            (0, 1),
            (0, 2),
            (2, 0),
            (0, 4),
            (3, 2),
            (0, 6),
            (5, 5),
        ];
        let known = keys
            .iter()
            .zip(scattered)
            .map(|(k, c)| ((*k).to_owned(), origin(c)))
            .collect();
        // Turned on: in order of their cells down the columns.
        let cells = auto_place(GRID, &keys, &known);
        assert_eq!(
            cells,
            [
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 5),
                (0, 3),
                (0, 6),
                (0, 4),
                (1, 0)
            ]
        );
        // Zdir dropped where no icon is: last.
        let cells = insert(GRID, &cells, &[4], Insert::End).unwrap();
        assert_eq!(
            cells,
            [
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 4),
                (1, 0),
                (0, 5),
                (0, 3),
                (0, 6)
            ]
        );
        // My Computer before b, then c before b, a after c, b before c.
        let cells = insert(GRID, &cells, &[1], Insert::Before(6)).unwrap();
        let cells = insert(GRID, &cells, &[7], Insert::Before(6)).unwrap();
        let cells = insert(GRID, &cells, &[5], Insert::After(7)).unwrap();
        let cells = insert(GRID, &cells, &[6], Insert::Before(7)).unwrap();
        assert_eq!(
            cells,
            [
                (0, 0),
                (0, 2),
                (0, 1),
                (0, 6),
                (1, 0),
                (0, 5),
                (0, 3),
                (0, 4)
            ]
        );
        // Where it is already: after the icon before it, before the one after, or on itself.
        assert_eq!(insert(GRID, &cells, &[6], Insert::After(1)), None);
        assert_eq!(insert(GRID, &cells, &[6], Insert::Before(7)), None);
        assert_eq!(insert(GRID, &cells, &[6], Insert::Before(6)), None);
        assert_eq!(insert(GRID, &cells, &[4], Insert::End), None);
    }

    /// Icons scattered on XP's desktop with Align to Grid off.
    const SCATTERED: [Place; 17] = [
        (0, 25),
        (600, 385),
        (0, 162),
        (0, 243),
        (0, 324),
        (0, 405),
        (0, 486),
        (213, 318),
        (80, 162),
        (80, 243),
        (80, 324),
        (0, 81),
        (429, 215),
        (376, 58),
        (376, -23),
        (80, 0),
        (80, 405),
    ];

    #[test]
    fn arrows_go_as_xp() {
        // From each icon: up, down, left and right, itself where XP's focus stays.
        let xps = [
            (0, [0, 11, 0, 15]),
            (1, [13, 1, 12, 1]),
            (2, [11, 3, 2, 8]),
            (3, [2, 4, 3, 9]),
            (4, [3, 5, 4, 10]),
            (5, [4, 6, 5, 16]),
            (6, [5, 6, 6, 7]),
            (7, [8, 7, 10, 12]),
            (8, [11, 9, 2, 13]),
            (9, [8, 10, 3, 7]),
            (10, [9, 16, 4, 7]),
            (11, [0, 2, 11, 13]),
            (12, [13, 12, 7, 1]),
            (13, [14, 12, 15, 13]),
            (15, [15, 11, 0, 14]),
            (16, [10, 6, 5, 7]),
        ];
        for (i, to) in xps {
            let ours = [(0, -1), (0, 1), (-1, 0), (1, 0)]
                .map(|way| nearest(&SCATTERED, i, way).unwrap_or(i));
            assert_eq!(ours, to, "from {i}");
        }
    }

    #[test]
    fn selects_ranges_as_xp() {
        let bounds: Vec<Rect> = (SCATTERED.iter().enumerate())
            .map(|(i, &(x, y))| Rect {
                x,
                y,
                width: CELL_WIDTH,
                // Two of the labels have two lines.
                height: if i == 3 || i == 5 { 66 } else { 53 },
            })
            .collect();
        let xps: [(usize, usize, &[usize]); 13] = [
            (0, 7, &[0, 2, 3, 4, 7, 8, 9, 10, 11, 12, 13, 15]),
            (7, 0, &[0, 2, 3, 4, 7, 8, 9, 10, 11, 12, 13, 15]),
            (0, 8, &[0, 2, 8, 11, 13, 15]),
            (0, 1, &[0, 1, 2, 3, 4, 7, 8, 9, 10, 11, 12, 13, 15, 16]),
            (0, 13, &[0, 11, 13, 15]),
            (2, 7, &[2, 3, 4, 7, 8, 9, 10, 12]),
            (2, 12, &[2, 8, 12]),
            (3, 7, &[3, 4, 7, 9, 10]),
            (8, 12, &[8, 12]),
            (8, 16, &[3, 4, 5, 7, 8, 9, 10, 12, 16]),
            (9, 16, &[4, 5, 7, 9, 10, 16]),
            (15, 16, &[2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]),
            (8, 7, &[7]),
        ];
        for (from, to, icons) in xps {
            assert_eq!(range(&bounds, from, to), icons, "{from} to {to}");
        }
        for (from, to) in [(7, 8), (7, 12), (9, 12), (10, 7), (7, 10), (13, 1), (3, 1)] {
            assert_eq!(range(&bounds, from, to), [to], "{from} to {to}");
        }
    }
}
