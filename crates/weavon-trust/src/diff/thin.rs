use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use weavon_cos::ObjRef;

use super::geometry::{Extent, Point, Side, length};
use crate::budget::Budget;
use crate::error::Result;

/// The width of a line that hides text without other lines, in points.
pub(super) const WIDE_LINE: f64 = 4.0;
/// A reader draws each line with one dot of the screen or more.
const LEAST_WIDTH: f64 = 0.75;
/// The side of one cell of the grid, in points.
const CELL: f64 = 2.0;
const STEP: f64 = CELL / 2.0;
/// The columns and the rows of a part of the grid, and the painted share
/// that makes the text in this part unreadable. The first part has the size
/// of a letter. The other ones have the size of a word, with lines across
/// and along the text.
const PARTS: [(usize, usize, f64); 3] = [(6, 6, 0.6), (18, 6, 0.4), (6, 18, 0.4)];
/// The side of a block of the grid, in cells. No part has a longer side.
const BLOCK: usize = 18;
const CELLS: usize = BLOCK * BLOCK;
const VALUES_PER_POINT: usize = 8;
/// The side of two blocks with one more row or column of sums.
const SUMS: usize = 2 * BLOCK + 1;

/// A line that is too thin to hide text without other lines.
#[derive(Debug, Clone, Copy)]
pub(super) struct ThinLine {
    side: Side,
    width: f64,
    /// The part of the light that the line stops.
    strength: f64,
}

impl ThinLine {
    pub(super) fn new(side: Side, width: f64, strength: f64) -> Self {
        ThinLine {
            side,
            width: width.max(LEAST_WIDTH),
            strength,
        }
    }

    fn steps(&self) -> [usize; 2] {
        let [from, to] = self.side;
        let along = length([to[0] - from[0], to[1] - from[1]]);
        [along, self.width].map(|len| ((len / STEP).ceil() as usize).max(1))
    }

    /// Returns points that are equally spread over the line, and the area
    /// of each one.
    fn points(&self) -> impl Iterator<Item = (Point, f64)> {
        let [from, to] = self.side;
        let [along, across] = self.steps();
        let way = [to[0] - from[0], to[1] - from[1]];
        let len = length(way);
        let side = match len > 0.0 {
            true => [-way[1] / len, way[0] / len],
            false => [0.0, 1.0],
        };
        let area = len.max(self.width) * self.width / (along * across) as f64;
        let width = self.width;
        (0..along * across).map(move |index| {
            let share = ((index / across) as f64 + 0.5) / along as f64;
            let shift = (((index % across) as f64 + 0.5) / across as f64 - 0.5) * width;
            let at = |axis: usize| from[axis] + share * way[axis] + shift * side[axis];
            ([at(0), at(1)], area)
        })
    }
}

/// Returns the areas in which the lines of a page hide text together, with
/// the annotations that draw these lines. Each block has its own area, so
/// two dense drawings of one annotation do not hide the text between them.
pub(super) fn hidden_areas(
    lines: &[(Option<ObjRef>, ThinLine)],
    budget: &mut Budget,
) -> Result<Vec<(Option<ObjRef>, Extent)>> {
    let mut grid = Grid::default();
    for (_, line) in lines {
        let [along, across] = line.steps();
        budget.take(
            along
                .saturating_mul(across)
                .saturating_mul(VALUES_PER_POINT),
        )?;
        for (point, area) in line.points() {
            grid.paint(point, area * line.strength, budget)?;
        }
    }
    grid.find_hidden(budget)?;
    let mut areas = BTreeMap::new();
    for (object, line) in lines {
        for (point, _) in line.points() {
            if grid.is_hidden(point) {
                let dot = Extent {
                    low: point,
                    high: point,
                };
                let dot = dot.grown(STEP);
                let area = areas.entry((*object, place(point).0)).or_insert(dot);
                *area = area.with(dot);
            }
        }
    }
    let areas = areas.into_iter();
    Ok(areas.map(|((object, _), area)| (object, area)).collect())
}

type Place = [i64; 2];

/// The blocks of a page that have a line. Most lines of a page are far from
/// each other, so the grid stores no other block.
#[derive(Default)]
struct Grid {
    blocks: BTreeMap<Place, Box<Block>>,
}

struct Block {
    /// The painted share of each cell.
    painted: [f64; CELLS],
    is_hidden: [bool; CELLS],
}

