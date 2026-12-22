use std::collections::BTreeMap;

use weavon_core::byte_source::SliceSource;
use weavon_cos::{
    Dict, IncrementalWriter, LeakPlace, ObjRef, Object, Page, Rect, RedactTarget, verify_redaction,
};

use super::Diff;
use super::geometry::{inner, overlap};
use super::overlay::{Overlay, is_hidden};
use super::paint::{Drawing, appearances, drawings, paint};
use crate::error::{Result, TrustError};
use crate::report::FindingKind;

struct Marks {
    annotations: Vec<(Option<ObjRef>, Rect)>,
    drawings: Vec<Drawing>,
}

impl Marks {
    fn are_below(&self, overlay: &Overlay) -> bool {
        let area = inner(overlay.rect);
        let is_own = |object: Option<ObjRef>| object.is_some() && object == overlay.object;
        let mut annotations = self.annotations.iter();
        annotations.any(|&(object, rect)| !is_own(object) && overlap(area, rect))
            || self.drawings.iter().any(|drawing| drawing.shows_in(area))
    }
}

impl Diff<'_> {
    pub(super) fn covered_content(&mut self, pages: &[Page]) -> Result<()> {
        let overlays = self.opaque_overlays()?;
        if overlays.is_empty() {
            return Ok(());
        }
        let mut marks: BTreeMap<usize, Marks> = BTreeMap::new();
        for overlay in &overlays {
            if let Some(page) = pages.get(overlay.page)
                && !marks.contains_key(&overlay.page)
            {
                marks.insert(overlay.page, self.marks(page)?);
            }
        }
        let covers_text = self.text_below(&overlays, pages, marks.keys())?;
        for (overlay, covers_text) in overlays.iter().zip(covers_text) {
            let Some(marks) = marks.get(&overlay.page) else {
                continue;
            };
            self.budget
                .take(marks.annotations.len() + marks.drawings.len())?;
            if covers_text || marks.are_below(overlay) {
                self.finding(FindingKind::Overlay, overlay.object, Some(overlay.page));
            }
        }
        Ok(())
    }

    fn marks(&mut self, page: &Page) -> Result<Marks> {
        let mut annotations = Vec::new();
        for annotation in self.budget.array(self.before, page.get(b"Annots"))? {
            let dict = self.budget.dict(self.before, Some(&annotation))?;
            let dict = dict.unwrap_or_default();
            if let Some(rect) = self.rect(self.before, &dict)?
                && self.is_visible(&dict, rect)?
            {
                annotations.push((annotation.as_reference(), rect));
            }
        }
        Ok(Marks {
            annotations,
            drawings: drawings(self.before, page, &mut self.budget)?,
        })
    }

    fn is_visible(&mut self, annotation: &Dict, rect: Rect) -> Result<bool> {
        let has_type = |name: &[u8]| annotation.has_name(b"Subtype", name);
        if is_hidden(annotation) || has_type(b"Popup") || has_type(b"Link") {
            return Ok(false);
        }
        if !appearances(self.before, annotation, &mut self.budget)?.is_empty() {
            let paint = paint(self.before, annotation, rect, &mut self.budget)?;
            return Ok(!paint.is_empty());
        }
        Ok(!has_type(b"Widget") || annotation.get(b"V").is_some())
    }

    fn text_below<'k>(
        &mut self,
        overlays: &[Overlay],
        pages: &[Page],
        touched: impl Iterator<Item = &'k usize>,
    ) -> Result<Vec<bool>> {
        let mut writer = IncrementalWriter::new(self.before)?;
        for page in touched.filter_map(|&index| pages.get(index)) {
            let mut dict = page.dict.clone();
            dict.insert("Annots", Object::Array(Vec::new()));
            writer.set_object(page.r, Object::Dict(dict));
        }
        let mut copy = Vec::new();
        writer.write_to(&mut copy)?;
        let targets: Vec<RedactTarget> = overlays
            .iter()
            .map(|overlay| RedactTarget::Region {
                page: overlay.page + 1,
                rect: inner(overlay.rect),
            })
            .collect();
        let report = verify_redaction(&SliceSource(copy), &targets, self.limits.cos.clone());
        match report.map_err(TrustError::from) {
            Ok(report) => {
                let mut covered = vec![!report.unchecked.is_empty(); overlays.len()];
                for leak in report.leaks {
                    covered[leak.target] |= matches!(leak.place, LeakPlace::Area { .. });
                }
                Ok(covered)
            }
            Err(error) if error.is_damage() => Ok(vec![true; overlays.len()]),
            Err(error) => Err(error),
        }
    }
}
