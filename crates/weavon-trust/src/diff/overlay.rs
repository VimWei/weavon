use std::collections::BTreeMap;

use weavon_cos::{Dict, Name, ObjRef, Object, Rect};

use super::Diff;
use super::geometry::{Extent, overlap};
use super::paint::{Color, SEE_THROUGH_OPACITY, THIN_LINE, appearances, paint};
use crate::error::Result;

/// The bit of `/F` that hides an annotation on the screen and on paper.
const HIDDEN: i64 = 1 << 1;
/// The width of a border that sets no width (ISO 32000-2, Table 168).
const DEFAULT_BORDER: f64 = 1.0;
/// The entries with the points of a drawing, which can be outside its
/// rectangle.
const POINTS: [&[u8]; 3] = [b"L", b"Vertices", b"InkList"];

#[derive(Debug, Clone, Copy)]
pub(super) struct Overlay {
    pub(super) object: Option<ObjRef>,
    pub(super) page: usize,
    pub(super) rect: Rect,
    opacity: f64,
}

impl Diff<'_> {
    pub(super) fn annotation_overlay(
        &mut self,
        page: usize,
        object: Option<ObjRef>,
        annotation: &Dict,
    ) -> Result<()> {
        if is_hidden(annotation) {
            return Ok(());
        }
        let rect = self.rect(self.after, annotation)?;
        let looks = appearances(self.after, annotation, &mut self.budget)?;
        let (rect, hides) = match rect.filter(|_| !looks.is_empty()) {
            Some(rect) => {
                let paint = paint(self.after, annotation, rect, &mut self.budget)?;
                for veil in &paint.veils {
                    self.overlays.push(Overlay {
                        object,
                        page,
                        rect: veil.extent.rect().unwrap_or(rect),
                        opacity: veil.opacity,
                    });
                }
                (Some(rect), paint.hides(rect))
            }
            None => (
                self.drawn_area(annotation, rect)?,
                self.default_look_hides(annotation)?,
            ),
        };
        self.overlays
            .extend(rect.filter(|_| hides).map(|rect| Overlay {
                object,
                page,
                rect,
                opacity: 1.0,
            }));
        Ok(())
    }

    pub(super) fn field_overlay(
        &mut self,
        page: usize,
        object: Option<ObjRef>,
        old: &Dict,
        new: &Dict,
    ) -> Result<()> {
        let Some(rect) = self.rect(self.after, new)?.filter(|_| !is_hidden(new)) else {
            return Ok(());
        };
        let same_place =
            self.rect(self.before, old)? == Some(rect) && old.get(b"F") == new.get(b"F");
        if same_place && paint(self.before, old, rect, &mut self.budget)?.covers_all {
            return Ok(());
        }
        let paint = paint(self.after, new, rect, &mut self.budget)?;
        let veils = paint.veils.iter();
        let mut parts: Vec<(Rect, f64)> = veils
            .map(|veil| (veil.extent.rect().unwrap_or(rect), veil.opacity))
            .collect();
        if paint.hides_more_than_text(rect) {
            parts.push((rect, 1.0));
        }
        self.overlays
            .extend(parts.into_iter().map(|(rect, opacity)| Overlay {
                object,
                page,
                rect,
                opacity,
            }));
        Ok(())
    }

    fn default_look_hides(&mut self, annotation: &Dict) -> Result<bool> {
        let after = self.after;
        let subtype = annotation.get_name(b"Subtype").map(Name::as_bytes);
        match subtype.unwrap_or_default() {
            // The reader draws an icon of its own, or marks the text.
            b"Text" | b"Popup" | b"FileAttachment" | b"Highlight" | b"Underline" | b"Squiggly"
            | b"StrikeOut" => return Ok(false),
            b"Square" | b"Circle" | b"Line" | b"Polygon" | b"PolyLine" | b"Ink" | b"Link"
            | b"Widget" => {}
            _ => return Ok(true),
        }
        let looks = self.budget.dict(after, annotation.get(b"MK"))?;
        let background = looks.as_ref().and_then(|looks| looks.get(b"BG"));
        for color in [annotation.get(b"IC"), background] {
            if !self.budget.array(after, color)?.is_empty() {
                return Ok(true);
            }
        }
        let color = self.budget.numbers(after, annotation.get(b"C"))?;
        let is_white = Color::from_components(&color).is_some_and(Color::is_white);
        let width = self.border_width(annotation)?;
        Ok(width > THIN_LINE || is_white && width > 0.0)
    }

    fn border_width(&mut self, annotation: &Dict) -> Result<f64> {
        let style = self.budget.dict(self.after, annotation.get(b"BS"))?;
        let width = style.as_ref().and_then(|style| style.get(b"W"));
        if let Some(width) = width {
            let width = self.budget.resolve(self.after, width)?;
            return Ok(width
                .as_object()
                .and_then(Object::as_number)
                .unwrap_or(f64::INFINITY));
        }
        let border = self.budget.numbers(self.after, annotation.get(b"Border"))?;
        Ok(border.get(2).copied().unwrap_or(DEFAULT_BORDER))
    }

    fn drawn_area(&mut self, annotation: &Dict, rect: Option<Rect>) -> Result<Option<Rect>> {
        let mut points: Vec<[f64; 2]> = Vec::new();
        for key in POINTS {
            let list = self.budget.array(self.after, annotation.get(key))?;
            let mut numbers: Vec<f64> = Vec::new();
            for item in &list {
                match item.as_number() {
                    Some(number) => numbers.push(number),
                    None => numbers.extend(self.budget.numbers(self.after, Some(item))?),
                }
            }
            points.extend(numbers.as_chunks::<2>().0);
        }
        if let Some(rect) = rect {
            let [x0, y0, x1, y1] = rect.coords();
            points.extend([[x0, y0], [x1, y1]]);
        }
        Ok(Extent::of(points).and_then(|extent| extent.rect()))
    }

    pub(super) fn opaque_overlays(&mut self) -> Result<Vec<Overlay>> {
        let (mut opaque, see_through): (Vec<Overlay>, Vec<Overlay>) =
            std::mem::take(&mut self.overlays)
                .into_iter()
                .partition(|overlay| overlay.opacity > SEE_THROUGH_OPACITY);
        let mut by_page: BTreeMap<usize, Vec<Overlay>> = BTreeMap::new();
        for overlay in see_through {
            by_page.entry(overlay.page).or_default().push(overlay);
        }
        for overlays in by_page.values() {
            for overlay in overlays {
                self.budget.take(overlays.len())?;
                let visible: f64 = overlays
                    .iter()
                    .filter(|other| overlap(overlay.rect, other.rect))
                    .map(|other| 1.0 - other.opacity)
                    .product();
                if 1.0 - visible > SEE_THROUGH_OPACITY + 1e-9 {
                    opaque.push(*overlay);
                }
            }
        }
        Ok(opaque)
    }
}

pub(super) fn is_hidden(annotation: &Dict) -> bool {
    annotation.get_int(b"F").unwrap_or(0) & HIDDEN != 0
}