/// Returns the place of a block, and the number of the cell in the block.
fn place(point: Point) -> (Place, usize) {
    let cells = point.map(|at| (at / CELL).floor() as i64);
    let side = BLOCK as i64;
    let [column, row] = cells.map(|cell| cell.rem_euclid(side) as usize);
    (
        cells.map(|cell| cell.div_euclid(side)),
        row * BLOCK + column,
    )
}

impl Grid {
    fn paint(&mut self, point: Point, area: f64, budget: &mut Budget) -> Result<()> {
        let (place, cell) = place(point);
        let block = match self.blocks.entry(place) {
            Entry::Occupied(block) => block.into_mut(),
            Entry::Vacant(free) => {
                budget.take(4 * CELLS)?;
                free.insert(Box::new(Block {
                    painted: [0.0; CELLS],
                    is_hidden: [false; CELLS],
                }))
            }
        };
        let share = &mut block.painted[cell];
        *share = (*share + area / (CELL * CELL)).min(1.0);
        Ok(())
    }

    fn is_hidden(&self, point: Point) -> bool {
        let (place, cell) = place(point);
        let block = self.blocks.get(&place);
        block.is_some_and(|block| block.is_hidden[cell])
    }

    /// Finds the cells in each part of the page that has too much paint. The
    /// first cell of a part can be in a block that has no line.
    fn find_hidden(&mut self, budget: &mut Budget) -> Result<()> {
        let places = self.blocks.keys();
        let first: BTreeSet<Place> = places
            .flat_map(|&[x, y]| [[x, y], [x - 1, y], [x, y - 1], [x - 1, y - 1]])
            .collect();
        for [x, y] in first {
            budget.take(4 * CELLS)?;
            let near = [[0, 0], [1, 0], [0, 1], [1, 1]];
            let mut painted = vec![0.0; SUMS * SUMS];
            for [right, up] in near {
                let Some(block) = self.blocks.get(&[x + right, y + up]) else {
                    continue;
                };
                for (cell, share) in block.painted.iter().enumerate() {
                    painted[sum_of(cell, [right, up]) + SUMS + 1] = *share;
                }
            }
            let Some(hidden) = hidden_cells(&sums(&painted, SUMS)) else {
                continue;
            };
            for [right, up] in near {
                let Some(block) = self.blocks.get_mut(&[x + right, y + up]) else {
                    continue;
                };
                for (cell, is_hidden) in block.is_hidden.iter_mut().enumerate() {
                    *is_hidden |= hidden[sum_of(cell, [right, up])] > 0.5;
                }
            }
        }
        Ok(())
    }
}

/// Returns the number of a cell in the rows of four blocks.
fn sum_of(cell: usize, [right, up]: Place) -> usize {
    let (column, row) = (cell % BLOCK, cell / BLOCK);
    (row + up as usize * BLOCK) * SUMS + column + right as usize * BLOCK
}

/// Returns for each cell of four blocks how many parts with too much paint
/// have this cell. The first cell of these parts is in the first block.
fn hidden_cells(painted: &[f64]) -> Option<Vec<f64>> {
    let mut parts = vec![0.0; SUMS * SUMS];
    let mut has_part = false;
    for (width, height, share) in PARTS {
        let least = share * (width * height) as f64;
        for first in (0..CELLS).map(|cell| sum_of(cell, [0, 0])) {
            let last = first + height * SUMS;
            let paint =
                painted[last + width] - painted[last] - painted[first + width] + painted[first];
            if paint > least {
                has_part = true;
                parts[first] += 1.0;
                parts[first + width] -= 1.0;
                parts[last] -= 1.0;
                parts[last + width] += 1.0;
            }
        }
    }
    has_part.then(|| sums(&parts, SUMS))
}

/// Returns for each cell the sum of the cells up to its column and its row.
fn sums(cells: &[f64], columns: usize) -> Vec<f64> {
    let mut sums: Vec<f64> = Vec::with_capacity(cells.len());
    for row in cells.chunks(columns) {
        let below = sums.len().checked_sub(columns);
        let mut sum = 0.0;
        for (column, cell) in row.iter().enumerate() {
            sum += cell;
            sums.push(sum + below.map_or(0.0, |below| sums[below + column]));
        }
    }
    sums
}
