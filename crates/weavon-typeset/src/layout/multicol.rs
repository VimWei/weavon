use super::*;
use weavon_ast::slicing::SliceExt as _;

#[derive(Clone, Copy)]
pub(super) struct ColumnFlow {
    count: usize,
    gap: f64,
    remaining: Option<f64>,
    low: f64,
    rule: Option<(Rgb, f64)>,
}

impl ColumnFlow {
    pub(super) fn new(count: usize, gap: f64) -> Self {
        Self {
            count,
            gap,
            remaining: None,
            low: f64::INFINITY,
            rule: None,
        }
    }

    fn geometry(self, full: f64) -> (usize, f64, f64) {
        let count = self.count.min((full / MIN_COLUMN_WIDTH) as usize).max(1);
        let n = count as f64;
        let gap = self
            .gap
            .min(((full - n * MIN_COLUMN_WIDTH) / (n - 1.0).max(1.0)).max(0.0));
        (count, (full - gap * (n - 1.0)) / n, gap)
    }
}

impl<'d> Layout<'d, '_> {
    pub(super) fn column_geometry(&self, g: PageGeom) -> (usize, f64, f64) {
        let full = g.width - g.left - g.right;
        self.columns
            .map_or((1, full, 0.0), |flow| flow.geometry(full))
    }

    pub(super) fn flow_columns(
        &mut self,
        style: &DivStyle,
        children: &'d [Block],
        x: f64,
        w: f64,
        depth: usize,
    ) -> Result<()> {
        let mut flow = ColumnFlow::new(
            style.columns,
            style.column_gap.unwrap_or(self.s.font_size * 2.0),
        );
        let (count, width, _) = flow.geometry(w);
        if count == 1 {
            return self.blocks(children, x, w, depth);
        }
        flow.rule = style.column_rule;
        if style.balance {
            flow.remaining = Some(self.measure_blocks_height(children, width, depth)?);
        }
        let start = self.flow_pos();
        let outer_width = self.w_ref;
        self.columns = Some(flow);
        self.col_top = self.y;
        self.w_ref = width;
        let result = self.blocks(children, x, width, depth);
        self.finish_column_page();
        self.columns = None;
        self.w_ref = outer_width;
        self.col = 0;
        self.col_dx = 0.0;
        self.tags
            .set_offset(&mut self.pages.at_mut(self.page).fg, 0.0);
        if self.page == start.page {
            self.col_top = start.col_top;
            self.page_top = start.page_top;
        } else {
            self.page_top = self.top();
        }
        result
    }

    pub(super) fn column_floor(&self, bottom: f64) -> f64 {
        let Some(remaining) = self.columns.and_then(|flow| flow.remaining) else {
            return bottom;
        };
        let (count, _, _) = self.column_geometry(self.page_geom(self.page));
        let slots = count.saturating_sub(self.col);
        if slots <= 1 {
            return bottom;
        }
        let line = self.body_lh();
        let target = (remaining / slots as f64 + line * 0.5).max(line);
        bottom.max(self.col_top - target)
    }

    pub(super) fn finish_column(&mut self) {
        if let Some(flow) = &mut self.columns {
            flow.low = flow.low.min(self.y);
            if let Some(remaining) = &mut flow.remaining {
                *remaining = (*remaining - (self.col_top - self.y)).max(0.0);
            }
        }
    }

    pub(super) fn finish_column_page(&mut self) {
        self.finish_column();
        let Some(flow) = &mut self.columns else {
            return;
        };
        self.y = flow.low;
        flow.low = f64::INFINITY;
        let Some((color, thickness)) = flow.rule else {
            return;
        };
        let g = self.page_geom(self.page);
        let (_, width, gap) = self.column_geometry(g);
        let thickness = thickness.min(gap);
        let height = self.col_top - self.y;
        if thickness > 0.0 && height > 0.0 {
            let left = g.left - self.col_dx;
            let bottom = self.y;
            for col in 1..=self.col {
                let x = left + col as f64 * (width + gap) - (gap + thickness) * 0.5;
                fill(self.bg(0), color, x, bottom, thickness, height);
            }
        }
    }
}
