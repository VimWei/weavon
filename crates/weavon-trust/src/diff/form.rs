use std::collections::{BTreeMap, HashMap};

use weavon_cos::{Dict, Name, ObjRef, Object, Page};

use super::Diff;
use super::paint::paint;
use crate::error::Result;
use crate::form::{Field, Lock, catalog, form};
use crate::report::{ChangeKind, FindingKind};

/// The bits of `/Ff` (ISO 32000-2, Tables 227, 230 and 233).
const READ_ONLY: i64 = 1;
const PASSWORD: i64 = 1 << 13;
const COMBO: i64 = 1 << 17;

const VALUE_ENTRIES: [&[u8]; 6] = [b"V", b"AP", b"AS", b"I", b"RV", b"M"];
const LINKS: [&[u8]; 3] = [b"Kids", b"Parent", b"P"];

impl Diff<'_> {
    pub(super) fn form(
        &mut self,
        pages: &[Page],
        before: &BTreeMap<ObjRef, &Field>,
        after: &BTreeMap<ObjRef, &Field>,
    ) -> Result<()> {
        self.form_entries()?;
        let mut page_of: HashMap<ObjRef, usize> = HashMap::new();
        for (index, page) in pages.iter().enumerate() {
            for annotation in self.budget.array(self.before, page.get(b"Annots"))? {
                page_of.extend(annotation.as_reference().map(|r| (r, index)));
            }
        }
        for old in before.values() {
            let page = page_of.get(&old.r).copied();
            match after.get(&old.r) {
                None => self.finding(FindingKind::FieldRemoved, Some(old.r), page),
                Some(new) => self.field(old, new, page)?,
            }
        }
        for new in after.values().filter(|new| !before.contains_key(&new.r)) {
            let adds_widget =
                new.dict.get(b"T").is_none() && new.parent.is_some_and(|r| before.contains_key(&r));
            if new.is(b"Sig") && !adds_widget {
                let kind = self.signature_kind(new)?;
                self.change(kind, Some(new.r), None);
            } else if new.kind.is_some() || new.dict.get(b"Rect").is_some() {
                self.finding(FindingKind::FieldAdded, Some(new.r), None);
            }
        }
        Ok(())
    }

    fn form_entries(&mut self) -> Result<()> {
        let after = form(self.after, &mut self.budget)?.unwrap_or_default();
        let r = catalog(self.after, &mut self.budget)?.get_ref(b"AcroForm");
        let needs_looks =
            |form: &Dict| form.get(b"NeedAppearances").and_then(Object::as_bool) == Some(true);
        self.reader_draws_values = needs_looks(&after);
        let Some(before) = form(self.before, &mut self.budget)? else {
            if after.get(b"XFA").is_some() {
                self.finding(FindingKind::FieldAdded, r, None);
            }
            return Ok(());
        };
        let ignored: [&[u8]; 4] = [b"Fields", b"SigFlags", b"NeedAppearances", b"DR"];
        let keeps_resources = self.keeps_resources(&before, &after)?;
        if !keeps_resources || !self.changed_keys(&before, &after, &ignored)?.is_empty() {
            self.finding(FindingKind::FieldChanged, r, None);
        }
        if self.reader_draws_values && !needs_looks(&before) {
            self.change(ChangeKind::FieldValue, r, None);
        }
        Ok(())
    }

    fn keeps_resources(&mut self, before: &Dict, after: &Dict) -> Result<bool> {
        let old = self
            .budget
            .dict(self.before, before.get(b"DR"))?
            .unwrap_or_default();
        let new = self
            .budget
            .dict(self.after, after.get(b"DR"))?
            .unwrap_or_default();
        for (category, _) in old.iter() {
            let category = category.as_bytes();
            let Some(old) = self.budget.dict(self.before, old.get(category))? else {
                if !self.same(old.get(category), new.get(category))? {
                    return Ok(false);
                }
                continue;
            };
            let new = self
                .budget
                .dict(self.after, new.get(category))?
                .unwrap_or_default();
            for (name, value) in old.iter() {
                if !self.same(Some(value), new.get(name.as_bytes()))? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn signature_kind(&mut self, field: &Field) -> Result<ChangeKind> {
        let value = self
            .budget
            .dict(self.after, field.value.as_deref())?
            .unwrap_or_default();
        Ok(match value.has_name(b"Type", b"DocTimeStamp") {
            true => ChangeKind::Timestamp,
            false => ChangeKind::Signature,
        })
    }

    fn field(&mut self, old: &Field, new: &Field, page: Option<usize>) -> Result<()> {
        let r = Some(old.r);
        let changed = self.changed_keys(&old.dict, &new.dict, &LINKS)?;
        let is_new_signature = old.is(b"Sig")
            && self
                .budget
                .dict(self.before, old.value.as_deref())?
                .is_none();
        let is_free = |key: &[u8]| {
            VALUE_ENTRIES.contains(&key) || is_new_signature && matches!(key, b"F" | b"Lock")
        };
        let moved = old.name != new.name || old.parent != new.parent;
        if moved || changed.iter().any(|key| !is_free(key)) {
            self.finding(FindingKind::FieldChanged, r, page);
        }
        let has_changed = |name: &[u8]| changed.iter().any(|key| key == name);
        let new_look = has_changed(b"AP") || has_changed(b"AS");
        let new_value = !self.same(old.value.as_deref(), new.value.as_deref())?;
        if !new_look && !new_value {
            if has_changed(b"RV") || has_changed(b"I") {
                self.finding(FindingKind::FieldAppearance, r, page);
            }
            return Ok(());
        }
        if old.is(b"Sig") {
            if !is_new_signature {
                self.finding(FindingKind::SignatureReplaced, r, page);
            } else if !new_value {
                self.finding(FindingKind::FieldAppearance, r, page);
            } else if has_changed(b"V") {
                let kind = self.signature_kind(new)?;
                self.change(kind, r, page);
            }
        } else {
            if has_changed(b"V") {
                self.change(ChangeKind::FieldValue, r, page);
                let is_computed = self
                    .budget
                    .dict(self.before, old.dict.get(b"AA"))?
                    .is_some_and(|actions| actions.get(b"C").is_some());
                let names: usize = self.rules.locks.iter().map(Lock::name_count).sum();
                self.budget.take(names)?;
                let is_locked = self.rules.locks.iter().any(|lock| lock.holds(&old.name));
                if is_locked || old.flags & READ_ONLY != 0 && !is_computed {
                    self.finding(FindingKind::LockedField, r, page);
                }
            }
            if !self.shows_its_value(old, new)? {
                self.finding(FindingKind::FieldAppearance, r, page);
            }
        }
        match page {
            Some(page) if has_changed(b"AP") => self.field_overlay(page, r, &old.dict, &new.dict),
            _ => Ok(()),
        }
    }

    fn shows_its_value(&mut self, old: &Field, new: &Field) -> Result<bool> {
        if new.is(b"Btn") {
            return self.shows_its_state(old, new);
        }
        let Some(rect) = self.rect(self.after, &new.dict)? else {
            return Ok(true);
        };
        let formats = self
            .budget
            .dict(self.before, old.dict.get(b"AA"))?
            .is_some_and(|actions| actions.get(b"F").is_some());
        let is_list = new.is(b"Ch") && new.flags & COMBO == 0;
        let is_password = new.is(b"Tx") && new.flags & PASSWORD != 0;
        let is_drawn = self.reader_draws_values || new.dict.get(b"AP").is_none();
        if is_drawn || formats || is_list || is_password {
            return Ok(true);
        }
        let Some(shown) = paint(self.after, &new.dict, rect, &mut self.budget)?.text else {
            return Ok(true);
        };
        let value = self
            .budget
            .text(self.after, new.value.as_deref())?
            .map(|text| text.to_text())
            .unwrap_or_default();
        let shown = letters(&shown);
        Ok(shown == letters(&value)
            || self
                .label(old, &value)?
                .is_some_and(|label| shown == letters(&label)))
    }

    fn label(&mut self, field: &Field, value: &str) -> Result<Option<String>> {
        for option in self.budget.array(self.before, field.dict.get(b"Opt"))? {
            let [export, label] = &self.budget.array(self.before, Some(&option))?[..] else {
                continue;
            };
            let texts = (
                self.budget.text(self.before, Some(export))?,
                self.budget.text(self.before, Some(label))?,
            );
            if let (Some(export), Some(label)) = texts
                && export.to_text() == value
            {
                return Ok(Some(label.to_text()));
            }
        }
        Ok(None)
    }

    fn shows_its_state(&mut self, old: &Field, new: &Field) -> Result<bool> {
        if !self.same(old.dict.get(b"AP"), new.dict.get(b"AP"))? {
            return Ok(false);
        }
        let Some(state) = new.dict.get_name(b"AS") else {
            return Ok(new.dict.get(b"AP").is_none());
        };
        let looks = self
            .budget
            .dict(self.after, new.dict.get(b"AP"))?
            .unwrap_or_default();
        let looks = self
            .budget
            .dict(self.after, looks.get(b"N"))?
            .unwrap_or_default();
        let value = new.value.as_deref().and_then(Object::as_name);
        let off = Name::from("Off");
        let on = value.filter(|value| looks.get(value.as_bytes()).is_some());
        Ok(state == on.unwrap_or(&off))
    }
}

/// Returns the printable ASCII characters of `text`. Fonts and strings can
/// have different codes for the other ones.
fn letters(text: &str) -> String {
    text.chars().filter(char::is_ascii_graphic).collect()
}
