use weavon_cos::Rect;

const MARGIN: f64 = 3.0;
const MARGIN_SHARE: f64 = 0.2;

pub(super) type Matrix = [f64; 6];

pub(super) const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(super) fn product(first: Matrix, then: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = first;
    let [across_x, across_y, up_x, up_y, ..] = then;
    let turn = |x: f64, y: f64| [x * across_x + y * up_x, x * across_y + y * up_y];
    let ([a, b], [c, d], [e, f]) = (turn(a, b), turn(c, d), apply(then, [e, f]));
    [a, b, c, d, e, f]
}

pub(super) fn apply(matrix: Matrix, [x, y]: [f64; 2]) -> [f64; 2] {
    let [a, b, c, d, e, f] = matrix;
    [a * x + c * y + e, b * x + d * y + f]
}

pub(super) fn scale([a, b, c, d, ..]: Matrix) -> f64 {
    a.hypot(b).max(c.hypot(d))
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Extent {
    pub(super) low: [f64; 2],
    pub(super) high: [f64; 2],
}

impl Extent {
    pub(super) fn of(points: impl IntoIterator<Item = [f64; 2]>) -> Option<Self> {
        points.into_iter().fold(None, |extent: Option<Extent>, p| {
            let Extent { low, high } = extent.unwrap_or(Extent { low: p, high: p });
            Some(Extent {
                low: [low[0].min(p[0]), low[1].min(p[1])],
                high: [high[0].max(p[0]), high[1].max(p[1])],
            })
        })
    }

    pub(super) fn of_box([x0, y0, x1, y1]: [f64; 4], matrix: Matrix) -> Option<Self> {
        let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
        Self::of(corners.map(|corner| apply(matrix, corner)))
    }

    pub(super) fn size(&self) -> [f64; 2] {
        [self.high[0] - self.low[0], self.high[1] - self.low[1]]
    }

    pub(super) fn covers(&self, rect: Rect) -> bool {
        let [x0, y0, x1, y1] = inner(rect).coords();
        self.low[0] <= x0 && self.low[1] <= y0 && self.high[0] >= x1 && self.high[1] >= y1
    }

    pub(super) fn rect(&self) -> Option<Rect> {
        Rect::new(self.low[0], self.low[1], self.high[0], self.high[1])
    }
}

pub(super) fn inner(rect: Rect) -> Rect {
    let [x0, y0, x1, y1] = rect.coords();
    let edge = |side: f64| (side * MARGIN_SHARE).min(MARGIN);
    let (dx, dy) = (edge(x1 - x0), edge(y1 - y0));
    Rect::new(x0 + dx, y0 + dy, x1 - dx, y1 - dy).unwrap_or(rect)
}

pub(super) fn overlap(first: Rect, second: Rect) -> bool {
    let [ax0, ay0, ax1, ay1] = first.coords();
    let [bx0, by0, bx1, by1] = second.coords();
    ax0 < bx1 && bx0 < ax1 && ay0 < by1 && by0 < ay1
}
