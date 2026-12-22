use super::geometry::{Extent, Point, length};
use super::ink::{Light, is_dark, through};

/// The most distance between two lines of one text, in sizes of the font.
const MOST_LEADING: f64 = 3.0;
/// The least distance between two lines.
const LEAST_LEADING: f64 = 0.5;

/// A text that a look draws, in the coordinates of the page.
#[derive(Debug)]
pub(super) struct Run {
    pub(super) text: String,
    /// The middle of the first character.
    pub(super) start: Point,
    /// The width and the height of a square character.
    pub(super) across: Point,
    pub(super) up: Point,
    pub(super) area: Extent,
    /// The part of the light that later layers let through.
    pub(super) light: Light,
    pub(super) is_in_view: bool,
    /// The text has a background of its own.
    pub(super) is_marked: bool,
}

impl Run {
    /// Returns whether the text is the next line below `other`.
    fn continues(&self, other: &Run) -> bool {
        let drop = place(other.start, other.up) - place(self.start, other.up);
        let size = length(other.up);
        LEAST_LEADING * size < drop && drop <= MOST_LEADING * size
    }
}

/// Returns the distance of `point` from the origin in the direction `way`.
fn place(point: Point, way: Point) -> f64 {
    (point[0] * way[0] + point[1] * way[1]) / length(way)
}

#[derive(Debug, PartialEq)]
pub(super) struct Line {
    pub(super) text: String,
    pub(super) is_marked: bool,
}

/// The texts of a look that a user can see.
#[derive(Debug, Default)]
pub(super) struct Text {
    runs: Vec<Run>,
    is_unknown: bool,
}

impl Text {
    pub(super) fn give_up(&mut self) {
        self.is_unknown = true;
    }

    pub(super) fn add(&mut self, run: Run) {
        self.runs.push(run);
    }

    pub(super) fn runs(&self) -> usize {
        self.runs.len()
    }

    pub(super) fn cover(&mut self, light: Light, touches: impl Fn(Extent) -> bool) {
        for run in &mut self.runs {
            if touches(run.area) {
                run.light = through(run.light, light);
            }
        }
    }

    /// Returns the lines in the order in which a user reads them. A text of
    /// several lines can continue below the visible area.
    pub(super) fn lines(&self, has_lines: bool) -> Option<Vec<Line>> {
        if self.is_unknown {
            return None;
        }
        let mut seen: Vec<&Run> = Vec::new();
        for run in self.runs.iter().filter(|run| !is_dark(run.light)) {
            let last = seen.last().filter(|_| has_lines);
            if run.is_in_view || last.is_some_and(|last| run.continues(last)) {
                seen.push(run);
            }
        }
        let Some(&&Run { across, up, .. }) = seen.first() else {
            return Some(Vec::new());
        };
        seen.sort_by(|a, b| place(b.start, up).total_cmp(&place(a.start, up)));
        let same_line = |a: &&Run, b: &&Run| {
            place(a.start, up) - place(b.start, up) <= LEAST_LEADING * length(a.up)
        };
        let lines = seen.chunk_by_mut(same_line).map(|line| {
            line.sort_by(|a, b| place(a.start, across).total_cmp(&place(b.start, across)));
            Line {
                text: line.iter().map(|run| &run.text[..]).collect(),
                is_marked: line.iter().any(|run| run.is_marked),
            }
        });
        Some(lines.collect())
    }
}
