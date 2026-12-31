//! Where the desktop's icons sit, as XP's desktop list view places them with Align to Grid on
//! (its default, `LVS_EX_SNAPTOGRID`). With Auto Arrange off (also its default, no
//! `LVS_AUTOARRANGE`), each icon in a cell of the grid, kept where it was put, new icons in the
//! first free cell, and moved icons snapped to the nearest cell. With it on, the icons fill the
//! cells in an order, and a drop puts icons in it at the insert mark. Measured by dragging icons
//! on XP's desktop and reading their places with `dev/vm/xp.sh probe items`.

use std::collections::HashMap;

use crate::desktop_icon::{CELL_HEIGHT, CELL_WIDTH};

/// A cell: its column and row.
pub type Cell = (i32, i32);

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

    fn contains(&self, (col, row): Cell) -> bool {
        (0..self.cols).contains(&col) && (0..self.rows).contains(&row)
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

    pub fn first_free(&self, cells: &[Cell]) -> Option<Cell> {
        (0..self.cols * self.rows)
            .map(|i| self.cell(i))
            .find(|c| !cells.contains(c))
    }
}

/// The top-left pixel of a cell.
pub fn origin((col, row): Cell) -> (i32, i32) {
    (col * CELL_WIDTH, row * CELL_HEIGHT)
}

/// The cells of icons `keys`: each where `known` has it, if it's on the grid and no earlier
/// icon has it; the rest in the first free cells, in order. On a desktop with none known,
/// that fills the columns in order.
pub fn place(grid: Grid, keys: &[&str], known: &HashMap<String, Cell>) -> Vec<Cell> {
    let mut cells: Vec<Option<Cell>> = Vec::with_capacity(keys.len());
    for key in keys {
        let cell = known
            .get(*key)
            .copied()
            .filter(|&c| grid.contains(c) && !cells.contains(&Some(c)));
        cells.push(cell);
    }
    // Past a full grid, icons pile up in its last cell.
    let last = grid.cell(grid.cols * grid.rows - 1);
    let mut free = (0..grid.cols * grid.rows)
        .map(|i| grid.cell(i))
        .filter(|c| !cells.contains(&Some(*c)))
        .collect::<Vec<_>>()
        .into_iter();
    cells
        .into_iter()
        .map(|c| c.unwrap_or_else(|| free.next().unwrap_or(last)))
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

/// The icons in the order Auto Arrange keeps them: by their cells down the columns, as XP
/// orders them when it's turned on; icons without one after, in order.
fn auto_order(keys: &[&str], known: &HashMap<String, Cell>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    // Tuples compare column first.
    order.sort_by_key(|&i| known.get(keys[i]).map_or((i32::MAX, i32::MAX), |&c| c));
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
pub fn auto_place(grid: Grid, keys: &[&str], known: &HashMap<String, Cell>) -> Vec<Cell> {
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

    #[test]
    fn places_new_icons_in_free_cells() {
        let known = HashMap::from([("a".to_owned(), (0, 1)), ("c".to_owned(), (0, 0))]);
        let cells = place(GRID, &["a", "b", "c", "d"], &known);
        assert_eq!(cells, [(0, 1), (0, 2), (0, 0), (0, 3)]);
        // Off the grid, or taken by an earlier icon: placed anew.
        let known = HashMap::from([("a".to_owned(), (12, 0)), ("b".to_owned(), (0, 0))]);
        assert_eq!(
            place(GRID, &["c", "b", "a"], &known),
            [(0, 1), (0, 0), (0, 2)]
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
            .map(|(k, c)| ((*k).to_owned(), c))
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
}
