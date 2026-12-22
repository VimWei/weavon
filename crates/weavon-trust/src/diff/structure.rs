use std::collections::HashSet;

use weavon_cos::{Dict, ObjRef, Object};

use super::Diff;
use crate::error::Result;
use crate::form::catalog;
use crate::report::FindingKind;

const ANNOTATION_ELEMENTS: [&[u8]; 3] = [b"Annot", b"Form", b"Link"];

impl Diff<'_> {
    pub(super) fn structure_tree(&mut self) -> Result<()> {
        let root = |catalog: Dict| catalog.get(b"StructTreeRoot").cloned();
        let before = root(catalog(self.before, &mut self.budget)?);
        let after = root(catalog(self.after, &mut self.budget)?);
        let object = after.as_ref().and_then(Object::as_reference);
        let mut open = vec![(before, after, true)];
        let mut seen: HashSet<ObjRef> = HashSet::new();
        while let Some((before, after, is_root)) = open.pop() {
            if let Some(r) = before.as_ref().and_then(Object::as_reference)
                && !seen.insert(r)
            {
                continue;
            }
            let dicts = (
                self.budget.dict(self.before, before.as_ref())?,
                self.budget.dict(self.after, after.as_ref())?,
            );
            let (old, new) = match dicts {
                (Some(old), Some(new)) => (old, new),
                (None, None) if self.same(before.as_ref(), after.as_ref())? => continue,
                _ => {
                    self.finding(FindingKind::StructureTree, object, None);
                    return Ok(());
                }
            };
            let ignored: &[&[u8]] = match is_root {
                true => &[b"K", b"ParentTree", b"ParentTreeNextKey"],
                false => &[b"K", b"P"],
            };
            let same_entries = self.changed_keys(&old, &new, ignored)?.is_empty();
            let Some(kids) = self.kept_kids(&old, &new)?.filter(|_| same_entries) else {
                self.finding(FindingKind::StructureTree, object, None);
                return Ok(());
            };
            open.extend(
                kids.into_iter()
                    .map(|(old, new)| (Some(old), Some(new), false)),
            );
        }
        Ok(())
    }

    fn kept_kids(&mut self, old: &Dict, new: &Dict) -> Result<Option<Vec<(Object, Object)>>> {
        let list = |object: Option<&Object>, items: Vec<Object>| match object {
            Some(kid) if items.is_empty() => vec![kid.clone()],
            _ => items,
        };
        let (old_kids, new_kids) = (old.get(b"K"), new.get(b"K"));
        let old_kids = list(old_kids, self.budget.array(self.before, old_kids)?);
        let mut new_kids = list(new_kids, self.budget.array(self.after, new_kids)?).into_iter();
        let mut pairs = Vec::new();
        for old_kid in old_kids {
            loop {
                let Some(new_kid) = new_kids.next() else {
                    return Ok(None);
                };
                let is_same = match (&old_kid, &new_kid) {
                    (Object::Ref(old), Object::Ref(new)) => old == new,
                    (old, new) => self.same(Some(old), Some(new))?,
                };
                if is_same {
                    pairs.push((old_kid, new_kid));
                    break;
                }
                if !self.is_for_annotation(&new_kid)? {
                    return Ok(None);
                }
            }
        }
        for new_kid in new_kids {
            if !self.is_for_annotation(&new_kid)? {
                return Ok(None);
            }
        }
        Ok(Some(pairs))
    }

    fn is_for_annotation(&mut self, kid: &Object) -> Result<bool> {
        Ok(self.budget.dict(self.after, Some(kid))?.is_some_and(|kid| {
            ANNOTATION_ELEMENTS
                .iter()
                .any(|name| kid.has_name(b"S", name))
        }))
    }
}
