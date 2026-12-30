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

    pub fn first_free(&self, cells: &[Cell], except: usize) -> Option<Cell> {
        (0..self.cols * self.rows)
            .map(|i| self.cell(i))
            .find(|c| !cells.iter().enumerate().any(|(j, d)| j != except && d == c))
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

/// Move icon `moved` to `to`. When another icon is there, of the two the one that came
/// earlier (down the columns, by where they were) keeps the cell, and the other goes to the
/// next cell, pushing any icon there on to the one after, until a free cell takes the last.
fn drop(grid: Grid, cells: &mut [Cell], moved: usize, to: Cell) {
    let from = cells[moved];
    if from == to {
        return;
    }
    let occupant = (0..cells.len()).find(|&j| j != moved && cells[j] == to);
    cells[moved] = to;
    let Some(occupant) = occupant else {
        return;
    };
    let mut carried = if grid.index(from) < grid.index(to) {
        occupant
    } else {
        moved
    };
    let mut index = grid.index(to);
    loop {
        index += 1;
        if index >= grid.cols * grid.rows {
            // Past the grid's end: the first free cell, if there is one.
            if let Some(free) = grid.first_free(cells, carried) {
                cells[carried] = free;
            }
            return;
        }
        let cell = grid.cell(index);
        let next = (0..cells.len()).find(|&j| j != carried && cells[j] == cell);
        cells[carried] = cell;
        match next {
            Some(j) => carried = j,
            None => return,
        }
    }
}

/// Move the icons `moved` together, as far as the dragged one goes from its cell to `to`.
/// XP lets the others go off the screen; ours stay on it. Each is dropped as `drop` does,
/// the one furthest along the way they go first, so they move into each other's cells.
pub fn drop_several(grid: Grid, cells: &mut [Cell], moved: &[usize], dragged: usize, to: Cell) {
    let (dc, dr) = (to.0 - cells[dragged].0, to.1 - cells[dragged].1);
    if (dc, dr) == (0, 0) {
        return;
    }
    let mut order = moved.to_vec();
    order.sort_by_key(|&j| grid.index(cells[j]));
    if grid.index(to) > grid.index(cells[dragged]) {
        order.reverse();
    }
    for j in order {
        let (col, row) = cells[j];
        let target = (
            (col + dc).clamp(0, grid.cols - 1),
            (row + dr).clamp(0, grid.rows - 1),
        );
        drop(grid, cells, j, target);
    }
}

/// Put new icons in their cells, each pushing others on as one dropped does, those past an edge
/// at it. Where no cell is free after it, it pushes them back instead. Until its turn, one takes
/// no cell.
pub fn paste_several(grid: Grid, cells: &mut [Cell], places: &[(usize, Cell)]) {
    for &(i, _) in places {
        cells[i] = (-1, -1);
    }
    for &(i, (col, row)) in places {
        let last = grid.cell(grid.cols * grid.rows - 1);
        cells[i] = grid.first_free(cells, i).unwrap_or(last);
        let to = (col.clamp(0, grid.cols - 1), row.clamp(0, grid.rows - 1));
        let mut after = grid.index(to)..grid.cols * grid.rows;
        if after.any(|n| !(0..cells.len()).any(|j| j != i && cells[j] == grid.cell(n))) {
            drop(grid, cells, i, to);
        } else {
            push_back(grid, cells, i, to);
        }
    }
}

/// Put icon `new` in the cell `to`, moving the one there to the cell before, and so on until a
/// free cell takes the last.
fn push_back(grid: Grid, cells: &mut [Cell], new: usize, to: Cell) {
    let mut carried = new;
    for index in (0..=grid.index(to)).rev() {
        let cell = grid.cell(index);
        let next = (0..cells.len()).find(|&j| j != carried && j != new && cells[j] == cell);
        cells[carried] = cell;
        match next {
            Some(j) => carried = j,
            None => return,
        }
    }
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

    /// The desktop as XP had it before each drop, the icons in XP's order: My Documents, My
    /// Computer, Recycle Bin, A folder, New Folder, Wxyz, note.
    #[test]
    fn drops_as_xp() {
        // note from (1,6) onto Wxyz's cell: Wxyz was earlier, so note goes after it.
        let mut cells = [(0, 1), (0, 2), (0, 0), (0, 3), (0, 4), (0, 5), (1, 6)];
        drop(GRID, &mut cells, 6, (0, 5));
        assert_eq!(
            cells,
            [(0, 1), (0, 2), (0, 0), (0, 3), (0, 4), (0, 5), (0, 6)]
        );
        // Wxyz onto note's cell: Wxyz was earlier, so it takes the cell; note goes on to the
        // next, the next column's first.
        drop(GRID, &mut cells, 5, (0, 6));
        assert_eq!(
            cells,
            [(0, 1), (0, 2), (0, 0), (0, 3), (0, 4), (0, 6), (1, 0)]
        );
        // New Folder from (2,4) onto note's cell: note was earlier.
        cells[4] = (2, 4);
        drop(GRID, &mut cells, 4, (1, 0));
        assert_eq!(
            cells,
            [(0, 1), (0, 2), (0, 0), (0, 3), (1, 1), (0, 6), (1, 0)]
        );
        // A folder onto Wxyz's cell: A folder was earlier, and each icon after moves on one.
        drop(GRID, &mut cells, 3, (0, 6));
        assert_eq!(
            cells,
            [(0, 1), (0, 2), (0, 0), (0, 6), (1, 2), (1, 0), (1, 1)]
        );
    }

    #[test]
    fn drops_several_together() {
        // Two icons down a column moved one down: into each other's cells, pushing the next.
        let mut cells = [(0, 0), (0, 1), (0, 2)];
        drop_several(GRID, &mut cells, &[0, 1], 1, (0, 2));
        assert_eq!(cells, [(0, 1), (0, 2), (0, 3)]);
        // Moved up and left: the upper one kept on the screen, in the cell the other goes to,
        // which, coming later, moves on to the next.
        let mut cells = [(1, 1), (1, 0), (3, 3)];
        drop_several(GRID, &mut cells, &[0, 1], 0, (0, 0));
        assert_eq!(cells, [(0, 1), (0, 0), (3, 3)]);
    }

    /// XP's desktop with Auto Arrange: the icons in XP's order, My Documents, My Computer,
    /// Recycle Bin, Adir, Zdir, a, b, c.
    /// Wxyz and New Folder, from (1, 1) and (5, 5), pasted with the menu at (7, 1).
    #[test]
    fn pastes_as_far_apart_as_xp() {
        let mut cells = [(1, 1), (5, 5), (0, 0), (0, 1)];
        paste_several(GRID, &mut cells, &[(2, (7, 1)), (3, (11, 5))]);
        assert_eq!(cells, [(1, 1), (5, 5), (7, 1), (9, 5)]);
        // Seven from a window without places, the menu at (5, 3), and at (5, 1).
        for (top, rows) in [(3, [3, 4, 5, 6, 4, 5, 6]), (1, [1, 2, 3, 4, 4, 5, 6])] {
            let mut cells = [(0, 0); 7];
            let places: Vec<(usize, Cell)> =
                (0..7).map(|n| (n as usize, (5 + n, top + n))).collect();
            paste_several(GRID, &mut cells, &places);
            let cols = [5, 6, 7, 8, 9, 9, 9];
            let xps: Vec<Cell> = cols.into_iter().zip(rows).collect();
            assert_eq!(cells, xps[..]);
        }
    }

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

    #[test]
    fn drops_past_the_end() {
        let grid = Grid { cols: 1, rows: 3 };
        let mut cells = [(0, 0), (0, 2)];
        drop(grid, &mut cells, 0, (0, 2));
        assert_eq!(cells, [(0, 2), (0, 0)]);
    }
}
